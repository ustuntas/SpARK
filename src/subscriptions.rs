//! Üyelikler (abone olunan kanallar) — `~/.config/spark/subscriptions.json`.
//!
//! "Kolaj" sekmesi bu listedeki kanalların son 10 videosunu gösterir. Kayıtlar
//! ayar dosyasının yanında ayrı bir JSON dosyasında tutulur; kanal bilgisi
//! (kimlik, başlık, handle, avatar, abone/video metni, anahtar kelimeler)
//! olduğu gibi saklanır.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::date;
use crate::i18n;
use crate::settings;
use crate::text;
use crate::tf;
use crate::youtube::ChannelInfo;

/// Üye olunan tek bir kanal.
#[derive(Clone, Debug)]
pub struct Subscription {
    pub channel: ChannelInfo,
    pub added_at: i64,
}

/// Üyelik dosyasının yolu (`settings.json` ile aynı dizin).
pub fn config_path() -> PathBuf {
    settings::settings_path()
        .parent()
        .map(|p| p.join("subscriptions.json"))
        .unwrap_or_else(|| PathBuf::from("subscriptions.json"))
}

fn channel_to_json(ch: &ChannelInfo) -> Value {
    json!({
        "id": ch.id,
        "title": ch.title,
        "handle": ch.handle,
        "url": ch.url,
        "description": ch.description,
        "subs_text": ch.subs_text,
        "subs": ch.subs,
        "videos_text": ch.videos_text,
        "avatar_url": ch.avatar_url,
        "keywords": ch.keywords,
        "full_info": ch.full_info,
    })
}

fn channel_from_json(v: &Value) -> Option<ChannelInfo> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let id = s("id");
    let title = s("title");
    let handle = s("handle");
    if id.is_empty() && title.is_empty() && handle.is_empty() {
        return None;
    }
    let url = {
        let u = s("url");
        if !u.is_empty() {
            u
        } else if !id.is_empty() {
            format!("https://www.youtube.com/channel/{id}")
        } else if !handle.is_empty() {
            format!("https://www.youtube.com/{}", handle.trim_start_matches('/'))
        } else {
            String::new()
        }
    };
    let keywords = v
        .get("keywords")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    Some(ChannelInfo {
        id,
        title,
        handle,
        url,
        description: s("description"),
        subs_text: s("subs_text"),
        subs: v.get("subs").and_then(Value::as_u64),
        videos_text: s("videos_text"),
        avatar_url: s("avatar_url"),
        keywords,
        full_info: v.get("full_info").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Kanalların eşleştirilmesi için kararlı anahtar (kimlik → handle → başlık).
pub fn channel_key(ch: &ChannelInfo) -> String {
    let id = ch.id.trim();
    if !id.is_empty() {
        return format!("id:{}", id.to_lowercase());
    }
    let handle = ch
        .handle
        .trim()
        .trim_start_matches('/')
        .trim_start_matches('@');
    if !handle.is_empty() {
        return format!("h:{}", handle.to_lowercase());
    }
    format!("t:{}", ch.title.trim().to_lowercase())
}

/// İki kanal kaydının aynı kanalı gösterip göstermediği.
pub fn same_channel(a: &ChannelInfo, b: &ChannelInfo) -> bool {
    channel_key(a) == channel_key(b)
}

/// Kanal bu listede üye olarak kayıtlı mı?
pub fn contains(subs: &[Subscription], ch: &ChannelInfo) -> bool {
    subs.iter().any(|s| same_channel(&s.channel, ch))
}

/// Kanalı listeye ekler; zaten varsa `false` döner.
pub fn add(subs: &mut Vec<Subscription>, ch: &ChannelInfo) -> bool {
    if contains(subs, ch) {
        return false;
    }
    subs.push(Subscription {
        channel: ch.clone(),
        added_at: date::unix_now(),
    });
    true
}

/// Kanalı listeden çıkarır; kayıt bulunduysa `true` döner.
pub fn remove(subs: &mut Vec<Subscription>, ch: &ChannelInfo) -> bool {
    let before = subs.len();
    subs.retain(|s| !same_channel(&s.channel, ch));
    subs.len() != before
}

/// Kullanıcının yazdığı handle'ı "@handle" biçimine getirir. Tam bağlantı
/// verilmişse içindeki `@…` parçası alınır (örn. `youtube.com/@TEDEd` → `@TEDEd`).
fn normalize_handle(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some(i) = t.find('@') {
        return t[i..]
            .chars()
            .take_while(|c| !matches!(c, '/' | '?' | '#' | ' ' | '\t'))
            .collect();
    }
    let h = t.trim_start_matches('/').trim_start_matches('@').trim();
    if h.is_empty() {
        String::new()
    } else {
        format!("@{h}")
    }
}

/// Üyelik kaydının görünen adını ve/veya handle'ını günceller; güncellenen
/// kanalın başlığını döner. Kayıt bulunamazsa ya da iki alan da boşsa hata döner.
pub fn update(
    subs: &mut [Subscription],
    key: &str,
    title: &str,
    handle: &str,
) -> Result<String, String> {
    let title = title.trim();
    let handle = normalize_handle(handle);
    if title.is_empty() && handle.is_empty() {
        return Err(i18n::tr("Kanal adı veya @handle boş olamaz").into());
    }
    let Some(s) = subs.iter_mut().find(|s| channel_key(&s.channel) == key) else {
        return Err(i18n::tr("Üyelik bulunamadı").into());
    };
    if !title.is_empty() {
        s.channel.title = title.to_string();
    }
    if !handle.is_empty() {
        s.channel.handle = handle;
        if s.channel.url.is_empty() {
            s.channel.url = format!("https://www.youtube.com/{}", s.channel.handle);
        }
    }
    Ok(s.channel.title.clone())
}

/// Kayıt arama sorgusuyla eşleşiyor mu? Başlık ve handle içinde her yerde;
/// anahtar kelimeler ve açıklamada ise yalnızca kelime başından arar
/// ("ted" → "united" / "created" eşleşmez). Türkçe karakter ve büyük/küçük
/// harf duyarsızdır; boş sorgu her kaydı eşleştirir.
pub fn matches(s: &Subscription, query: &str) -> bool {
    let q = text::fold_tr(query.trim());
    if q.is_empty() {
        return true;
    }
    let ch = &s.channel;
    let head = text::fold_tr(&format!("{} {}", ch.title, ch.handle));
    if head.contains(&q) {
        return true;
    }
    let mut extra = ch.keywords.join(" ");
    extra.push(' ');
    extra.push_str(&ch.description);
    let folded = text::fold_tr(&extra);
    if q.contains(' ') && folded.contains(&q) {
        return true;
    }
    folded
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(&q))
}

/// Sorguya uyan kayıtları özgün sırayla döner.
pub fn filter<'a>(subs: &'a [Subscription], query: &str) -> Vec<&'a Subscription> {
    subs.iter().filter(|s| matches(s, query)).collect()
}

