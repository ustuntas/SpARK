//! YouTube veri katmanı: kanal çözümleme, RSS akışı, ilgili videolar ve
//! konu tabanlı kanal araması ile "alternatif kanal" çıkarımı.
//!
//! Resmî API anahtarı gerektirmeden, YouTube'un herkese açık HTML sayfalarındaki
//! `ytInitialData`/RSS verileri ayrıştırılır.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use serde_json::Value;

use crate::http;
use crate::i18n;
use crate::text::{self, tokenize, tokens_set};
use crate::tf;

// ---------------------------------------------------------------------------
// Veri modelleri
// ---------------------------------------------------------------------------

/// Bir YouTube kanalını tanımlayan alanlar.
#[derive(Clone, Debug, Default)]
pub struct ChannelInfo {
    pub id: String,
    pub title: String,
    /// "@handle" biçiminde (baştaki `/` olmadan).
    pub handle: String,
    pub url: String,
    pub description: String,
    /// Örn. "21,5 Mn abone" (görüntüleme için).
    pub subs_text: String,
    /// Yaklaşık abone sayısı (sıralama/puanlama için).
    pub subs: Option<u64>,
    /// Örn. "1,8 B video".
    pub videos_text: String,
    pub avatar_url: String,
    /// Kanalın kendi girdiği anahtar kelimeler.
    pub keywords: Vec<String>,
    /// Kanal sayfasından tam bilgi çekildiyse `true`.
    pub full_info: bool,
}

impl ChannelInfo {
    pub fn display_handle(&self) -> String {
        if self.handle.is_empty() {
            String::new()
        } else if self.handle.starts_with('@') {
            self.handle.clone()
        } else {
            format!("@{}", self.handle)
        }
    }
}

/// Puanlanmış bir alternatif kanal adayı.
#[derive(Clone, Debug)]
pub struct Alternative {
    pub channel: ChannelInfo,
    /// 0-100 arası gösterim amaçlı "eşleşme" yüzdesi.
    pub match_pct: u8,
    /// Ham sıralama puanı (dahili).
    pub score: f32,
    /// Konu uyum oranı (0-1).
    pub overlap: f32,
    /// İlgili video listelerinde bu kanaldan kaç video görüldü.
    pub related_count: usize,
    pub from_topic: bool,
}

/// Bir alternatif kanalın *kendi* alternatiflerini aramak için kullanılacak
/// sorguyu üretir. `resolve_channel` tarafından deterministik çözülsün diye
/// serbest metin yerine `@handle` ya da kanal bağlantısı döner; ikisi de yoksa
/// kanal adına düşer.
pub fn followup_query(ch: &ChannelInfo) -> Option<String> {
    let h = ch.display_handle();
    if !h.is_empty() && h.chars().count() > 1 {
        return Some(h);
    }
    if !ch.id.is_empty() {
        return Some(format!("https://www.youtube.com/channel/{}", ch.id));
    }
    let t = ch.title.trim();
    if !t.is_empty() {
        return Some(t.to_string());
    }
    None
}

/// `find_alternatives` çağrısının sonucu.
#[derive(Clone, Debug)]
pub struct SearchOutcome {
    pub source: ChannelInfo,
    pub alternatives: Vec<Alternative>,
    pub queries: Vec<String>,
    pub topic_chips: Vec<String>,
    /// En güçlü konu kelimeleri (kelime, ağırlık) — arayüzde ipucu olarak kullanılabilir.
    pub top_tokens: Vec<(String, f32)>,
    pub scanned_video: Option<String>,
    pub elapsed_ms: u128,
    /// Aday puanlama dökümü (hata ayıklama için; `SPARK_DEBUG=1` ile yazdırılır).
    pub debug: Vec<String>,
}

// ---------------------------------------------------------------------------
// Üst düzey akış
// ---------------------------------------------------------------------------

