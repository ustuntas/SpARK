//! Kanal videoları ve transkript veri katmanı.
//!
//! - Kanalın `/videos` sayfasındaki `ytInitialData` ayrıştırılır; devam
//!   belirteciyle (`youtubei/v1/browse`) daha eski sayfalar isteğe bağlı alınır.
//! - Yayın tarihleri için kanal RSS akışı kesin zaman damgası sağlar; daha eski
//!   videolarda YouTube'un Türkçe göreli metni ("2 hafta önce") yaklaşık tarihe
//!   çevrilir.
//! - Transkript ve video indirme işleri sistemdeki `yt-dlp` ikilisiyle yapılır
//!   (altyazı dili listesi `--list-subs` çıktısından seçilir; otomatik çeviri
//!   kotalarına takılmamak için yalnızca özgün/elle eklenmiş altyazılar istenir).

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::date;
use crate::http;
use crate::i18n;
use crate::settings::TranscriptPref;
use crate::tf;
use crate::youtube::{self, ChannelInfo};

const MAX_INITIAL_VIDEOS: usize = 240;
const PAGE_SIZE_HINT: usize = 30;

// ---------------------------------------------------------------------------
// Veri modelleri
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct VideoItem {
    pub id: String,
    pub title: String,
    pub thumb_url: String,
    /// "37:28" biçiminde süre.
    pub duration: String,
    pub duration_secs: u32,
    /// "10 Mn görüntüleme" gibi ham metin.
    pub views_text: String,
    pub views: Option<u64>,
    /// İnsan okunur yayın bilgisi: "7 Ara 2026" (kesin) ya da "2 hafta önce".
    pub published_text: String,
    /// Yaklaşık/kesin yayın zamanı (UNIX saniye).
    pub published: Option<i64>,
    /// RSS'ten kesin tarih geldiyse `true`.
    pub exact_date: bool,
}

#[derive(Clone, Debug)]
pub struct ChannelVideos {
    pub channel: ChannelInfo,
    pub videos: Vec<VideoItem>,
    pub continuation: Option<String>,
    pub api_key: String,
    pub client_version: String,
}

impl ChannelVideos {
    pub fn has_more(&self) -> bool {
        self.continuation.is_some()
    }
}

#[derive(Clone, Debug)]
struct ParsedPage {
    videos: Vec<VideoItem>,
    continuation: Option<String>,
    api_key: String,
    client_version: String,
}

// ---------------------------------------------------------------------------
// Kanal videoları
// ---------------------------------------------------------------------------

