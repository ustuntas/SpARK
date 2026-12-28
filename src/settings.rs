//! Kalıcı uygulama ayarları (`~/.config/spark/settings.json`).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::i18n::{self, Lang};
use crate::tf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TranscriptPref {
    /// Türkçe varsa Türkçe, yoksa İngilizce, yoksa ilk bulunan altyazı.
    Auto,
    /// Türkçe altyazı; yoksa İngilizce.
    Turkish,
    /// İngilizce altyazı; yoksa Türkçe.
    English,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DownloadQuality {
    Q1080,
    Q720,
    Best,
}

impl DownloadQuality {
    pub fn label(self) -> &'static str {
        match self {
            DownloadQuality::Q1080 => "1080p",
            DownloadQuality::Q720 => "720p",
            DownloadQuality::Best => i18n::tr("En iyi"),
        }
    }
    pub fn format_arg(self) -> &'static str {
        match self {
            DownloadQuality::Q1080 => "bv*[height<=1080]+ba/b[height<=1080]/b",
            DownloadQuality::Q720 => "bv*[height<=720]+ba/b[height<=720]/b",
            DownloadQuality::Best => "bv*+ba/b",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Kütüphanenin (transkriptler, videolar, indeksler) tutulacağı ana dizin.
    pub root_dir: String,
    pub theme: ThemeMode,
    /// `theme::PALETTES` içindeki palet kimliği.
    pub palette: String,
    pub transcript_pref: TranscriptPref,
    /// Arayüz dili (Türkçe / İngilizce).
    pub lang: Lang,
    pub timestamps: bool,
    pub download_quality: DownloadQuality,
    /// "Dene:" çiplerinde önerilen hazır kanal/arama girdileri.
    pub samples: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            root_dir: default_root(),
            theme: ThemeMode::Dark,
            palette: "spark".to_string(),
            transcript_pref: TranscriptPref::Auto,
            lang: Lang::Tr,
            timestamps: true,
            download_quality: DownloadQuality::Q1080,
            samples: DEFAULT_SAMPLES.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// "Dene:" çipleri için varsayılan kanallar.
pub const DEFAULT_SAMPLES: [&str; 2] = ["@TED", "@TEDEd"];

/// "Dene:" çipleri için en fazla girdi sayısı.
pub const MAX_SAMPLES: usize = 6;

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn default_root() -> String {
    home_dir()
        .join("SpARK-Kütüphanesi")
        .to_string_lossy()
        .into_owned()
}

pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    base.join("spark").join("settings.json")
}

/// "~/" ile başlayan yolları ev dizinine açar.
pub fn expand_tilde(input: &str) -> String {
    let t = input.trim();
    if t == "~" {
        return home_dir().to_string_lossy().into_owned();
    }
    if let Some(rest) = t.strip_prefix("~/") {
        return home_dir().join(rest).to_string_lossy().into_owned();
    }
    t.to_string()
}

impl Settings {
    pub fn root_path(&self) -> PathBuf {
        PathBuf::from(expand_tilde(&self.root_dir))
    }

    pub fn load() -> Self {
        let path = settings_path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            return Self::default();
        };
        Self::from_value(&v)
    }

    /// JSON değerinden ayar okur (eksik/bozuk alanlar varsayılana düşer).
    pub fn from_value(v: &Value) -> Self {
        let mut s = Self::default();
        let str_of = |key: &str| v.get(key).and_then(Value::as_str).map(|x| x.to_string());
        if let Some(r) = str_of("root_dir")
            && !r.trim().is_empty()
        {
            s.root_dir = r;
        }
        s.theme = match str_of("theme").as_deref() {
            Some("light") => ThemeMode::Light,
            _ => ThemeMode::Dark,
        };
        if let Some(p) = str_of("palette") {
            s.palette = p;
        }
        s.transcript_pref = match str_of("transcript_pref").as_deref() {
            Some("tr") => TranscriptPref::Turkish,
            Some("en") => TranscriptPref::English,
            _ => TranscriptPref::Auto,
        };
        s.lang = match str_of("lang").as_deref() {
            Some("en") => Lang::En,
            _ => Lang::Tr,
        };
        s.timestamps = v.get("timestamps").and_then(Value::as_bool).unwrap_or(true);
        s.download_quality = match str_of("download_quality").as_deref() {
            Some("720") => DownloadQuality::Q720,
            Some("best") => DownloadQuality::Best,
            _ => DownloadQuality::Q1080,
        };
        if let Some(arr) = v.get("samples").and_then(Value::as_array) {
            let mut out: Vec<String> = Vec::new();
            for item in arr {
                let Some(t) = item.as_str() else { continue };
                let t = t.trim();
                if t.is_empty() {
                    continue;
                }
                if out.iter().any(|x: &String| x.eq_ignore_ascii_case(t)) {
                    continue;
                }
                out.push(t.to_string());
                if out.len() >= MAX_SAMPLES {
                    break;
                }
            }
            s.samples = out;
        }
        s
    }

    pub fn save(&self) -> Result<(), String> {
        let path = settings_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| tf!("Ayarlar dizini oluşturulamadı: {}", e))?;
        }
        let v = json!({
            "root_dir": self.root_dir,
            "theme": if self.theme == ThemeMode::Light { "light" } else { "dark" },
            "palette": self.palette,
            "transcript_pref": match self.transcript_pref {
                TranscriptPref::Auto => "auto",
                TranscriptPref::Turkish => "tr",
                TranscriptPref::English => "en",
            },
            "lang": self.lang.code(),
            "timestamps": self.timestamps,
            "download_quality": match self.download_quality {
                DownloadQuality::Q1080 => "1080",
                DownloadQuality::Q720 => "720",
                DownloadQuality::Best => "best",
            },
            "samples": self.samples,
        });
        let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| tf!("Ayarlar kaydedilemedi: {}", e))
    }
}