/// Kullanıcı girdisini (URL, @handle, kanal kimliği veya ad) çözümleyip
/// ilgili/benzer kanalları döner. `progress` ilerleme mesajları için çağrılır.
pub fn find_alternatives(
    input: &str,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<SearchOutcome, String> {
    let started = Instant::now();
    let mut timings: Vec<String> = Vec::new();
    let mark = |name: &str, timings: &mut Vec<String>| {
        timings.push(format!("{name}={}ms", started.elapsed().as_millis()));
    };

    progress(i18n::tr("Kanal bilgileri alınıyor…"));
    let source = resolve_channel(input)?;
    mark("kaynak", &mut timings);

    // 2) RSS: son videolar (konu kelimeleri ve taranacak videolar için).
    progress(i18n::tr("Son videolar taranıyor…"));
    let entries = fetch_feed(&source.id).unwrap_or_default();
    mark("rss", &mut timings);
    let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();

    // 3) Konu modeli ve arama sorguları (son video başlıklarından beslenir).
    progress(i18n::tr("İçerik konuları çıkarılıyor…"));
    let topics = build_topics(&source, &titles);
    let queries = topics.queries.clone();

    // 4) Paralel: (a) en çok izlenen son videoların "ilgili" kanal listeleri,
    //           (b) konu bazlı kanal aramaları.
    let mut top_videos: Vec<(String, u64)> = entries
        .iter()
        .map(|e| (e.video_id.clone(), e.views))
        .collect();
    top_videos.sort_by_key(|a| std::cmp::Reverse(a.1));
    top_videos.truncate(4);
    let scanned_video = top_videos.first().map(|(v, _)| v.clone());

    progress(i18n::tr("İlgili videolar ve benzer kanallar taranıyor…"));
    let (related_map, search_results) = std::thread::scope(|scope| {
        let watch_handle = scope.spawn(|| collect_related_channels(&top_videos));
        let search_handle =
            scope.spawn(|| parallel_map(&queries, 3, |q| search_channels(q).unwrap_or_default()));
        (
            watch_handle.join().unwrap_or_default(),
            search_handle.join().unwrap_or_default(),
        )
    });
    mark("tarama", &mut timings);

    let source_title_tokens = tokens_set(&source.title);
    let mut by_id: HashMap<String, ChannelInfo> = HashMap::new();
    let mut topic_ids: HashSet<String> = HashSet::new();
    for list in search_results {
        for c in list {
            if c.id.is_empty() || c.id == source.id {
                continue;
            }
            topic_ids.insert(c.id.clone());
            by_id.entry(c.id.clone()).or_insert(c);
        }
    }

    // 6) Yalnızca ilgili videolarda görünen kanalları kanal sayfalarından
    //    zenginleştir (en çok tekrar edenlerden başlayarak).
    let mut related_only: Vec<(String, usize)> = related_map
        .iter()
        .filter(|(id, _)| **id != source.id && !by_id.contains_key(*id))
        .map(|(id, count)| (id.clone(), *count))
        .collect();
    related_only.sort_by_key(|a| std::cmp::Reverse(a.1));
    related_only.truncate(24);

    if !related_only.is_empty() {
        progress(i18n::tr("İlgili videolarda görülen kanallar inceleniyor…"));
        let ids: Vec<String> = related_only.iter().map(|(id, _)| id.clone()).collect();
        let fetched = parallel_map(&ids, 12, |id| {
            fetch_channel_page(&format!("https://www.youtube.com/channel/{id}"))
        });
        for c in fetched.into_iter().flatten() {
            if c.id != source.id {
                by_id.entry(c.id.clone()).or_insert(c);
            }
        }
    }

    mark("ilgili_zenginlestirme", &mut timings);

    // 7) Puanlama ve filtreleme.
    progress(i18n::tr("Adaylar puanlanıyor…"));
    let all: Vec<Alternative> = by_id
        .iter()
        .filter(|(_, c)| !is_same_channel_name(&c.title, &source_title_tokens))
        .filter(|(_, c)| !is_brand_channel(c, &topics))
        .map(|(id, c)| {
            let rel = related_map.get(id).copied().unwrap_or(0);
            let from_topic = topic_ids.contains(id);
            let s = score_candidate(c, &topics, rel);
            Alternative {
                channel: c.clone(),
                match_pct: 0,
                score: s.raw,
                overlap: s.overlap,
                related_count: rel,
                from_topic,
            }
        })
        .collect();

    let mut debug: Vec<String> = all
        .iter()
        .map(|a| {
            let s = score_candidate(&a.channel, &topics, a.related_count);
            format!(
                "{:<38} raw={:.3} ov={:.3} rel={} pop={:.2} subs={} topic={} strict={} relaxed={}",
                truncate_chars(&a.channel.title, 38),
                s.raw,
                s.overlap,
                a.related_count,
                s.pop,
                a.channel.subs.unwrap_or(0),
                a.from_topic,
                keep_strict(a),
                keep_relaxed(a),
            )
        })
        .collect();
    debug.sort();
    debug.push(format!("--- zamanlama: {}", timings.join(", ")));

    let mut scored: Vec<Alternative> = all.iter().filter(|a| keep_strict(a)).cloned().collect();
    if scored.len() < 16 {
        // Katı filtre yeterli sonuç bırakmadıysa gevşetilmiş eşikle tamamla.
        let have: HashSet<String> = scored.iter().map(|a| a.channel.id.clone()).collect();
        let extra: Vec<Alternative> = all
            .iter()
            .filter(|a| !have.contains(&a.channel.id) && keep_relaxed(a))
            .cloned()
            .collect();
        scored.extend(extra);
    }
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    scored.truncate(16);
    mark("puanlama", &mut timings);

    // 8) Nihai liste için eksik kanal bilgilerini tamamla.
    let needs_full: Vec<String> = scored
        .iter()
        .filter(|a| !a.channel.full_info)
        .map(|a| a.channel.id.clone())
        .collect();
    if !needs_full.is_empty() {
        progress(i18n::tr("Kanal profilleri tamamlanıyor…"));
        let fetched = parallel_map(&needs_full, 8, |id| {
            fetch_channel_page(&format!("https://www.youtube.com/channel/{id}"))
        });
        let mut full: HashMap<String, ChannelInfo> = HashMap::new();
        for c in fetched.into_iter().flatten() {
            full.insert(c.id.clone(), c);
        }
        for alt in &mut scored {
            if let Some(f) = full.remove(&alt.channel.id) {
                alt.channel = f;
            }
        }
    }

    mark("profil_tamamlama", &mut timings);

    // 9) Eşleşme yüzdesi + son sıralama.
    for alt in &mut scored {
        let s = score_candidate(&alt.channel, &topics, alt.related_count);
        alt.score = s.raw;
        alt.overlap = s.overlap;
        alt.match_pct = (50.0 + s.raw * 58.0).round().clamp(55.0, 97.0) as u8;
    }
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));

    Ok(SearchOutcome {
        source,
        alternatives: scored,
        queries,
        topic_chips: topics.chips.clone(),
        top_tokens: topics
            .top_tokens
            .iter()
            .take(15)
            .map(|t| (t.clone(), topics.weights.get(t).copied().unwrap_or(0.0)))
            .collect(),
        scanned_video,
        elapsed_ms: started.elapsed().as_millis(),
        debug,
    })
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

// ---------------------------------------------------------------------------
// Kanal çözümleme
// ---------------------------------------------------------------------------

/// Kullanıcı girdisini kanala dönüştürür.
pub fn resolve_channel(input: &str) -> Result<ChannelInfo, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(i18n::tr("Bir kanal adı, @handle veya YouTube kanal bağlantısı girin.").into());
    }
    let lower = raw.to_lowercase();

    if lower.contains("youtube.com") || lower.contains("youtu.be") {
        if lower.contains("/watch") || lower.contains("youtu.be/") || lower.contains("/shorts/") {
            return Err(i18n::tr(
                "Bu bir video bağlantısına benziyor. Lütfen kanal bağlantısı, @handle veya kanal adı girin.",
            )
            .into());
        }
        let url = normalize_channel_url(raw)?;
        return fetch_channel_page(&url);
    }

    if raw.starts_with('@') {
        return fetch_channel_page(&format!(
            "https://www.youtube.com/{}",
            raw.trim_end_matches('/')
        ));
    }

    if raw.starts_with("UC") && raw.len() == 24 {
        return fetch_channel_page(&format!("https://www.youtube.com/channel/{raw}"));
    }

    // Serbest metin: kanal araması yapıp en iyi eşleşmeyi al.
    let results = search_channels(raw)?;
    let best = results
        .iter()
        .find(|c| c.title.to_lowercase() == lower)
        .or_else(|| results.first())
        .cloned()
        .ok_or_else(|| tf!("“{}” ile eşleşen bir kanal bulunamadı.", raw))?;

    let page_url = format!("https://www.youtube.com/channel/{}", best.id);
    match fetch_channel_page(&page_url) {
        Ok(full) => Ok(full),
        Err(_) => Ok(best),
    }
}