/// Kanalın video listesini getirir. İlk sayfadan başlayıp 90 günlük pencereyi
/// kapsayacak kadar (en fazla 240 video) sayfa ekler; kalanı `continuation` ile
/// sonradan `fetch_more_videos` ile alınabilir.
pub fn fetch_channel_videos(
    channel: &ChannelInfo,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<ChannelVideos, String> {
    progress(i18n::tr("Kanal videoları getiriliyor…"));
    let base_url = if !channel.id.is_empty() {
        format!("https://www.youtube.com/channel/{}/videos", channel.id)
    } else {
        format!("{}/videos", channel.url.trim_end_matches('/'))
    };
    let html = http::get_text(&base_url)?;
    let mut page = parse_videos_html(&html).ok_or_else(|| {
        i18n::tr("Kanalın video listesi ayrıştırılamadı. Kanalda video olmayabilir.").to_string()
    })?;

    // RSS akışı: son ~15 video için kesin yayın tarihi ve görüntülenme sayısı.
    let mut rss: HashMap<String, (i64, u64)> = HashMap::new();
    if !channel.id.is_empty()
        && let Ok(entries) = youtube::fetch_feed(&channel.id)
    {
        for e in entries {
            if let Some(ts) = e.published {
                rss.insert(e.video_id, (ts, e.views));
            }
        }
    }
    apply_rss(&mut page.videos, &rss);

    // İlk sayfa + 90 günlük pencereyi kapsayana kadar devam sayfaları.
    let mut all = page.videos;
    let mut cont = page.continuation;
    let api_key = page.api_key;
    let client_version = page.client_version;
    let now = date::unix_now();
    let ninety_days = 90 * 86_400;

    let mut guard = 0;
    while let Some(token) = cont.clone() {
        if all.len() >= MAX_INITIAL_VIDEOS {
            break;
        }
        let oldest = all.last().and_then(|v| v.published);
        // Son yükleme 90 günden eskiyse ve elimizde yeterince video varsa dur.
        if let Some(ts) = oldest
            && ts < now - ninety_days
            && all.len() >= PAGE_SIZE_HINT
        {
            break;
        }
        guard += 1;
        if guard > 12 {
            break;
        }
        progress(&tf!(
            "Daha eski videolar getiriliyor… ({} video)",
            all.len()
        ));
        match fetch_continuation(&api_key, &client_version, &token) {
            Ok((mut items, next)) => {
                if items.is_empty() && next.is_none() {
                    cont = None;
                    break;
                }
                apply_rss(&mut items, &rss);
                all.extend(items);
                cont = next;
            }
            Err(_) => {
                // Devam sayfası alınamadı: eldeki listeyle devam et.
                break;
            }
        }
    }

    Ok(ChannelVideos {
        channel: channel.clone(),
        videos: all,
        continuation: cont,
        api_key,
        client_version,
    })
}

/// Devam belirteciyle bir sonraki video sayfasını getirir ("Daha fazla yükle").
pub fn fetch_more_videos(
    state: &ChannelVideos,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<(Vec<VideoItem>, Option<String>), String> {
    let Some(token) = state.continuation.clone() else {
        return Ok((Vec::new(), None));
    };
    progress(i18n::tr("Daha fazla video getiriliyor…"));
    let (items, next) = fetch_continuation(&state.api_key, &state.client_version, &token)?;
    Ok((items, next))
}

fn apply_rss(videos: &mut [VideoItem], rss: &HashMap<String, (i64, u64)>) {
    for v in videos {
        if let Some((ts, views)) = rss.get(&v.id) {
            v.published = Some(*ts);
            v.published_text = date::format_date_tr(*ts);
            v.exact_date = true;
            if v.views.is_none() && *views > 0 {
                v.views = Some(*views);
            }
        }
    }
}

fn fetch_continuation(
    api_key: &str,
    client_version: &str,
    token: &str,
) -> Result<(Vec<VideoItem>, Option<String>), String> {
    let url = format!("https://www.youtube.com/youtubei/v1/browse?key={api_key}&prettyPrint=false");
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": client_version,
                "hl": "tr",
                "gl": "TR",
            }
        },
        "continuation": token,
    });
    let resp = http::post_json(&url, &body.to_string())?;
    let data: Value =
        serde_json::from_str(&resp).map_err(|e| tf!("Devam yanıtı çözümlenemedi: {}", e))?;

    let mut items: Vec<&Value> = Vec::new();
    collect_arrays(&data, "continuationItems", &mut items);
    let mut videos: Vec<VideoItem> = Vec::new();
    let mut next: Option<String> = None;
    for arr in items {
        if let Some(list) = arr.as_array() {
            for it in list {
                parse_grid_item(it, &mut videos, &mut next);
            }
        }
    }
    Ok((videos, next))
}

fn collect_arrays<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                if k == key {
                    out.push(val);
                }
                collect_arrays(val, key, out);
            }
        }
        Value::Array(arr) => {
            for x in arr {
                collect_arrays(x, key, out);
            }
        }
        _ => {}
    }
}

/// `/videos` sayfası HTML'ini ayrıştırır.
fn parse_videos_html(html: &str) -> Option<ParsedPage> {
    let data = youtube::extract_initial_data(html)?;
    let api_key = extract_cfg_str(html, "INNERTUBE_API_KEY").unwrap_or_default();
    let client_version = extract_cfg_str(html, "INNERTUBE_CLIENT_VERSION").unwrap_or_default();

    // Videolar sekmesinin richGridRenderer içeriğini bul.
    let mut grids: Vec<&Value> = Vec::new();
    find_key(&data, "richGridRenderer", &mut grids);
    let mut contents: Option<&Vec<Value>> = None;
    for g in grids {
        if let Some(items) = g.get("contents").and_then(Value::as_array)
            && items.iter().any(|it| it.get("richItemRenderer").is_some())
        {
            contents = Some(items);
            break;
        }
    }
    let contents = contents?;

    let mut videos: Vec<VideoItem> = Vec::new();
    let mut next: Option<String> = None;
    for it in contents {
        parse_grid_item(it, &mut videos, &mut next);
    }

    // Eski düzen yedeği: doğrudan `videoRenderer` kartları.
    if videos.is_empty() {
        let mut renders: Vec<&Value> = Vec::new();
        find_key(&data, "videoRenderer", &mut renders);
        for r in renders {
            if let Some(v) = parse_video_renderer(r) {
                videos.push(v);
            }
        }
    }

    Some(ParsedPage {
        videos,
        continuation: next,
        api_key,
        client_version,
    })
}

fn find_key<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                if k == key {
                    out.push(val);
                }
                find_key(val, key, out);
            }
        }
        Value::Array(arr) => {
            for x in arr {
                find_key(x, key, out);
            }
        }
        _ => {}
    }
}