/// Diskten üyelikleri okur. Dosya yoksa ya da bozuksa boş liste döner.
pub fn load() -> Vec<Subscription> {
    let Ok(text) = std::fs::read_to_string(config_path()) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(arr) = v.get("channels").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<Subscription> = Vec::new();
    for item in arr {
        // İki biçim desteklenir: düz kayıt ya da {"channel": {...}, "added_at": ...}.
        let (ch_val, added_val) = match item.get("channel") {
            Some(inner) => (inner, item.get("added_at")),
            None => (item, item.get("added_at")),
        };
        let Some(ch) = channel_from_json(ch_val) else {
            continue;
        };
        if out.iter().any(|s| same_channel(&s.channel, &ch)) {
            continue;
        }
        out.push(Subscription {
            channel: ch,
            added_at: added_val.and_then(Value::as_i64).unwrap_or(0),
        });
    }
    out
}

/// Üyelikleri diske yazar.
pub fn save(subs: &[Subscription]) -> Result<(), String> {
    let path = config_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| tf!("Üyelik dizini oluşturulamadı: {}", e))?;
    }
    let channels: Vec<Value> = subs
        .iter()
        .map(|s| {
            let mut v = channel_to_json(&s.channel);
            if let Some(obj) = v.as_object_mut() {
                obj.insert("added_at".to_string(), json!(s.added_at));
            }
            v
        })
        .collect();
    let body = json!({ "version": 1, "channels": channels });
    let text = serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| tf!("Üyelikler kaydedilemedi: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chan(id: &str, title: &str, handle: &str) -> ChannelInfo {
        ChannelInfo {
            id: id.to_string(),
            title: title.to_string(),
            handle: handle.to_string(),
            url: format!("https://www.youtube.com/channel/{id}"),
            description: "açıklama".to_string(),
            subs_text: "1 Mn abone".to_string(),
            subs: Some(1_000_000),
            videos_text: "100 video".to_string(),
            avatar_url: "https://example.invalid/a.jpg".to_string(),
            keywords: vec!["bilim".to_string(), "fizik".to_string()],
            full_info: true,
        }
    }

    #[test]
    fn add_remove_contains() {
        let mut subs = Vec::new();
        let a = chan("UC1", "Veritasium", "@veritasium");
        let b = chan("UC2", "AI Stack", "@AIStackEngineer");
        assert!(add(&mut subs, &a));
        assert!(!add(&mut subs, &a));
        // Aynı kanal farklı alanlarla (yalnız kimlik aynı) tekrar eklenmez.
        let a2 = chan("UC1", "Başka Başlık", "@baska");
        assert!(!add(&mut subs, &a2));
        assert!(contains(&subs, &a));
        assert!(add(&mut subs, &b));
        assert_eq!(subs.len(), 2);
        assert!(remove(&mut subs, &a));
        assert!(!remove(&mut subs, &a));
        assert_eq!(subs.len(), 1);
    }

    #[test]
    fn json_roundtrip() {
        let a = chan("UC1", "Veritasium", "@veritasium");
        let v = channel_to_json(&a);
        let back = channel_from_json(&v).expect("kanal");
        assert!(same_channel(&a, &back));
        assert_eq!(back.title, a.title);
        assert_eq!(back.handle, a.handle);
        assert_eq!(back.subs, a.subs);
        assert_eq!(back.keywords, a.keywords);
        assert_eq!(back.avatar_url, a.avatar_url);
        // Eksik alanlar / bozuk kayıtlar.
        assert!(channel_from_json(&json!({"foo": "bar"})).is_none());
    }

    #[test]
    fn keys_fall_back_to_handle_and_title() {
        let mut h = chan("", "Adsız", "@Kanal_Adi");
        h.id = String::new();
        assert_eq!(channel_key(&h), "h:kanal_adi");
        let mut t = chan("", "Adsız Kanal", "");
        t.id = String::new();
        t.handle = String::new();
        assert_eq!(channel_key(&t), "t:adsız kanal");
    }

    #[test]
    fn handle_normalization() {
        assert_eq!(normalize_handle("  @TEDEd "), "@TEDEd");
        assert_eq!(normalize_handle("TEDEd"), "@TEDEd");
        assert_eq!(normalize_handle("/@TEDEd/featured"), "@TEDEd");
        assert_eq!(
            normalize_handle("https://www.youtube.com/@TEDEd?si=abc"),
            "@TEDEd"
        );
        assert_eq!(normalize_handle("   "), "");
    }

    #[test]
    fn search_matches_title_handle_description_and_keywords() {
        let mut subs = Vec::new();
        let a = chan("UC1", "Veritasium", "@veritasium");
        let mut b = chan("UC2", "Eğitim Atölyesi", "@EgitimAtolye");
        b.description = "Fizik ve matematik deneyleri".to_string();
        b.keywords = vec!["fen".to_string(), "deney".to_string()];
        add(&mut subs, &a);
        add(&mut subs, &b);
        // Boş ya da yalnız boşluk sorgusu tüm kayıtları döner.
        assert_eq!(filter(&subs, "").len(), 2);
        assert_eq!(filter(&subs, "   ").len(), 2);
        // Başlıkta Türkçe karakter ve büyük/küçük harf duyarsız arama.
        assert_eq!(filter(&subs, "egitim").len(), 1);
        assert_eq!(filter(&subs, "EĞİTİM").len(), 1);
        assert_eq!(filter(&subs, "atolye").len(), 1);
        // Handle, açıklama ve anahtar kelimelerde arama.
        assert_eq!(filter(&subs, "@veritasium").len(), 1);
        assert_eq!(filter(&subs, "matematik").len(), 1);
        assert_eq!(filter(&subs, "DENEY").len(), 1);
        assert_eq!(filter(&subs, "fen").len(), 1);
        assert_eq!(filter(&subs, "bilim").len(), 1);
        assert!(filter(&subs, "uzay").is_empty());
        // Açıklama ve anahtar kelimelerde yalnızca kelime başından eşleşir:
        // "ted" → "created" / "united" değil.
        let mut c = chan("UC3", "Omega", "@omega");
        c.description = "Created by a team".to_string();
        c.keywords = vec!["space".to_string(), "united states".to_string()];
        add(&mut subs, &c);
        assert!(filter(&subs, "ted").is_empty());
        assert_eq!(filter(&subs, "created").len(), 1);
        assert_eq!(filter(&subs, "team").len(), 1);
        // Çok kelimeli sorgular anahtar kelime/açıklamada bütün olarak aranır.
        assert_eq!(filter(&subs, "united states").len(), 1);
        assert_eq!(filter(&subs, "states").len(), 1);
    }

    #[test]
    fn update_changes_title_and_handle() {
        let mut subs = Vec::new();
        let a = chan("UC1", "Eski Ad", "@eski");
        add(&mut subs, &a);
        let key = channel_key(&a);
        let name = update(&mut subs, &key, "  Yeni Ad  ", "yeni").expect("güncellenmeli");
        assert_eq!(name, "Yeni Ad");
        assert_eq!(subs[0].channel.title, "Yeni Ad");
        assert_eq!(subs[0].channel.handle, "@yeni");
        // Yalnız handle güncellemesi başlığı korur.
        let name = update(&mut subs, &key, "   ", "@ikinci").expect("güncellenmeli");
        assert_eq!(name, "Yeni Ad");
        assert_eq!(subs[0].channel.handle, "@ikinci");
        // İki alan da boşsa hata.
        assert!(update(&mut subs, &key, "  ", "  ").is_err());
        // Bilinmeyen kayıt.
        assert!(update(&mut subs, "id:yok", "Ad", "@handle").is_err());
    }
}