/// Kısa yardımcı: bir yolun var olup olmadığına bakmadan ebeveyn dizinleri oluşturur.
pub fn ensure_dir(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path)
        .map_err(|e| tf!("Dizin oluşturulamadı ({}): {}", path.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_include_samples() {
        let s = Settings::default();
        assert_eq!(s.samples, vec!["@TED", "@TEDEd"]);
    }

    #[test]
    fn samples_parsing() {
        let v: Value = serde_json::from_str(
            r#"{"samples":[" Veritasium ", "", "@AIStackEngineer", "veritasium", 3, "@alexander-hitt"]}"#,
        )
        .unwrap();
        let s = Settings::from_value(&v);
        assert_eq!(
            s.samples,
            vec!["Veritasium", "@AIStackEngineer", "@alexander-hitt"]
        );
        // Boş dizi: hiç çip gösterilmez.
        let v: Value = serde_json::from_str(r#"{"samples":[]}"#).unwrap();
        assert!(Settings::from_value(&v).samples.is_empty());
        // Alan yoksa varsayılanlar.
        let v: Value = serde_json::from_str(r#"{}"#).unwrap();
        assert_eq!(Settings::from_value(&v).samples, vec!["@TED", "@TEDEd"]);
    }

    #[test]
    fn parses_all_fields() {
        let v: Value = serde_json::from_str(
            r#"{"theme":"light","palette":"ocean","lang":"en","transcript_pref":"en","timestamps":false,"download_quality":"720","samples":["@TED","@TEDEd"]}"#,
        )
        .unwrap();
        let s = Settings::from_value(&v);
        assert_eq!(s.theme, ThemeMode::Light);
        assert_eq!(s.palette, "ocean");
        assert_eq!(s.lang, Lang::En);
        assert_eq!(s.transcript_pref, TranscriptPref::English);
        assert!(!s.timestamps);
        assert_eq!(s.download_quality, DownloadQuality::Q720);
        assert_eq!(s.samples, vec!["@TED", "@TEDEd"]);
        assert_eq!(s.lang.label(), "English");
        assert_eq!(s.lang.code(), "en");
        assert!(Settings::default().root_dir.ends_with("SpARK-Kütüphanesi"));
    }

    #[test]
    fn unknown_values_fall_back() {
        let v: Value = serde_json::from_str(
            r#"{"theme":"mor","palette":42,"lang":"de","transcript_pref":"x","download_quality":"4k"}"#,
        )
        .unwrap();
        let s = Settings::from_value(&v);
        assert_eq!(s.theme, ThemeMode::Dark);
        assert_eq!(s.palette, "spark");
        assert_eq!(s.lang, Lang::Tr);
        assert_eq!(s.transcript_pref, TranscriptPref::Auto);
        assert_eq!(s.download_quality, DownloadQuality::Q1080);
        assert_eq!(s.lang.code(), "tr");
        assert_eq!(s.lang.label(), "Türkçe");
    }

    #[test]
    fn samples_are_capped_and_deduped() {
        let arr: Vec<String> = (0..10).map(|i| format!("\"@k{i}\"")).collect();
        let raw = format!(r#"{{"samples":["@TED","@ted",{}]}}"#, arr.join(","));
        let v: Value = serde_json::from_str(&raw).unwrap();
        let s = Settings::from_value(&v);
        assert_eq!(s.samples.len(), MAX_SAMPLES);
        assert_eq!(s.samples[0], "@TED");
        assert_eq!(s.samples[1], "@k0");
        // Tekrar edenler (büyük/küçük harf duyarsız) elenir.
        assert!(!s.samples.iter().any(|x| x == "@ted"));
    }
}