/// Olası kanal URL biçimlerini standart bir kanal sayfası adresine çevirir.
fn normalize_channel_url(raw: &str) -> Result<String, String> {
    let base = "https://www.youtube.com";
    if let Some(idx) = raw.find("/channel/") {
        let id: String = raw[idx + "/channel/".len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !id.is_empty() {
            return Ok(format!("{base}/channel/{id}"));
        }
    }
    if let Some(idx) = raw.find("/@") {
        let handle: String = raw[idx + 1..]
            .chars()
            .take_while(|c| !matches!(c, '/' | '?' | '#'))
            .collect();
        if !handle.is_empty() {
            return Ok(format!("{base}/{handle}"));
        }
    }
    if let Some(idx) = raw.find("/c/") {
        let name: String = raw[idx + 3..]
            .chars()
            .take_while(|c| !matches!(c, '/' | '?' | '#'))
            .collect();
        if !name.is_empty() {
            return Ok(format!("{base}/c/{name}"));
        }
    }
    if let Some(idx) = raw.find("/user/") {
        let name: String = raw[idx + 6..]
            .chars()
            .take_while(|c| !matches!(c, '/' | '?' | '#'))
            .collect();
        if !name.is_empty() {
            return Ok(format!("{base}/user/{name}"));
        }
    }
    Err(
        i18n::tr("Bağlantıdan kanal adresi çıkarılamadı. Örn: https://www.youtube.com/@handle")
            .into(),
    )
}

/// Kanal sayfasını indirip ayrıştırır.
pub fn fetch_channel_page(url: &str) -> Result<ChannelInfo, String> {
    let html = http::get_text(url)?;
    parse_channel_page(&html).ok_or_else(|| {
        i18n::tr("Kanal sayfası ayrıştırılamadı. Bağlantıyı ya da adı kontrol edin.").to_string()
    })
}

/// Kanal sayfası HTML'inden `ChannelInfo` üretir.
pub fn parse_channel_page(html: &str) -> Option<ChannelInfo> {
    let data = extract_initial_data(html)?;
    let md = data.pointer("/metadata/channelMetadataRenderer")?;

    let id = md.get("externalId")?.as_str()?.to_string();
    let title = md
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let description = text::clean(md.get("description").and_then(Value::as_str).unwrap_or(""));
    let keywords = parse_keywords(md.get("keywords").and_then(Value::as_str).unwrap_or(""));

    let avatar_url = md
        .pointer("/avatar/thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(shrink_avatar_url)
        .unwrap_or_default();

    // Handle: vanityChannelUrl > ownerUrls
    let mut handle = String::new();
    if let Some(v) = md.get("vanityChannelUrl").and_then(Value::as_str)
        && let Some(idx) = v.find('@')
    {
        handle = v[idx..]
            .chars()
            .take_while(|c| !matches!(c, '/' | '?' | '#'))
            .collect();
    }
    if handle.is_empty()
        && let Some(s) = md.get("ownerUrls").and_then(Value::as_str)
        && let Some(idx) = s.find('@')
    {
        handle = s[idx..]
            .chars()
            .take_while(|c| !matches!(c, '\'' | '"' | ' ' | ']' | '/'))
            .collect();
    }

    // Abone sayısı ve video adedi başlık (header) bölümündeki erişilebilirlik etiketinde.
    let mut labels: Vec<&Value> = Vec::new();
    if let Some(header) = data.get("header") {
        find_all(header, "accessibilityLabel", &mut labels);
    }
    let subs_label = labels
        .iter()
        .filter_map(|v| v.as_str())
        .map(str::trim)
        .find(|s| is_stats_label(s));

    let (subs_raw, videos_text) = match subs_label {
        Some(label) => {
            // "4,93 milyon abone, 1,8 B video" veya "21.5 million subscribers, 560 videos"
            // (ondalık ayraç olan virgülden ayırmamak için yalnızca ", " ile böl.)
            let mut parts = label.split(", ");
            let first = parts.next().unwrap_or("").trim().to_string();
            let second = parts.next().unwrap_or("").trim().to_string();
            (first, second)
        }
        None => (String::new(), String::new()),
    };
    let subs = parse_compact_count(&subs_raw);
    let subs_text = compact_subs_text(&subs_raw);

    let handle = urldecode(&handle);
    let url = format!("https://www.youtube.com/channel/{id}");

    Some(ChannelInfo {
        id,
        title,
        handle,
        url,
        description,
        subs_text,
        subs,
        videos_text,
        avatar_url,
        keywords,
        full_info: true,
    })
}

/// Başlık bölümündeki sayısal istatistik etiketi mi? ("Abone ol" gibi buton
/// etiketlerini eler; rakam içermelerini ve uzunluklarını şart koşar.)
fn is_stats_label(s: &str) -> bool {
    let low = s.to_lowercase();
    let has_word = low.contains("abone") || low.contains("subscriber");
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    has_word && has_digit && s.len() <= 80 && !low.contains("abone ol")
}

// ---------------------------------------------------------------------------
// Kanal araması (sp=EgIQAg%3D%3D → yalnızca kanallar)
// ---------------------------------------------------------------------------

/// YouTube kanal araması. Sonuçlar `ChannelInfo` listesidir.
pub fn search_channels(query: &str) -> Result<Vec<ChannelInfo>, String> {
    let encoded = url_encode(query);
    let url = format!("https://www.youtube.com/results?search_query={encoded}&sp=EgIQAg%3D%3D");
    let html = http::get_text(&url)?;
    let data = extract_initial_data(&html)
        .ok_or_else(|| i18n::tr("Arama sayfası ayrıştırılamadı.").to_string())?;

    let mut renderers = Vec::new();
    find_all(&data, "channelRenderer", &mut renderers);
    let mut out = Vec::new();
    for r in renderers {
        if let Some(c) = channel_from_renderer(r) {
            out.push(c);
        }
    }
    Ok(out)
}

fn channel_from_renderer(v: &Value) -> Option<ChannelInfo> {
    let id = v.get("channelId")?.as_str()?.to_string();
    let title = value_text(v.get("title"))?;
    let description = text::clean(&value_text(v.get("descriptionSnippet")).unwrap_or_default());

    // Handle, navigationEndpoint içindeki canonicalBaseUrl'den gelir.
    let canonical = v
        .pointer("/navigationEndpoint/browseEndpoint/canonicalBaseUrl")
        .and_then(Value::as_str)
        .or_else(|| {
            v.pointer("/shortBylineText/runs/0/navigationEndpoint/browseEndpoint/canonicalBaseUrl")
                .and_then(Value::as_str)
        })
        .unwrap_or("");
    let handle = urldecode(canonical.trim_start_matches('/'));
    let url = format!("https://www.youtube.com/channel/{id}");

    // Abone sayısı: videoCountText.simpleText -> "21,5 Mn abone"
    let subs_text = value_text(v.get("videoCountText"))
        .or_else(|| {
            v.pointer("/videoCountText/accessibility/accessibilityData/label")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default();
    let subs = parse_compact_count(&subs_text);
    let subs_text = compact_subs_text(&subs_text);

    let avatar_url = v
        .pointer("/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(|u| {
            let u = if u.starts_with("//") {
                format!("https:{u}")
            } else {
                u.to_string()
            };
            shrink_avatar_url(&u)
        })
        .unwrap_or_default();

    Some(ChannelInfo {
        id,
        title,
        handle,
        url,
        description,
        subs_text,
        subs,
        videos_text: String::new(),
        avatar_url,
        keywords: Vec::new(),
        full_info: false,
    })
}

// ---------------------------------------------------------------------------
// RSS akışı
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct FeedEntry {
    pub video_id: String,
    pub title: String,
    pub views: u64,
    /// RSS'teki yayın zamanı (UNIX saniye). Kesin tarih için kullanılır.
    pub published: Option<i64>,
}

/// Kanalın son videolarını RSS akışından okur. (En yeni ~15 video)
pub fn fetch_feed(channel_id: &str) -> Result<Vec<FeedEntry>, String> {
    use quick_xml::events::Event;

    let url = format!("https://www.youtube.com/feeds/videos.xml?channel_id={channel_id}");
    let xml = http::get_text(&url)?;

    let mut reader = quick_xml::Reader::from_str(&xml);
    reader.config_mut().trim_text(true);

    let mut entries: Vec<FeedEntry> = Vec::new();
    let mut in_entry = false;
    let mut cur_tag = String::new();
    let mut cur = FeedEntry::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if name == "entry" {
                    in_entry = true;
                    cur = FeedEntry::default();
                } else if in_entry {
                    if name == "statistics" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"views" {
                                cur.views =
                                    String::from_utf8_lossy(&attr.value).parse().unwrap_or(0);
                            }
                        }
                    }
                    cur_tag = name;
                }
            }
            Ok(Event::Empty(e)) => {
                if in_entry && e.local_name().as_ref() == b"statistics" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"views" {
                            cur.views = String::from_utf8_lossy(&attr.value).parse().unwrap_or(0);
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if in_entry && !cur_tag.is_empty() {
                    let decoded = t.decode().map(|c| c.into_owned()).unwrap_or_default();
                    let unescaped = quick_xml::escape::unescape(&decoded)
                        .map(|c| c.into_owned())
                        .unwrap_or(decoded);
                    match cur_tag.as_str() {
                        "videoId" => cur.video_id.push_str(unescaped.trim()),
                        "title" => cur.title.push_str(unescaped.trim()),
                        "published" if cur.published.is_none() => {
                            cur.published = crate::date::parse_iso(unescaped.trim());
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name();
                if name.as_ref() == b"entry" && in_entry {
                    in_entry = false;
                    if !cur.video_id.is_empty() {
                        cur.title = text::clean(&cur.title);
                        entries.push(std::mem::take(&mut cur));
                    }
                }
                cur_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// İzleme sayfasından ilgili kanallar
// ---------------------------------------------------------------------------

/// İzleme sayfası verisindeki `lockupViewModel` kartlarında geçen kanalları
/// sayarak döner: (kanal kimliği, kaç video ile listelendiği).
fn related_channels_in_watch(data: &Value) -> Vec<(String, usize)> {
    let mut locks = Vec::new();
    find_all(data, "lockupViewModel", &mut locks);
    let mut counts: HashMap<String, usize> = HashMap::new();
    for lock in locks {
        if let Some(cid) = find_channel_id(lock) {
            *counts.entry(cid).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = counts.into_iter().collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.1));
    v
}

/// En çok izlenen son videoların izleme sayfalarından "ilgili" kanal
/// frekanslarını toplar (kanal kimliği → kaç videoda görüldüğü).
fn collect_related_channels(top_videos: &[(String, u64)]) -> HashMap<String, usize> {
    let pages = parallel_map(top_videos, 4, |(vid, _)| {
        http::get_text(&format!("https://www.youtube.com/watch?v={vid}"))
            .ok()
            .and_then(|html| extract_initial_data(&html))
    });
    let mut map: HashMap<String, usize> = HashMap::new();
    for data in pages.into_iter().flatten() {
        for (cid, count) in related_channels_in_watch(&data) {
            *map.entry(cid).or_default() += count;
        }
    }
    map
}

/// Bir JSON değeri içinde `browseId` alanı `UC…` olan ilk kanal kimliğini bulur.
fn find_channel_id(v: &Value) -> Option<String> {
    match v {
        Value::Object(map) => {
            if let Some(Value::String(s)) = map.get("browseId")
                && s.starts_with("UC")
                && s.len() == 24
            {
                return Some(s.clone());
            }
            for val in map.values() {
                if let Some(found) = find_channel_id(val) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for x in arr {
                if let Some(found) = find_channel_id(x) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Konu modeli (anahtar kelime/başlık/açıklama analizi)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct TopicModel {
    /// token → normalize ağırlık (en yüksek ağırlık 1.0).
    pub weights: HashMap<String, f32>,
    /// Tüm ağırlıkların toplamı (puan normalizasyonu için).
    #[allow(dead_code)]
    pub total_weight: f32,
    /// Arayüzde gösterilecek konu etiketleri.
    pub chips: Vec<String>,
    /// Arama için seçilen sorgular.
    pub queries: Vec<String>,
    /// Ağırlığına göre sıralı üst kelimeler.
    pub top_tokens: Vec<String>,
}

/// Kanal bilgilerinden ve son video başlıklarından konu modeli çıkarır.
pub fn build_topics(source: &ChannelInfo, video_titles: &[String]) -> TopicModel {
    let title_tokens = tokens_set(&source.title);
    let handle_tokens = tokens_set(&source.handle);

    // Kanal adı ve handle kelimeleri konu olarak sayılmaz (kendi kanalına
    // benzeyen çeviri/yan kanallara yönlendirmemek için).
    let mut name_tokens: HashSet<String> = title_tokens.clone();
    name_tokens.extend(handle_tokens.iter().cloned());

    let mut excluded: HashSet<String> = name_tokens.clone();
    excluded.extend(text::brand_words());

    let brand_words: HashSet<String> = text::brand_words().into_iter().collect();
    let name_related = |token: &str| -> bool {
        name_tokens.contains(token)
            || name_tokens
                .iter()
                .any(|n| n.chars().count() >= 4 && token.contains(n.as_str()))
    };

    let mut weights: HashMap<String, f32> = HashMap::new();
    // "Genel" kelimeler: kanalın kendi anahtar kelimeleri ya da açıklamasından
    // gelen, video başlıklarındaki ürün/konu adlarına göre daha çok kanalın
    // türünü tarif eden kelimeler (arama sorgusu seçiminde tercih edilir).
    let mut general: HashSet<String> = HashSet::new();
    let add = |token: &str, w: f32, weights: &mut HashMap<String, f32>, general: bool| {
        if text::is_topic_token(token) && !name_related(token) && !brand_words.contains(token) {
            *weights.entry(token.to_string()).or_insert(0.0) += w;
            if general {
                // general kümesine ekleme yeri çağıran tarafta yapılır
            }
        }
    };

    // 1) Kanal anahtar kelimeleri (sırayla azalan ağırlık; ifadeler az biraz daha güçlü)
    for (i, kw) in source.keywords.iter().take(15).enumerate() {
        let toks = tokenize(kw);
        let base = (1.0 - 0.03 * i as f32).max(0.55) + if toks.len() >= 2 { 0.10 } else { 0.0 };
        for tok in &toks {
            if text::is_topic_token(tok) && !name_related(tok) && !brand_words.contains(tok) {
                general.insert(tok.clone());
            }
            add(tok, base, &mut weights, true);
        }
    }

    // 2) Kanal açıklaması (her geçiş 0.35; en fazla 2 kez sayılır)
    let mut desc_counts: HashMap<String, usize> = HashMap::new();
    for tok in tokenize(&source.description) {
        *desc_counts.entry(tok).or_default() += 1;
    }
    for (tok, count) in &desc_counts {
        if text::is_topic_token(tok) && !name_related(tok) && !brand_words.contains(tok) {
            general.insert(tok.clone());
        }
        add(tok, 0.35 * (*count).min(2) as f32, &mut weights, true);
    }

    // 3) Son video başlıkları (taze ve içerikle doğrudan ilgili; en fazla 3 kez)
    let mut title_counts: HashMap<String, usize> = HashMap::new();
    for t in video_titles {
        for tok in tokenize(t) {
            *title_counts.entry(tok).or_default() += 1;
        }
    }
    for (tok, count) in &title_counts {
        add(tok, 0.30 * (*count).min(3) as f32, &mut weights, false);
    }

    // Zayıf/tek seferlik kelimeleri at ve normalize et (en yüksek ağırlık = 1.0).
    weights.retain(|_, w| *w >= 0.34);
    let max = weights.values().cloned().fold(0.0f32, f32::max).max(1e-3);
    for w in weights.values_mut() {
        *w /= max;
    }
    let total_weight: f32 = weights.values().sum();

    let mut top_tokens: Vec<String> = weights.keys().cloned().collect();
    top_tokens.sort_by(|a, b| weights[b].total_cmp(&weights[a]).then_with(|| a.cmp(b)));

    // Arayüz etiketleri: önce kanalın ifade anahtar kelimeleri, sonra üst kelimeler.
    let mut chips: Vec<String> = Vec::new();
    let mut used_lower: HashSet<String> = HashSet::new();
    for kw in &source.keywords {
        if chips.len() >= 4 {
            break;
        }
        let toks = tokenize(kw);
        if toks.is_empty() || toks.iter().all(|t| text::is_stopword(t)) {
            continue;
        }
        if toks.iter().any(|t| excluded.contains(t)) {
            continue;
        }
        if kw.chars().count() > 28 {
            continue;
        }
        if used_lower.insert(kw.to_lowercase()) {
            chips.push(text::title_case(kw));
        }
    }
    for tok in &top_tokens {
        if chips.len() >= 5 {
            break;
        }
        if used_lower.insert(tok.to_lowercase())
            && !chips
                .iter()
                .any(|c| text::fold_tr(c).contains(tok.as_str()))
        {
            chips.push(text::title_case(tok));
        }
    }

    // Arama sorguları: önce kanalın türünü tarif eden "genel" kelimeler,
    // ardından (gerekirse) en güçlü kelime + (varsa) çakışmayan ifade.
    const QUERY_BLOCKLIST: &[&str] = &["education", "learning", "teaching", "egitim", "bilgi"];
    let mut queries: Vec<String> = Vec::new();
    for tok in &top_tokens {
        if QUERY_BLOCKLIST.contains(&tok.as_str()) {
            continue;
        }
        if general.contains(tok) {
            queries.push(tok.clone());
            break;
        }
    }
    // İkinci sorgu: güçlü (>= 0.5) başka bir "genel" kelime varsa o,
    // yoksa en güçlü kelime (başlıklardan gelen ürün/konu adı olabilir).
    let general_candidate = top_tokens
        .iter()
        .find(|t| {
            general.contains(*t)
                && !QUERY_BLOCKLIST.contains(&t.as_str())
                && !queries.iter().any(|q| q == *t)
                && weights.get(*t).copied().unwrap_or(0.0) >= 0.5
        })
        .cloned();
    let second = general_candidate.or_else(|| {
        top_tokens
            .iter()
            .find(|t| !QUERY_BLOCKLIST.contains(&t.as_str()) && !queries.iter().any(|q| q == *t))
            .cloned()
    });
    if let Some(tok) = second
        && !queries.contains(&tok)
    {
        queries.push(tok);
    }
    for kw in &source.keywords {
        let toks = tokenize(kw);
        if toks.len() < 2 || toks.len() > 3 {
            continue;
        }
        if toks.iter().all(|t| text::is_stopword(t)) {
            continue;
        }
        if toks.iter().any(|t| name_tokens.contains(t)) {
            continue;
        }
        if toks.iter().any(|t| queries.iter().any(|q| q == t)) {
            continue;
        }
        if kw.chars().count() <= 32 {
            let q = kw.to_lowercase();
            if !queries.contains(&q) {
                queries.push(q);
            }
            break;
        }
    }
    if queries.is_empty() && !source.title.trim().is_empty() {
        queries.push(source.title.clone()); // son çare
    }

    TopicModel {
        weights,
        total_weight,
        chips,
        queries,
        top_tokens,
    }
}

/// Adayın tüm metinlerinde (başlık, açıklama, handle, anahtar kelimeler)
/// geçen konu kelimelerinin ağırlıklı oranı. Diller arası eşleşme için
/// çeviri çiftleri de hesaba katılır.
fn topic_overlap(channel: &ChannelInfo, topics: &TopicModel) -> f32 {
    let mut hay: HashSet<String> = HashSet::new();
    for t in tokenize(&channel.title) {
        hay.insert(t);
    }
    for t in tokenize(&channel.description) {
        hay.insert(t);
    }
    for t in tokenize(&channel.handle) {
        hay.insert(t);
    }
    for kw in &channel.keywords {
        for t in tokenize(kw) {
            hay.insert(t);
        }
    }
    let mut overlap = 0.0f32;
    for (tok, w) in &topics.weights {
        if text::topic_matches(tok, &hay) {
            overlap += *w;
        }
    }
    // Ağırlıklar en yüksek 1.0 olacak şekilde normalize edildi; 3.0 birimlik
    // eşleşme "tam uyum" kabul edilir.
    (overlap / 3.0).min(1.0)
}

#[derive(Clone, Copy, Debug)]
struct CandidateScore {
    raw: f32,
    overlap: f32,
    pop: f32,
}

/// Puanlama: konu uyumu + ilgili videolarda görülme + popülerlik.
fn score_candidate(
    channel: &ChannelInfo,
    topics: &TopicModel,
    related_count: usize,
) -> CandidateScore {
    let overlap = topic_overlap(channel, topics);
    let rel = (related_count as f32 / 3.0).clamp(0.0, 1.0);
    let subs = channel.subs.unwrap_or(0) as f64;
    let pop = (((subs + 1.0).log10() as f32) - 2.5).clamp(0.0, 4.5) / 4.5;
    let raw = 0.58 * overlap + 0.24 * rel + 0.18 * pop;
    CandidateScore { raw, overlap, pop }
}

/// Katı filtre: anlamlı bir konu/ilişki sinyali ve makul büyüklük şartı.
fn keep_strict(alt: &Alternative) -> bool {
    let subs = alt.channel.subs.unwrap_or(0);
    if alt.related_count >= 2 {
        return alt.overlap >= 0.09;
    }
    if alt.related_count == 1 {
        return alt.overlap >= 0.12 && subs >= 5_000;
    }
    alt.from_topic && subs >= 20_000 && alt.overlap >= 0.25
}

/// Gevşetilmiş filtre: katı filtre çok az sonuç verdiğinde kullanılır.
fn keep_relaxed(alt: &Alternative) -> bool {
    let subs = alt.channel.subs.unwrap_or(0);
    if alt.related_count >= 1 {
        return alt.overlap >= 0.08;
    }
    alt.from_topic && subs >= 1_000 && alt.overlap >= 0.10
}

/// Tek kelimelik kanal adı, konu modelindeki güçlü bir kelimeyle aynıysa
/// (ör. ürün/marka kanalları: "Apple", "Meta") adayı eler.
fn is_brand_channel(channel: &ChannelInfo, topics: &TopicModel) -> bool {
    let toks = tokenize(&channel.title);
    if toks.len() != 1 {
        return false;
    }
    topics.weights.get(&toks[0]).is_some_and(|w| *w >= 0.5)
}

/// Aday başlığı, kaynak kanalın adını içeriyorsa (çeviri/yan kanallar) eler.
fn is_same_channel_name(candidate_title: &str, source_title_tokens: &HashSet<String>) -> bool {
    if source_title_tokens.is_empty() {
        return false;
    }
    let cand = tokens_set(candidate_title);
    source_title_tokens.iter().all(|t| cand.contains(t))
}

// ---------------------------------------------------------------------------
// Küçük yardımcılar
// ---------------------------------------------------------------------------

/// HTML içindeki ilk `ytInitialData` JSON'unu çıkarır.
/// Hem `<script id="yt-initial-data">…</script>` hem `var ytInitialData = {...};`
/// biçimlerini destekler.
pub fn extract_initial_data(html: &str) -> Option<Value> {
    // 1) Yeni biçim: <script id="yt-initial-data" ...>{...}</script>
    if let Some(pos) = html.find("id=\"yt-initial-data\"")
        && let Some(gt_rel) = html[pos..].find('>')
    {
        let start = pos + gt_rel + 1;
        if let Some(end_rel) = html[start..].find("</script>") {
            let raw = html[start..start + end_rel].trim();
            if let Ok(v) = serde_json::from_str::<Value>(raw) {
                return Some(v);
            }
        }
    }
    // 2) Klasik biçim: var ytInitialData = {...};
    for marker in ["var ytInitialData = ", "window[\"ytInitialData\"] = "] {
        if let Some(pos) = html.find(marker) {
            let start = pos + marker.len();
            let slice = html[start..].trim_start();
            if let Some(raw) = scan_json_object(slice)
                && let Ok(v) = serde_json::from_str::<Value>(raw)
            {
                return Some(v);
            }
        }
    }
    None
}

/// Dize/kaçış kurallarına dikkat ederek `{` ile başlayan JSON nesnesinin sonunu bulur.
fn scan_json_object(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'{') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&s[..=i]);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// JSON içinde verilen anahtara ait tüm değerleri toplar (özyinelemeli).
fn find_all<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                if k == key {
                    out.push(val);
                }
                find_all(val, key, out);
            }
        }
        Value::Array(arr) => {
            for x in arr {
                find_all(x, key, out);
            }
        }
        _ => {}
    }
}

/// `simpleText`, `content` veya `runs` alanlarından metin çıkarır.
fn value_text(v: Option<&Value>) -> Option<String> {
    let v = v?;
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(s) = v.get("simpleText").and_then(Value::as_str) {
        return Some(s.to_string());
    }
    if let Some(s) = v.get("content").and_then(Value::as_str) {
        return Some(s.to_string());
    }
    if let Some(runs) = v.get("runs").and_then(Value::as_array) {
        let text: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect();
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

/// Kanalın anahtar kelime dizesini listeye ayırır.
/// Örn: `"science videos" science "science education"` → ["science videos", "science", "science education"]
pub fn parse_keywords(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for c in raw.chars() {
        match c {
            '"' => {
                if in_quote {
                    let s = cur.trim();
                    if !s.is_empty() {
                        out.push(s.to_string());
                    }
                    cur.clear();
                    in_quote = false;
                } else {
                    let s = cur.trim();
                    if !s.is_empty() {
                        out.push(s.to_string());
                    }
                    cur.clear();
                    in_quote = true;
                }
            }
            c if !in_quote && c.is_whitespace() => {
                let s = cur.trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    let s = cur.trim();
    if !s.is_empty() {
        out.push(s.to_string());
    }
    out
}

/// Avatar adresini küçük (176 px) boyuta indirger.
pub fn shrink_avatar_url(url: &str) -> String {
    // =s900-c-k-c0x00ffffff-no-rj → =s176-c-k-c0x00ffffff-no-rj
    if let Some(i) = url.find("=s") {
        let rest = &url[i + 2..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let after = &url[i + 2 + digits.len()..];
            return format!("{}176{}", &url[..i + 2], after);
        }
    }
    // =w100-h100-c-k... biçimi (bazı avatarlar) → =w176-h176-c-k...
    if let Some(i) = url.find("=w") {
        let rest = &url[i + 2..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let after = &url[i + 2 + digits.len()..];
            if let Some(rest2) = after.strip_prefix("-h") {
                let d2: String = rest2.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !d2.is_empty() {
                    let tail = &after[2 + d2.len()..];
                    return format!("{}176-h176{}", &url[..i + 2], tail);
                }
            }
            return format!("{}176{}", &url[..i + 2], after);
        }
    }
    url.to_string()
}

/// "21,5 milyon abone" → "21,5 Mn abone" gibi kısa biçime çevirir.
pub fn compact_subs_text(text: &str) -> String {
    let mut s = text.to_string();
    for (from, to) in [
        ("milyon", "Mn"),
        ("milyar", "Mr"),
        ("bin", "B"),
        ("million", "Mn"),
        ("billion", "Mr"),
        ("thousand", "B"),
    ] {
        s = s.replace(from, to);
    }
    text::clean(&s)
}

/// "21,5 Mn" / "1,8 B" / "213 bin" / "21.5 million" gibi metinlerden sayı üretir.
pub fn parse_compact_count(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let chars: Vec<char> = t.chars().collect();
    let mut idx = 0;
    let mut num = String::new();
    while idx < chars.len() {
        let c = chars[idx];
        if c.is_ascii_digit() || c == ',' || c == '.' {
            num.push(c);
            idx += 1;
        } else {
            break;
        }
    }
    if num.is_empty() || !num.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }

    // Ondalık/ayraç normalize et.
    let normalized = if num.contains(',') {
        // Türkçe biçim: "21,5" → 21.5 | "1.234,5" → 1234.5
        num.replace('.', "").replace(',', ".")
    } else if num.contains('.') {
        let parts: Vec<&str> = num.split('.').collect();
        if parts.len() > 1 && parts.iter().skip(1).all(|p| p.len() == 3) {
            num.replace('.', "") // "1.234" → 1234 (binlik ayraç)
        } else {
            num.clone() // "21.5" → 21.5
        }
    } else {
        num.clone()
    };
    let value: f64 = normalized.parse().ok()?;

    let rest = chars[idx..].iter().collect::<String>();
    let suffix: String = rest
        .trim_start()
        .to_lowercase()
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect();
    let lower_all = t.to_lowercase();
    let turkish = lower_all.contains("abone");

    let mult: f64 = match suffix.as_str() {
        "mn" | "milyon" | "million" | "m" => 1e6,
        "mr" | "milyar" | "billion" | "bn" => 1e9,
        "b" if turkish => 1e3,
        "b" => 1e9,
        "bin" | "thousand" | "k" => 1e3,
        _ => 1.0,
    };
    let val = (value * mult).round();
    if val.is_finite() && val >= 0.0 {
        Some(val as u64)
    } else {
        None
    }
}

/// `%C4%B1` gibi yüzde kodlamalı parçaları çözer (handle'lar için).
fn urldecode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Küçük bir paralel `map`: işleri en fazla `workers` iş parçacığıyla yapar,
/// sonuçları giriş sırasını koruyarak döner.
fn parallel_map<T, R, F>(items: &[T], workers: usize, f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    if items.is_empty() {
        return Vec::new();
    }
    let workers = workers.max(1).min(items.len());
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<R>>> = (0..items.len()).map(|_| Mutex::new(None)).collect();

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= items.len() {
                        break;
                    }
                    let result = f(&items[i]);
                    *slots[i].lock().unwrap() = Some(result);
                }
            });
        }
    });

    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .unwrap()
                .expect("paralel görev sonuç üretmedi")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(handle: &str, id: &str, title: &str) -> ChannelInfo {
        ChannelInfo {
            id: id.to_string(),
            title: title.to_string(),
            handle: handle.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn followup_query_prefers_handle() {
        let c = ch("@veritasium", "UC1234567890123456789012", "Veritasium");
        assert_eq!(followup_query(&c).as_deref(), Some("@veritasium"));
    }

    #[test]
    fn followup_query_adds_at_sign_to_bare_handle() {
        let c = ch("veritasium", "UC1234567890123456789012", "Veritasium");
        assert_eq!(followup_query(&c).as_deref(), Some("@veritasium"));
    }

    #[test]
    fn followup_query_falls_back_to_channel_url() {
        let c = ch("", "UC1234567890123456789012", "Bir Kanal");
        assert_eq!(
            followup_query(&c).as_deref(),
            Some("https://www.youtube.com/channel/UC1234567890123456789012")
        );
    }

    #[test]
    fn followup_query_falls_back_to_title_then_none() {
        let c = ch("", "", "  Bir Kanal  ");
        assert_eq!(followup_query(&c).as_deref(), Some("Bir Kanal"));
        let empty = ch("", "", "   ");
        assert_eq!(followup_query(&empty), None);
    }

    #[test]
    fn normalizes_channel_urls() {
        assert_eq!(
            normalize_channel_url("https://www.youtube.com/@kurzgesagt/videos").unwrap(),
            "https://www.youtube.com/@kurzgesagt"
        );
        assert_eq!(
            normalize_channel_url(
                "https://www.youtube.com/channel/UC1234567890123456789012?si=abc"
            )
            .unwrap(),
            "https://www.youtube.com/channel/UC1234567890123456789012"
        );
        assert_eq!(
            normalize_channel_url("https://www.youtube.com/c/SomeName?feature=1").unwrap(),
            "https://www.youtube.com/c/SomeName"
        );
        assert_eq!(
            normalize_channel_url("https://www.youtube.com/user/OldUser/videos").unwrap(),
            "https://www.youtube.com/user/OldUser"
        );
        assert_eq!(
            normalize_channel_url("https://www.youtube.com/@TEDEd/").unwrap(),
            "https://www.youtube.com/@TEDEd"
        );
        assert!(normalize_channel_url("https://www.youtube.com/").is_err());
    }

    #[test]
    fn keywords_quotes_and_whitespace() {
        assert_eq!(
            parse_keywords("science videos \"science education\" tech"),
            ["science", "videos", "science education", "tech"]
        );
        assert_eq!(parse_keywords("  \"  \"  "), Vec::<String>::new());
    }

    #[test]
    fn avatar_url_shrinks_to_176() {
        assert_eq!(
            shrink_avatar_url("https://yt3.example/abc=s900-c-k-c0x00ffffff-no-rj"),
            "https://yt3.example/abc=s176-c-k-c0x00ffffff-no-rj"
        );
        assert_eq!(
            shrink_avatar_url("https://yt3.example/abc=w100-h100-c-k"),
            "https://yt3.example/abc=w176-h176-c-k"
        );
        assert_eq!(
            shrink_avatar_url("https://yt3.example/abc=w64-c-k"),
            "https://yt3.example/abc=w176-c-k"
        );
        assert_eq!(
            shrink_avatar_url("https://yt3.example/abc"),
            "https://yt3.example/abc"
        );
    }

    #[test]
    fn compact_subscriber_texts() {
        assert_eq!(compact_subs_text("21,5 milyon abone"), "21,5 Mn abone");
        assert_eq!(
            compact_subs_text("1.2 billion subscribers"),
            "1.2 Mr subscribers"
        );
        assert_eq!(parse_compact_count("21,5 Mn abone"), Some(21_500_000));
        assert_eq!(parse_compact_count("1,8 B abone"), Some(1_800));
        assert_eq!(parse_compact_count("860 B abone"), Some(860_000));
        assert_eq!(parse_compact_count("213 bin"), Some(213_000));
        assert_eq!(
            parse_compact_count("21.5 million subscribers"),
            Some(21_500_000)
        );
        assert_eq!(parse_compact_count("1.2B subscribers"), Some(1_200_000_000));
        assert_eq!(parse_compact_count("1.234"), Some(1234));
        assert_eq!(parse_compact_count(""), None);
        assert_eq!(parse_compact_count("abone"), None);
    }

    #[test]
    fn url_coding_roundtrip() {
        assert_eq!(url_encode("TED Ed"), "TED%20Ed");
        assert_eq!(urldecode("TED%20Ed"), "TED Ed");
        assert_eq!(urldecode("%C4%B1%C4%9F%C4%B1r"), "ığır");
        assert_eq!(url_encode("a-b_c.d~"), "a-b_c.d~");
    }

    #[test]
    fn initial_data_extraction() {
        let script =
            r#"<html><script id="yt-initial-data" nonce="x">{"a":{"b":1}}</script></html>"#;
        let v = extract_initial_data(script).expect("script biçimi okunmalı");
        assert_eq!(v.pointer("/a/b").and_then(Value::as_u64), Some(1));

        let classic = r#"<html><script>var ytInitialData = {"x":"}"};</script></html>"#;
        let v = extract_initial_data(classic).expect("var biçimi okunmalı");
        assert_eq!(v.get("x").and_then(Value::as_str), Some("}"));

        assert!(extract_initial_data("<html><body>veri yok</body></html>").is_none());

        let nested = r#"{"a":"}{","b":{"c":1}} kalan"#;
        assert_eq!(scan_json_object(nested), Some(r#"{"a":"}{","b":{"c":1}}"#));
        assert_eq!(scan_json_object("kalan"), None);
    }

    #[test]
    fn parses_channel_page() {
        let json = r#"{
            "metadata":{"channelMetadataRenderer":{
                "externalId":"UC123",
                "title":"Test Kanalı",
                "description":"  Merhaba   dünya  ",
                "keywords":"bilim \"uzay\"",
                "vanityChannelUrl":"https://www.youtube.com/@testkanal",
                "avatar":{"thumbnails":[{"url":"https://yt3.example/a=s900-c-k"}]}
            }},
            "header":{"dummy":{"accessibilityLabel":"4,93 milyon abone, 1,8 B video"}}
        }"#;
        let html = format!("<script id=\"yt-initial-data\">{json}</script>");
        let c = parse_channel_page(&html).expect("kanal sayfası ayrıştırılmalı");
        assert_eq!(c.id, "UC123");
        assert_eq!(c.title, "Test Kanalı");
        assert_eq!(c.handle, "@testkanal");
        assert_eq!(c.url, "https://www.youtube.com/channel/UC123");
        assert_eq!(c.description, "Merhaba dünya");
        assert_eq!(c.subs, Some(4_930_000));
        assert_eq!(c.subs_text, "4,93 Mn abone");
        assert_eq!(c.videos_text, "1,8 B video");
        assert_eq!(c.keywords, vec!["bilim", "uzay"]);
        assert_eq!(c.avatar_url, "https://yt3.example/a=s176-c-k");
        assert!(c.full_info);
    }
}