fn extract_cfg_str(html: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let i = html.find(&pat)? + pat.len();
    let rest = &html[i..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn parse_grid_item(item: &Value, out: &mut Vec<VideoItem>, next: &mut Option<String>) {
    if let Some(cont) = item.get("continuationItemRenderer") {
        if let Some(tok) = cont
            .pointer("/continuationEndpoint/continuationCommand/token")
            .and_then(Value::as_str)
        {
            *next = Some(tok.to_string());
        }
        return;
    }
    let Some(content) = item.get("richItemRenderer").and_then(|r| r.get("content")) else {
        return;
    };
    if let Some(lock) = content.get("lockupViewModel") {
        if let Some(v) = parse_lockup(lock) {
            out.push(v);
        }
    } else if let Some(vr) = content.get("videoRenderer")
        && let Some(v) = parse_video_renderer(vr)
    {
        out.push(v);
    }
}

/// Yeni kart biçimi (`lockupViewModel`).
fn parse_lockup(lock: &Value) -> Option<VideoItem> {
    let id = lock.get("contentId").and_then(Value::as_str)?.to_string();
    let md = lock
        .pointer("/metadata/lockupMetadataViewModel")
        .unwrap_or(&Value::Null);
    let title = md
        .pointer("/title/content")
        .and_then(Value::as_str)
        .or_else(|| md.pointer("/title/simpleText").and_then(Value::as_str))
        .or_else(|| md.pointer("/title/runs/0/text").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();

    let mut views_text = String::new();
    let mut published_text = String::new();
    if let Some(rows) = md
        .pointer("/metadata/contentMetadataViewModel/metadataRows")
        .and_then(Value::as_array)
    {
        for row in rows {
            if let Some(parts) = row.get("metadataParts").and_then(Value::as_array) {
                for part in parts {
                    let text = part
                        .pointer("/text/content")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let label = part
                        .get("accessibilityLabel")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let both = format!("{text} {label}").to_lowercase();
                    if both.contains("önce") || both.contains("ago") {
                        if published_text.is_empty() {
                            published_text = if !label.is_empty() {
                                label.to_string()
                            } else {
                                text.to_string()
                            };
                        }
                    } else if views_text.is_empty() {
                        views_text = if !text.is_empty() {
                            text.to_string()
                        } else {
                            label.to_string()
                        };
                    }
                }
            }
        }
    }

    let duration = lock
        .pointer("/contentImage/thumbnailViewModel/overlays")
        .and_then(Value::as_array)
        .and_then(|overlays| {
            for ov in overlays {
                if let Some(badges) = ov
                    .pointer("/thumbnailBottomOverlayViewModel/badges")
                    .and_then(Value::as_array)
                {
                    for b in badges {
                        if let Some(t) = b
                            .pointer("/thumbnailBadgeViewModel/text")
                            .and_then(Value::as_str)
                        {
                            return Some(t.to_string());
                        }
                    }
                }
            }
            None
        })
        .unwrap_or_default();

    Some(build_video_item(
        id,
        title,
        views_text,
        published_text,
        duration,
    ))
}

/// Eski kart biçimi (`videoRenderer`).
fn parse_video_renderer(vr: &Value) -> Option<VideoItem> {
    let id = vr.get("videoId").and_then(Value::as_str)?.to_string();
    let title = vr
        .pointer("/title/runs/0/text")
        .and_then(Value::as_str)
        .or_else(|| vr.pointer("/title/simpleText").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();
    let views_text = vr
        .pointer("/viewCountText/simpleText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let published_text = vr
        .pointer("/publishedTimeText/simpleText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let duration = vr
        .pointer("/lengthText/simpleText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(build_video_item(
        id,
        title,
        views_text,
        published_text,
        duration,
    ))
}

fn build_video_item(
    id: String,
    title: String,
    views_text: String,
    published_text: String,
    duration: String,
) -> VideoItem {
    let duration_secs = date::parse_duration(&duration).unwrap_or(0);
    let published = date::parse_relative_tr(&published_text);
    let views = parse_views(&views_text);
    let views_text = if views_text.is_empty() {
        String::new()
    } else if views_text.to_lowercase().contains("görüntüleme")
        || views_text.to_lowercase().contains("izlenme")
    {
        views_text
    } else {
        format!("{views_text} {}", i18n::tr("görüntüleme"))
    };
    VideoItem {
        thumb_url: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
        id,
        title: crate::text::clean(&title),
        duration,
        duration_secs,
        views_text,
        views,
        published_text,
        published,
        exact_date: false,
    }
}

/// "10 Mn görüntüleme", "1,2 B görüntüleme", "543 B izlenme", "21 Mn" gibi
/// metinlerden sayısal görüntülenme üretir.
pub fn parse_views(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let lower = t.to_lowercase();
    let chars: Vec<char> = t.chars().collect();
    let mut idx = 0;
    let mut num = String::new();
    while idx < chars.len()
        && (chars[idx].is_ascii_digit() || chars[idx] == ',' || chars[idx] == '.')
    {
        num.push(chars[idx]);
        idx += 1;
    }
    if num.is_empty() || !num.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let normalized = if num.contains(',') {
        num.replace('.', "").replace(',', ".")
    } else if num.contains('.') {
        let parts: Vec<&str> = num.split('.').collect();
        if parts.len() > 1 && parts.iter().skip(1).all(|p| p.len() == 3) {
            num.replace('.', "")
        } else {
            num.clone()
        }
    } else {
        num.clone()
    };
    let value: f64 = normalized.parse().ok()?;
    let rest: String = chars[idx..].iter().collect();
    let token: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '.')
        .collect::<String>()
        .to_lowercase();
    let mult: f64 = if lower.contains("milyar")
        || lower.contains("billion")
        || token == "mr"
        || token == "bn"
    {
        1e9
    } else if lower.contains("milyon") || lower.contains("million") || token == "mn" || token == "m"
    {
        1e6
    } else if token == "bin" || token == "k" || token == "b" || lower.contains("thousand") {
        1e3
    } else {
        1.0
    };
    let val = (value * mult).round();
    if val.is_finite() && val >= 0.0 {
        Some(val as u64)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// yt-dlp
// ---------------------------------------------------------------------------

/// Sistemdeki yt-dlp sürümü (yoksa `None`).
pub fn yt_dlp_version() -> Option<String> {
    let out = Command::new("yt-dlp").arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

fn yt_dlp_bin() -> &'static str {
    "yt-dlp"
}

// ---------------------------------------------------------------------------
// Transkript
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Segment {
    pub start_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Transcript {
    #[allow(dead_code)]
    pub video_id: String,
    /// "tr", "en" gibi dil kodu.
    #[allow(dead_code)]
    pub lang: String,
    /// "Türkçe", "İngilizce" gibi okunur ad.
    pub lang_label: String,
    /// Otomatik oluşturulmuş altyazı mı?
    pub auto: bool,
    pub segments: Vec<Segment>,
}

impl Transcript {
    /// Metni yaklaşık `max_chars` karakterlik paragraflara böler.
    /// Dönüş: (başlangıç ms, metin) listesi.
    pub fn blocks(&self, max_chars: usize) -> Vec<(u64, String)> {
        let mut out: Vec<(u64, String)> = Vec::new();
        let mut cur = String::new();
        let mut cur_start = 0u64;
        let mut last_end = 0u64;
        let flush = |out: &mut Vec<(u64, String)>, cur: &mut String, start: u64| {
            let t = cur.split_whitespace().collect::<Vec<_>>().join(" ");
            if !t.is_empty() {
                out.push((start, t));
            }
            cur.clear();
        };
        for seg in &self.segments {
            let txt = seg.text.trim();
            if txt.is_empty() {
                continue;
            }
            let too_long = cur.chars().count() + txt.chars().count() > max_chars && !cur.is_empty();
            let big_gap = !cur.is_empty() && seg.start_ms > last_end + 2600;
            if too_long || big_gap {
                flush(&mut out, &mut cur, cur_start);
            }
            if cur.is_empty() {
                cur_start = seg.start_ms;
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(txt);
            last_end = seg.start_ms + 1800;
        }
        flush(&mut out, &mut cur, cur_start);
        out
    }

    /// Düz metin (arama/önizleme için).
    pub fn plain_text(&self) -> String {
        self.segments
            .iter()
            .map(|s| s.text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Clone, Debug)]
struct SubCandidate {
    code: String,
    lang: String,
    label: String,
    auto: bool,
}

#[derive(Default)]
struct SubCatalog {
    manual: Vec<(String, String)>,
    auto_orig: Vec<(String, String)>,
}

fn tr_lang_name(code: &str) -> &'static str {
    let base = code
        .trim_end_matches("-orig")
        .split('-')
        .next()
        .unwrap_or("")
        .to_lowercase();
    match base.as_str() {
        "tr" => i18n::tr("Türkçe"),
        "en" => i18n::tr("İngilizce"),
        "de" => i18n::tr("Almanca"),
        "fr" => i18n::tr("Fransızca"),
        "es" => i18n::tr("İspanyolca"),
        "it" => i18n::tr("İtalyanca"),
        "pt" => i18n::tr("Portekizce"),
        "ru" => i18n::tr("Rusça"),
        "ar" => i18n::tr("Arapça"),
        "ja" => i18n::tr("Japonca"),
        "ko" => i18n::tr("Korece"),
        "zh" => i18n::tr("Çince"),
        "nl" => i18n::tr("Felemenkçe"),
        "pl" => i18n::tr("Lehçe"),
        "uk" => i18n::tr("Ukraynaca"),
        "fa" => i18n::tr("Farsça"),
        _ => "",
    }
}

/// `yt-dlp --list-subs` çıktısını ayrıştırır: elle eklenmiş altyazılar ve
/// otomatik altyazının özgün dili (ör. `en-orig`).
fn parse_sub_listing(text: &str) -> SubCatalog {
    let mut cat = SubCatalog::default();
    #[derive(PartialEq)]
    enum Sec {
        None,
        Manual,
        Auto,
    }
    let mut sec = Sec::None;
    for line in text.lines() {
        let l = line.trim_end();
        if l.starts_with("[info]") {
            let low = l.to_lowercase();
            if low.contains("available subtitles") {
                sec = Sec::Manual;
            } else if low.contains("available automatic captions") {
                sec = Sec::Auto;
            } else {
                sec = Sec::None;
            }
            continue;
        }
        if l.starts_with("Language") || l.trim().is_empty() || l.starts_with('[') {
            continue;
        }
        // Dil kodu satırın başında (sütun 0'da) yer alır.
        if l.starts_with(char::is_whitespace) {
            continue;
        }
        let mut parts = l.splitn(2, char::is_whitespace);
        let code = parts.next().unwrap_or("").trim().to_string();
        if code.is_empty() {
            continue;
        }
        let rest = parts.next().unwrap_or("").trim();
        // İsim ile format listesini ayır: formatlar "vtt, srt" gibi virgüllü
        // listedir; isim kısmını kabaca alalım.
        let name = rest.split(" vtt").next().unwrap_or(rest).trim().to_string();
        match sec {
            Sec::Manual => {
                if !code.ends_with("-orig") {
                    cat.manual.push((code, name));
                }
            }
            Sec::Auto => {
                if name.to_lowercase().contains("original")
                    || code.ends_with("-orig") && name.to_lowercase().contains("original")
                {
                    cat.auto_orig.push((code, name));
                }
            }
            Sec::None => {}
        }
    }
    cat
}

fn run_list_subs(video_id: &str) -> Result<String, String> {
    let output = Command::new(yt_dlp_bin())
        .args([
            "--list-subs",
            "--extractor-args",
            "youtube:player_client=android_vr",
            "--no-warnings",
            "--no-color",
            "--skip-download",
            "--playlist-items",
            "1",
            &format!("https://www.youtube.com/watch?v={video_id}"),
        ])
        .output()
        .map_err(|e| tf!("yt-dlp çalıştırılamadı: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if stdout.trim().is_empty() && !output.status.success() {
        let msg = stderr.lines().last().unwrap_or(i18n::tr("bilinmeyen hata"));
        return Err(tf!("Altyazı listesi alınamadı: {}", msg));
    }
    Ok(stdout)
}

fn ordered_candidates(cat: &SubCatalog, pref: TranscriptPref) -> Vec<SubCandidate> {
    let mut cands: Vec<SubCandidate> = Vec::new();
    for (code, name) in &cat.manual {
        let base = code.split('-').next().unwrap_or(code).to_lowercase();
        let tr = tr_lang_name(code);
        cands.push(SubCandidate {
            code: code.clone(),
            lang: base,
            label: if tr.is_empty() {
                name.clone()
            } else {
                tr.to_string()
            },
            auto: false,
        });
    }
    for (code, name) in &cat.auto_orig {
        let base = code
            .trim_end_matches("-orig")
            .split('-')
            .next()
            .unwrap_or("")
            .to_lowercase();
        let tr = tr_lang_name(code);
        cands.push(SubCandidate {
            code: code.clone(),
            lang: base,
            label: if tr.is_empty() {
                name.clone()
            } else {
                tr.to_string()
            },
            auto: true,
        });
    }
    let score = |c: &SubCandidate| -> i32 {
        let lang_rank = match pref {
            TranscriptPref::English => match c.lang.as_str() {
                "en" => 0,
                "tr" => 10,
                _ => 20,
            },
            TranscriptPref::Auto | TranscriptPref::Turkish => match c.lang.as_str() {
                "tr" => 0,
                "en" => 10,
                _ => 20,
            },
        };
        lang_rank * 2 + if c.auto { 1 } else { 0 }
    };
    cands.sort_by_key(|c| score(c));
    cands
}

fn run_ytdlp_subs(video_id: &str, code: &str, dir: &Path) -> Result<PathBuf, String> {
    let template = format!("{}/%(id)s.%(ext)s", dir.display());
    let url = format!("https://www.youtube.com/watch?v={video_id}");
    let out = Command::new(yt_dlp_bin())
        .args([
            "--skip-download",
            "--write-subs",
            "--write-auto-subs",
            "--sub-langs",
            code,
            "--sub-format",
            "json3/vtt",
            "--extractor-args",
            "youtube:player_client=android_vr",
            "--no-playlist",
            "--no-progress",
            "--no-warnings",
            "-o",
            &template,
            &url,
        ])
        .output()
        .map_err(|e| tf!("yt-dlp çalıştırılamadı: {}", e))?;

    // Başarısız olsa bile dosya yazılmış olabilir; dizini kontrol et.
    let mut best: Option<PathBuf> = None;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with(video_id) {
                let is_json = name.ends_with(".json3");
                if best
                    .as_ref()
                    .map(|b| b.to_string_lossy().ends_with(".json3"))
                    .unwrap_or(false)
                    && !is_json
                {
                    continue;
                }
                if is_json || best.is_none() {
                    best = Some(p);
                }
            }
        }
    }
    if let Some(p) = best
        && p.metadata().map(|m| m.len() > 0).unwrap_or(false)
    {
        return Ok(p);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let msg = stderr
        .lines()
        .rev()
        .find(|l| l.contains("ERROR") || !l.trim().is_empty())
        .unwrap_or(i18n::tr("bilinmeyen hata"));
    Err(tf!("Altyazı indirilemedi: {}", msg.trim()))
}

/// Bir videonun transkriptini getirir (önce `--list-subs` ile özgün altyazı
/// dilleri belirlenir, tercih sırasına göre uygun olan indirilir).
pub fn fetch_transcript(
    video_id: &str,
    pref: TranscriptPref,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Transcript, String> {
    if yt_dlp_version().is_none() {
        return Err(i18n::tr(
            "Transkript için `yt-dlp` kurulu olmalı (örn. `sudo pacman -S yt-dlp`).",
        )
        .into());
    }
    progress(i18n::tr("Altyazı dilleri kontrol ediliyor…"));
    let listing = run_list_subs(video_id)?;
    let cat = parse_sub_listing(&listing);
    let candidates = ordered_candidates(&cat, pref);
    if candidates.is_empty() {
        return Err(i18n::tr(
            "Bu videoda altyazı bulunamadı (ne elle eklenmiş ne otomatik altyazı var).",
        )
        .into());
    }

    let tmp = std::env::temp_dir().join(format!(
        "spark-sub-{}-{}",
        std::process::id(),
        date::unix_now()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| tf!("Geçici dizin oluşturulamadı: {}", e))?;

    let mut last_err = String::new();
    let mut result: Option<Transcript> = None;
    for cand in candidates.iter().take(4) {
        progress(&tf!("Altyazı indiriliyor: {}…", cand.label));
        for f in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
            let _ = std::fs::remove_file(f.path());
        }
        match run_ytdlp_subs(video_id, &cand.code, &tmp) {
            Ok(path) => {
                let raw = std::fs::read_to_string(&path).unwrap_or_default();
                let segments = if path.to_string_lossy().ends_with(".json3") {
                    parse_json3(&raw)
                } else {
                    parse_vtt(&raw)
                };
                if segments.is_empty() {
                    last_err = i18n::tr("Altyazı dosyası boş görünüyor.").to_string();
                    continue;
                }
                result = Some(Transcript {
                    video_id: video_id.to_string(),
                    lang: cand.lang.clone(),
                    lang_label: cand.label.clone(),
                    auto: cand.auto,
                    segments,
                });
                break;
            }
            Err(e) => {
                last_err = e;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    result.ok_or_else(|| {
        if last_err.is_empty() {
            i18n::tr("Transkript alınamadı.").to_string()
        } else {
            last_err
        }
    })
}

fn parse_json3(raw: &str) -> Vec<Segment> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut segs: Vec<Segment> = Vec::new();
    let Some(events) = v.get("events").and_then(Value::as_array) else {
        return segs;
    };
    for e in events {
        let start = e.get("tStartMs").and_then(Value::as_u64).unwrap_or(0);
        let mut text = String::new();
        if let Some(parts) = e.get("segs").and_then(Value::as_array) {
            for s in parts {
                if let Some(t) = s.get("utf8").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
        }
        let text = text
            .replace(['\n', '\r'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            continue;
        }
        if let Some(last) = segs.last_mut()
            && last.text == text
        {
            continue;
        }
        segs.push(Segment {
            start_ms: start,
            text,
        });
    }
    segs
}

fn parse_vtt(raw: &str) -> Vec<Segment> {
    let mut segs: Vec<Segment> = Vec::new();
    let mut cur_ms: Option<u64> = None;
    let mut cur_text = String::new();
    let flush = |segs: &mut Vec<Segment>, ms: Option<u64>, txt: &mut String| {
        let t = txt.split_whitespace().collect::<Vec<_>>().join(" ");
        txt.clear();
        if let Some(ms) = ms {
            let t = strip_vtt_tags(&t);
            if !t.is_empty() && segs.last().map(|s: &Segment| s.text != t).unwrap_or(true) {
                segs.push(Segment {
                    start_ms: ms,
                    text: t,
                });
            }
        }
    };
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() {
            flush(&mut segs, cur_ms, &mut cur_text);
            cur_ms = None;
            continue;
        }
        if l.starts_with("WEBVTT")
            || l.starts_with("Kind:")
            || l.starts_with("Language:")
            || l.starts_with("NOTE")
        {
            continue;
        }
        if l.contains("-->") {
            flush(&mut segs, cur_ms, &mut cur_text);
            cur_ms = l.split_whitespace().next().and_then(parse_vtt_time);
            continue;
        }
        if cur_ms.is_some() {
            if !cur_text.is_empty() {
                cur_text.push(' ');
            }
            cur_text.push_str(l);
        }
    }
    flush(&mut segs, cur_ms, &mut cur_text);
    segs
}

fn parse_vtt_time(t: &str) -> Option<u64> {
    let parts: Vec<&str> = t.split(':').collect();
    let (h, m, s) = match parts.len() {
        3 => (
            parts[0].parse::<u64>().ok()?,
            parts[1].parse::<u64>().ok()?,
            parts[2].replace(',', ".").parse::<f64>().ok()?,
        ),
        2 => (
            0,
            parts[0].parse::<u64>().ok()?,
            parts[1].replace(',', ".").parse::<f64>().ok()?,
        ),
        _ => return None,
    };
    Some(((h * 3600 + m * 60) as f64 * 1000.0 + s * 1000.0).round() as u64)
}

fn strip_vtt_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Video indirme
// ---------------------------------------------------------------------------

/// Videoyu `yt-dlp` ile `dir` dizinine indirir (en fazla 1080p/720p MP4).
/// İlerleme yüzdesi `progress` ile bildirilir; indirilen dosyanın yolu döner.
pub fn download_video(
    video_id: &str,
    dir: &Path,
    quality: crate::settings::DownloadQuality,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<PathBuf, String> {
    if yt_dlp_version().is_none() {
        return Err(i18n::tr(
            "Video indirmek için `yt-dlp` kurulu olmalı (örn. `sudo pacman -S yt-dlp`).",
        )
        .into());
    }
    std::fs::create_dir_all(dir).map_err(|e| tf!("Video dizini oluşturulamadı: {}", e))?;
    let template = format!("{}/%(title).90s [%(id)s].%(ext)s", dir.display());
    let url = format!("https://www.youtube.com/watch?v={video_id}");
    progress(i18n::tr("Video indiriliyor…"));
    let mut child = Command::new(yt_dlp_bin())
        .args([
            "--newline",
            "--no-playlist",
            "--no-color",
            "--no-warnings",
            "--merge-output-format",
            "mp4",
            "-f",
            quality.format_arg(),
            "-o",
            &template,
            &url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| tf!("yt-dlp çalıştırılamadı: {}", e))?;

    let mut last_lines: Vec<String> = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            last_lines.push(line.clone());
            if last_lines.len() > 40 {
                last_lines.remove(0);
            }
            if let Some(pct) = parse_percent(&line) {
                progress(&tf!("Video indiriliyor… %{}", format!("{:.0}", pct)));
            } else if line.contains("[Merger]") || line.contains("[VideoRemuxer]") {
                progress(i18n::tr("Video birleştiriliyor…"));
            } else if line.contains("[ExtractAudio]") {
                progress(i18n::tr("Ses işleniyor…"));
            }
        }
    }
    let status = child.wait().map_err(|e| tf!("yt-dlp beklenemedi: {}", e))?;
    if !status.success() {
        let err = last_lines
            .iter()
            .rev()
            .find(|l| l.contains("ERROR"))
            .cloned()
            .unwrap_or_else(|| i18n::tr("bilinmeyen hata").to_string());
        return Err(tf!("Video indirilemedi: {}", err));
    }
    // İndirilen dosyayı bul: adında [video_id] geçen en güncel dosya.
    let mut found: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.contains(&format!("[{video_id}]")) {
                let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
                if ext == "part" || ext == "ytdl" {
                    continue;
                }
                let mt = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                if found.as_ref().map(|(t, _)| mt > *t).unwrap_or(true) {
                    found = Some((mt, p));
                }
            }
        }
    }
    found
        .map(|(_, p)| p)
        .ok_or_else(|| i18n::tr("İndirme tamamlandı ancak dosya bulunamadı.").to_string())
}

fn parse_percent(line: &str) -> Option<f32> {
    if !line.contains("[download]") {
        return None;
    }
    let i = line.find('%')?;
    let prefix = &line[..i];
    let num_start = prefix
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == ' '))
        .map(|x| x + 1)
        .unwrap_or(0);
    prefix[num_start..].trim().parse::<f32>().ok()
}

// ---------------------------------------------------------------------------
// Video meta verisi (kısayol / CLI için)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct VideoMeta {
    pub id: String,
    pub title: String,
    pub channel_title: String,
    pub channel_id: String,
    pub published: Option<i64>,
    pub duration_secs: u32,
    pub views: Option<u64>,
}

/// Bir video bağlantısından (veya kimliğinden) başlık, kanal ve tarih bilgisini
/// `yt-dlp --print` ile alır (yalnızca komut satırı yardımcıları için).
pub fn fetch_video_meta(id_or_url: &str) -> Result<VideoMeta, String> {
    if yt_dlp_version().is_none() {
        return Err(i18n::tr("Bu işlem için `yt-dlp` gerekli.").into());
    }
    let url = if id_or_url.contains("://") {
        id_or_url.to_string()
    } else {
        format!("https://www.youtube.com/watch?v={id_or_url}")
    };
    let out = Command::new(yt_dlp_bin())
        .args([
            "--skip-download",
            "--no-warnings",
            "--no-playlist",
            "--print",
            "%(id)s\t%(title)s\t%(channel)s\t%(channel_id)s\t%(upload_date)s\t%(duration)s\t%(view_count)s",
            &url,
        ])
        .output()
        .map_err(|e| tf!("yt-dlp çalıştırılamadı: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(i18n::tr("bilinmeyen hata"));
        return Err(tf!("Video bilgisi alınamadı: {}", msg));
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    let cols: Vec<&str> = line.split('\t').collect();
    let get = |i: usize| {
        cols.get(i)
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    let upload = get(4);
    let published = if upload.len() == 8 && upload.chars().all(|c| c.is_ascii_digit()) {
        date::parse_iso(&format!(
            "{}-{}-{}",
            &upload[0..4],
            &upload[4..6],
            &upload[6..8]
        ))
    } else {
        None
    };
    Ok(VideoMeta {
        id: get(0),
        title: get(1),
        channel_title: get(2),
        channel_id: get(3),
        published,
        duration_secs: get(5).parse().unwrap_or(0),
        views: get(6).parse().ok(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_parsing() {
        assert_eq!(parse_views("10 Mn görüntüleme"), Some(10_000_000));
        assert_eq!(parse_views("1,2 B görüntüleme"), Some(1_200));
        assert_eq!(parse_views("543 B izlenme"), Some(543_000));
        assert_eq!(parse_views("2,1 Mn"), Some(2_100_000));
        assert_eq!(parse_views(""), None);
    }

    #[test]
    fn sub_listing() {
        let sample = "\
[info] Available automatic captions for ABC:
Language   Name                               Formats
en-en      English from English               vtt, json3
en-orig    English (Original)                 vtt, json3
en         English                            vtt, json3
tr         Turkish                            vtt, json3
[info] Available subtitles for ABC:
Language Name    Formats
de       German  vtt, json3
";
        let cat = parse_sub_listing(sample);
        assert_eq!(cat.manual.len(), 1);
        assert_eq!(cat.manual[0].0, "de");
        assert_eq!(cat.auto_orig.len(), 1);
        assert_eq!(cat.auto_orig[0].0, "en-orig");
        let cands = ordered_candidates(&cat, TranscriptPref::Turkish);
        assert_eq!(cands[0].code, "en-orig");
        assert_eq!(cands[1].code, "de");
    }

    #[test]
    fn json3_parsing() {
        let raw = r#"{"events":[{"tStartMs":0,"segs":[{"utf8":"Merhaba "},{"utf8":"dünya"}]},{"tStartMs":1500,"segs":[{"utf8":"İkinci satır"}]},{}]}"#;
        let segs = parse_json3(raw);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].text, "Merhaba dünya");
        assert_eq!(segs[1].start_ms, 1500);
    }

    #[test]
    fn vtt_parsing_and_timing() {
        assert_eq!(parse_vtt_time("00:00:01.500"), Some(1500));
        assert_eq!(parse_vtt_time("00:01.50"), Some(1500));
        assert_eq!(parse_vtt_time("1:02:03.5"), Some(3_723_500));
        assert_eq!(parse_vtt_time("bozuk"), None);
        assert_eq!(
            strip_vtt_tags("<c>Merhaba</c> <00:00:01.000>dünya"),
            "Merhaba dünya"
        );
        let raw = "\
WEBVTT
Kind: captions
Language: tr

00:00:00.000 --> 00:00:01.500 align:start position:0%
Merhaba <c>dünya</c>

00:00:01.500 --> 00:00:03.000
İkinci satır

00:00:03.000 --> 00:00:04.000
İkinci satır
";
        let segs = parse_vtt(raw);
        assert_eq!(segs.len(), 2, "ardışık yinelenen satırlar tekilleşmeli");
        assert_eq!(segs[0].start_ms, 0);
        assert_eq!(segs[0].text, "Merhaba dünya");
        assert_eq!(segs[1].start_ms, 1500);
        assert_eq!(segs[1].text, "İkinci satır");
    }

    #[test]
    fn download_percent_parsing() {
        assert_eq!(
            parse_percent("[download]  42.5% of 10.00MiB at 1.00MiB/s"),
            Some(42.5)
        );
        assert_eq!(parse_percent("[download] 100% of 2.00MiB"), Some(100.0));
        assert_eq!(parse_percent("[download] Destination: video.mp4"), None);
        assert_eq!(parse_percent("ilerleme %50"), None);
    }
}
