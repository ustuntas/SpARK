//! Kütüphane: transkript Markdown dosyaları, indirilen videolar ve kanal
//! başına `kitaplik.json` dizinleri.
//!
//! Dizin yapısı:
//! ```text
//! <ana_dizin>/
//!   <Kanal Adı>/
//!     kitaplik.json            kanal + video dizini (JSON)
//!     transkriptler/
//!       2026-12-07_baslik_videoId.md
//!     videolar/
//!       Video Başlığı [videoId].mp4
//! ```

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::date;
use crate::i18n;
use crate::settings::Settings;
use crate::text;
use crate::tf;
use crate::videos::{Transcript, VideoItem};
use crate::youtube::ChannelInfo;

// ---------------------------------------------------------------------------
// Adlar ve yollar
// ---------------------------------------------------------------------------

/// Kanal adını dizin adı olarak güvenli hale getirir.
pub fn sanitize_dir_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut out = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    // Baştaki/sondaki nokta ve boşlukları kırp.
    out = out
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();
    if out.chars().count() > 80 {
        out = out.chars().take(80).collect::<String>().trim().to_string();
    }
    if out.is_empty() {
        out = "kanal".to_string();
    }
    out
}

/// Başlığı dosya adı için sadeleştirir (Türkçe karakterler ASCII'ye katlanır).
pub fn slugify(title: &str) -> String {
    let folded = text::fold_tr(title);
    let mut out = String::new();
    let mut last_dash = true;
    for c in folded.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    let cut: String = out.chars().take(56).collect();
    let cut = cut.trim_end_matches('-').to_string();
    if cut.is_empty() {
        "video".to_string()
    } else {
        cut
    }
}

pub fn channel_dir(root: &Path, channel_title: &str) -> PathBuf {
    root.join(sanitize_dir_name(channel_title))
}

pub fn transcripts_dir(root: &Path, channel_title: &str) -> PathBuf {
    channel_dir(root, channel_title).join("transkriptler")
}

pub fn videos_dir(root: &Path, channel_title: &str) -> PathBuf {
    channel_dir(root, channel_title).join("videolar")
}

pub fn index_path(root: &Path, channel_title: &str) -> PathBuf {
    channel_dir(root, channel_title).join("kitaplik.json")
}

pub fn transcript_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

/// İnsan okunur yayın tarihi ("7 Ara 2026" ya da "≈ 22 Ara 2026 · 2 hafta önce").
pub fn published_label(v: &VideoItem) -> String {
    let rel = i18n::relative(&v.published_text);
    match (v.published, v.exact_date) {
        (Some(ts), true) => date::format_date_tr(ts),
        (Some(ts), false) => {
            if v.published_text.is_empty() {
                format!("≈ {}", date::format_date_tr(ts))
            } else {
                format!("≈ {} · {}", date::format_date_tr(ts), rel)
            }
        }
        (None, _) => rel,
    }
}

// ---------------------------------------------------------------------------
// Dizin (kitaplik.json)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct VideoRecord {
    pub id: String,
    pub title: String,
    pub published: Option<i64>,
    pub published_label: String,
    pub duration: String,
    pub views_text: String,
    pub views: Option<u64>,
    pub thumb_url: String,
    pub topics: Vec<String>,
    /// Kanal dizinine göre göreli yol, örn. `transkriptler/xxx.md`.
    pub transcript: Option<String>,
    /// Kanal dizinine göre göreli yol, örn. `videolar/x.mp4`.
    pub video: Option<String>,
    pub saved_at: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct ChannelIndex {
    pub channel_id: String,
    pub channel_title: String,
    pub channel_handle: String,
    pub channel_url: String,
    pub avatar_url: String,
    pub topics: Vec<String>,
    pub updated_at: i64,
    pub videos: Vec<VideoRecord>,
}

impl VideoRecord {
    fn from_video(v: &VideoItem, topics: &[String]) -> Self {
        Self {
            id: v.id.clone(),
            title: v.title.clone(),
            published: v.published,
            published_label: published_label(v),
            duration: v.duration.clone(),
            views_text: v.views_text.clone(),
            views: v.views,
            thumb_url: v.thumb_url.clone(),
            topics: topics.to_vec(),
            transcript: None,
            video: None,
            saved_at: None,
        }
    }
}

fn to_opt_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_u64().map(|x| x as i64))
}

fn to_opt_u64(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_i64().filter(|x| *x > 0).map(|x| x as u64))
}

impl ChannelIndex {
    fn from_json(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let strv = |key: &str| {
            obj.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let mut idx = ChannelIndex {
            channel_id: strv("channel_id"),
            channel_title: strv("channel_title"),
            channel_handle: strv("channel_handle"),
            channel_url: strv("channel_url"),
            avatar_url: strv("avatar_url"),
            topics: obj
                .get("topics")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            updated_at: obj.get("updated_at").and_then(to_opt_i64).unwrap_or(0),
            videos: Vec::new(),
        };
        if let Some(vids) = obj.get("videos").and_then(Value::as_array) {
            for v in vids {
                let g = |k: &str| v.get(k);
                idx.videos.push(VideoRecord {
                    id: g("id").and_then(Value::as_str).unwrap_or("").to_string(),
                    title: g("title").and_then(Value::as_str).unwrap_or("").to_string(),
                    published: g("published").and_then(to_opt_i64),
                    published_label: g("published_label")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    duration: g("duration")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    views_text: g("views_text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    views: g("views").and_then(to_opt_u64),
                    thumb_url: g("thumb_url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    topics: g("topics")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                    transcript: g("transcript").and_then(Value::as_str).map(String::from),
                    video: g("video").and_then(Value::as_str).map(String::from),
                    saved_at: g("saved_at").and_then(to_opt_i64),
                });
            }
        }
        Some(idx)
    }

    fn to_json(&self) -> Value {
        let videos: Vec<Value> = self
            .videos
            .iter()
            .map(|v| {
                json!({
                    "id": v.id,
                    "title": v.title,
                    "published": v.published,
                    "published_label": v.published_label,
                    "duration": v.duration,
                    "views_text": v.views_text,
                    "views": v.views,
                    "thumb_url": v.thumb_url,
                    "topics": v.topics,
                    "transcript": v.transcript,
                    "video": v.video,
                    "saved_at": v.saved_at,
                })
            })
            .collect();
        json!({
            "channel_id": self.channel_id,
            "channel_title": self.channel_title,
            "channel_handle": self.channel_handle,
            "channel_url": self.channel_url,
            "avatar_url": self.avatar_url,
            "topics": self.topics,
            "updated_at": self.updated_at,
            "videos": videos,
        })
    }
}

/// Kanal dizinini okur (yoksa `None`).
pub fn load_index(root: &Path, channel_title: &str) -> Option<ChannelIndex> {
    let path = index_path(root, channel_title);
    let text = std::fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    ChannelIndex::from_json(&v)
}

/// Kanal dizinini diske yazar.
pub fn save_index(root: &Path, idx: &ChannelIndex) -> Result<(), String> {
    let dir = channel_dir(root, &idx.channel_title);
    std::fs::create_dir_all(&dir).map_err(|e| tf!("Kanal dizini oluşturulamadı: {}", e))?;
    let path = dir.join("kitaplik.json");
    let text = serde_json::to_string_pretty(&idx.to_json()).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| tf!("Kitaplık dizini yazılamadı: {}", e))
}

fn merge_channel(idx: &mut ChannelIndex, channel: &ChannelInfo, topics: &[String]) {
    idx.channel_id = channel.id.clone();
    idx.channel_title = channel.title.clone();
    idx.channel_handle = channel.display_handle();
    idx.channel_url = channel.url.clone();
    idx.avatar_url = channel.avatar_url.clone();
    if !topics.is_empty() {
        idx.topics = topics.to_vec();
    } else if idx.topics.is_empty() && !channel.keywords.is_empty() {
        idx.topics = channel.keywords.iter().take(8).cloned().collect();
    }
    idx.updated_at = date::unix_now();
}

/// Kanalın taranan video listesini dizine işler (transkript/video kayıtları
/// korunarak). Böylece kütüphane araması taranmış videoları da kapsar.
pub fn upsert_channel_index(
    root: &Path,
    channel: &ChannelInfo,
    videos: &[VideoItem],
    topics: &[String],
) -> Result<(), String> {
    let mut idx = load_index(root, &channel.title).unwrap_or_default();
    merge_channel(&mut idx, channel, topics);
    for v in videos {
        if let Some(existing) = idx.videos.iter_mut().find(|r| r.id == v.id) {
            existing.title = v.title.clone();
            if v.published.is_some() {
                existing.published = v.published;
                existing.published_label = published_label(v);
            }
            if !v.duration.is_empty() {
                existing.duration = v.duration.clone();
            }
            if !v.views_text.is_empty() {
                existing.views_text = v.views_text.clone();
            }
            if v.views.is_some() {
                existing.views = v.views;
            }
            if !v.thumb_url.is_empty() {
                existing.thumb_url = v.thumb_url.clone();
            }
            if !topics.is_empty() {
                existing.topics = topics.to_vec();
            }
        } else {
            idx.videos.push(VideoRecord::from_video(v, topics));
        }
    }
    save_index(root, &idx)
}

/// Bir kanalın indeksindeki transkript kaydını günceller.
#[allow(dead_code)]
pub fn mark_transcript(
    root: &Path,
    channel_title: &str,
    video_id: &str,
    rel_path: &str,
) -> Result<(), String> {
    let mut idx = load_index(root, channel_title).unwrap_or_default();
    if idx.channel_title.is_empty() {
        idx.channel_title = channel_title.to_string();
    }
    let now = date::unix_now();
    if let Some(rec) = idx.videos.iter_mut().find(|r| r.id == video_id) {
        rec.transcript = Some(rel_path.to_string());
        rec.saved_at = Some(now);
    } else {
        idx.videos.push(VideoRecord {
            id: video_id.to_string(),
            title: String::new(),
            transcript: Some(rel_path.to_string()),
            saved_at: Some(now),
            ..Default::default()
        });
    }
    idx.updated_at = now;
    save_index(root, &idx)
}

/// Bir kanalın indeksindeki indirilen video kaydını günceller.
pub fn mark_video(
    root: &Path,
    channel_title: &str,
    video_id: &str,
    rel_path: &str,
) -> Result<(), String> {
    let mut idx = load_index(root, channel_title).unwrap_or_default();
    if idx.channel_title.is_empty() {
        idx.channel_title = channel_title.to_string();
    }
    let now = date::unix_now();
    if let Some(rec) = idx.videos.iter_mut().find(|r| r.id == video_id) {
        rec.video = Some(rel_path.to_string());
        rec.saved_at = Some(now);
    } else {
        idx.videos.push(VideoRecord {
            id: video_id.to_string(),
            title: String::new(),
            video: Some(rel_path.to_string()),
            saved_at: Some(now),
            ..Default::default()
        });
    }
    idx.updated_at = now;
    save_index(root, &idx)
}

// ---------------------------------------------------------------------------
// Transkript kaydetme
// ---------------------------------------------------------------------------

/// Transkripti Türkçe başlıklı bir Markdown dosyası olarak kaydeder ve
/// `kitaplik.json` dizinini günceller. Dosyanın tam yolunu döndürür.
pub fn save_transcript(
    channel: &ChannelInfo,
    video: &VideoItem,
    topics: &[String],
    transcript: &Transcript,
    settings: &Settings,
) -> Result<PathBuf, String> {
    let root = settings.root_path();
    let chan_title = if channel.title.trim().is_empty() {
        "Kanal".to_string()
    } else {
        channel.title.clone()
    };
    let dir = transcripts_dir(&root, &chan_title);
    std::fs::create_dir_all(&dir).map_err(|e| tf!("Transkript dizini oluşturulamadı: {}", e))?;

    let base_ts = video.published.unwrap_or_else(date::unix_now);
    let ymd = date::ymd_local(base_ts);
    let slug = slugify(&video.title);
    let filename = format!("{ymd}_{slug}_{}.md", video.id);
    let path = dir.join(&filename);

    let mut md = String::new();
    let title = if video.title.trim().is_empty() {
        &video.id
    } else {
        &video.title
    };
    md.push_str(&format!("# {title}\n\n"));

    md.push_str(&format!(
        "- **Kanal:** {} ({})\n",
        chan_title,
        if channel.handle.is_empty() {
            "—".to_string()
        } else {
            channel.display_handle()
        }
    ));
    let pub_label = published_label(video);
    if !pub_label.is_empty() {
        md.push_str(&format!("- **Yayın:** {pub_label}\n"));
    }
    if !video.duration.is_empty() {
        md.push_str(&format!("- **Süre:** {}\n", video.duration));
    }
    if !video.views_text.is_empty() {
        md.push_str(&format!("- **Görüntülenme:** {}\n", video.views_text));
    }
    md.push_str(&format!("- **Bağlantı:** {}\n", transcript_url(&video.id)));
    let tr_note = format!(
        "{} ({})",
        transcript.lang_label,
        if transcript.auto {
            "otomatik oluşturuldu"
        } else {
            "elle eklendi"
        }
    );
    md.push_str(&format!("- **Altyazı dili:** {tr_note}\n"));
    if !topics.is_empty() {
        md.push_str(&format!("- **Konular:** {}\n", topics.join(", ")));
    }
    md.push_str(&format!(
        "- **Kaydedilme:** {}\n",
        date::format_datetime_tr(date::unix_now())
    ));
    md.push_str("\n---\n\n");
    md.push_str("## Transkript\n\n");

    let blocks = transcript.blocks(420);
    for (start_ms, text) in &blocks {
        let stamp = if settings.timestamps {
            format!("**{}** — ", time_stamp(*start_ms / 1000))
        } else {
            String::new()
        };
        md.push_str(&format!("{stamp}{text}\n\n"));
    }
    if blocks.is_empty() {
        md.push_str(transcript.plain_text().as_str());
        md.push('\n');
    }

    std::fs::write(&path, md).map_err(|e| tf!("Transkript dosyası yazılamadı: {}", e))?;

    // Dizini güncelle (kanal bilgisi + video + transkript kaydı).
    let mut idx = load_index(&root, &chan_title).unwrap_or_default();
    merge_channel(&mut idx, channel, topics);
    let now = date::unix_now();
    if let Some(rec) = idx.videos.iter_mut().find(|r| r.id == video.id) {
        rec.transcript = Some(format!("transkriptler/{filename}"));
        rec.saved_at = Some(now);
    } else {
        let mut rec = VideoRecord::from_video(video, topics);
        rec.transcript = Some(format!("transkriptler/{filename}"));
        rec.saved_at = Some(now);
        idx.videos.push(rec);
    }
    save_index(&root, &idx)?;

    Ok(path)
}

/// Milisaniyeyi "mm:ss" ya da "h:mm:ss" biçimine çevirir.
pub fn time_stamp(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

// ---------------------------------------------------------------------------
// Kütüphane taraması
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct LibraryEntry {
    pub channel_title: String,
    pub channel_handle: String,
    #[allow(dead_code)]
    pub channel_url: String,
    pub avatar_url: String,
    pub channel_dir: PathBuf,
    pub video_id: String,
    pub title: String,
    pub published: Option<i64>,
    pub published_label: String,
    pub duration: String,
    pub views_text: String,
    pub topics: Vec<String>,
    pub transcript: Option<PathBuf>,
    pub video: Option<PathBuf>,
    pub saved_at: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct LibraryStats {
    pub channels: usize,
    pub transcripts: usize,
    pub videos: usize,
    pub bytes: u64,
}

/// Ana dizin altındaki tüm kanal klasörlerini tarar ve kayıtlı (transkripti
/// ya da videosu olan) girişleri döndürür; yayın tarihine göre yeniden eskiye
/// sıralıdır.
pub fn scan_library(root: &Path) -> Vec<LibraryEntry> {
    let mut entries: Vec<LibraryEntry> = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return entries;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let idx_file = dir.join("kitaplik.json");
        let Ok(text) = std::fs::read_to_string(&idx_file) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(idx) = ChannelIndex::from_json(&v) else {
            continue;
        };
        let chan_title = if idx.channel_title.is_empty() {
            dir.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Kanal")
                .to_string()
        } else {
            idx.channel_title.clone()
        };
        for rec in idx.videos {
            let tp = rec
                .transcript
                .as_ref()
                .map(|r| dir.join(r))
                .filter(|p| p.is_file());
            let vp = rec
                .video
                .as_ref()
                .map(|r| dir.join(r))
                .filter(|p| p.is_file());
            if tp.is_none() && vp.is_none() {
                continue;
            }
            entries.push(LibraryEntry {
                channel_title: chan_title.clone(),
                channel_handle: idx.channel_handle.clone(),
                channel_url: idx.channel_url.clone(),
                avatar_url: idx.avatar_url.clone(),
                channel_dir: dir.clone(),
                video_id: rec.id.clone(),
                title: rec.title.clone(),
                published: rec.published,
                published_label: rec.published_label.clone(),
                duration: rec.duration.clone(),
                views_text: rec.views_text.clone(),
                topics: if rec.topics.is_empty() {
                    idx.topics.clone()
                } else {
                    rec.topics.clone()
                },
                transcript: tp,
                video: vp,
                saved_at: rec.saved_at,
            });
        }
    }
    entries.sort_by(|a, b| {
        let pa = a.published.unwrap_or(i64::MIN);
        let pb = b.published.unwrap_or(i64::MIN);
        pb.cmp(&pa).then_with(|| b.saved_at.cmp(&a.saved_at))
    });
    entries
}

/// Kütüphane istatistikleri (klasör sayısı, transkript/video sayısı, boyut).
pub fn library_stats(root: &Path) -> LibraryStats {
    let entries = scan_library(root);
    let mut stats = LibraryStats::default();
    let mut channels: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for e in &entries {
        channels.insert(e.channel_dir.clone());
        if let Some(p) = &e.transcript {
            stats.transcripts += 1;
            stats.bytes += std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        }
        if let Some(p) = &e.video {
            stats.videos += 1;
            stats.bytes += std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        }
    }
    stats.channels = channels.len();
    stats
}

/// Transkript Markdown dosyasını okur.
pub fn read_transcript(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|e| tf!("Transkript dosyası okunamadı ({}): {}", path.display(), e))
}

/// Yolu sistemin dosya yöneticisinde açar (klasörü açar).
pub fn reveal_in_file_manager(path: &Path) {
    let target = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| path.to_path_buf())
    };
    let _ = std::process::Command::new("xdg-open")
        .arg(target)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Dosyayı varsayılan uygulamayla açar.
pub fn open_path(path: &Path) {
    let _ = std::process::Command::new("xdg-open")
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Boyutu okunur biçime çevirir ("12,4 MB").
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{:.1} {}", v, UNITS[i]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            sanitize_dir_name("Evrim Ağacı: Bilim/Deneme"),
            "Evrim Ağacı- Bilim-Deneme"
        );
        assert_eq!(
            slugify("Stealth is so much weirder than I thought..."),
            "stealth-is-so-much-weirder-than-i-thought"
        );
        assert_eq!(slugify("Türkçe Başlık: Şğüı"), "turkce-baslik-sgui");
        assert_eq!(slugify("!!!"), "video");
        // Uzun başlıklar 56 karakterlik güvenli sınıra kırpılır.
        let long = "a ".repeat(100);
        assert!(slugify(&long).chars().count() <= 56);
        assert!(sanitize_dir_name(&"x".repeat(200)).chars().count() <= 80);
        assert_eq!(sanitize_dir_name("   "), "kanal");
    }

    #[test]
    fn stamps_and_sizes() {
        assert_eq!(time_stamp(0), "00:00");
        assert_eq!(time_stamp(59), "00:59");
        assert_eq!(time_stamp(65), "01:05");
        assert_eq!(time_stamp(3600), "1:00:00");
        assert_eq!(time_stamp(3723), "1:02:03");
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1024), "1,0 KB");
        assert_eq!(human_bytes(1536), "1,5 KB");
        assert_eq!(human_bytes(5 * 1024 * 1024), "5,0 MB");
    }

    #[test]
    fn channel_paths() {
        let root = Path::new("/kütüphane");
        assert_eq!(
            channel_dir(root, "Evrim Ağacı"),
            Path::new("/kütüphane/Evrim Ağacı")
        );
        assert_eq!(
            transcripts_dir(root, "Evrim Ağacı"),
            Path::new("/kütüphane/Evrim Ağacı/transkriptler")
        );
        assert_eq!(
            videos_dir(root, "Evrim Ağacı"),
            Path::new("/kütüphane/Evrim Ağacı/videolar")
        );
        assert_eq!(
            index_path(root, "Evrim Ağacı"),
            Path::new("/kütüphane/Evrim Ağacı/kitaplik.json")
        );
        assert_eq!(
            transcript_url("abc123"),
            "https://www.youtube.com/watch?v=abc123"
        );
    }

    #[test]
    fn index_roundtrip() {
        let root = std::env::temp_dir().join(format!(
            "spark-test-index-{}-{}",
            std::process::id(),
            date::unix_now()
        ));
        let idx = ChannelIndex {
            channel_id: "UC1".into(),
            channel_title: "Test Kanalı".into(),
            channel_handle: "@test".into(),
            channel_url: "https://www.youtube.com/channel/UC1".into(),
            topics: vec!["bilim".into()],
            updated_at: 123,
            ..Default::default()
        };
        assert!(load_index(&root, "Test Kanalı").is_none());
        save_index(&root, &idx).expect("dizin yazılabilmeli");
        let got = load_index(&root, "Test Kanalı").expect("dizin geri okunmalı");
        assert_eq!(got.channel_id, "UC1");
        assert_eq!(got.channel_title, "Test Kanalı");
        assert_eq!(got.channel_handle, "@test");
        assert_eq!(got.channel_url, "https://www.youtube.com/channel/UC1");
        assert_eq!(got.topics, vec!["bilim"]);
        assert_eq!(got.updated_at, 123);
        let _ = std::fs::remove_dir_all(&root);
    }
}
