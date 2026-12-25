//! Tarih/saat yardımcıları: harici bir tarih kütüphanesi kullanmadan
//! ISO-8601 ayrıştırma, sivil tarih dönüşümleri ve Türkçe biçimlendirme.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS_TR: [&str; 12] = [
    "Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara",
];
const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Etkin arayüz diline göre ay kısaltmaları.
fn months() -> &'static [&'static str; 12] {
    if crate::i18n::is_en() {
        &MONTHS_EN
    } else {
        &MONTHS_TR
    }
}

/// Şu anki UNIX zamanı (saniye).
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Gün sayısını (1970-01-01'den itibaren) yıl/ay/gün'e çevirir.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Yıl/ay/günü gün sayısına çevirir (1970-01-01'den itibaren).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m as i64 - 3 } else { m as i64 + 9 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Yerel saat dilimi farkı (saniye). Sistemin `date +%z` çıktısından bir kez okunur.
fn local_offset_secs() -> i64 {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        let out = std::process::Command::new("date").arg("+%z").output().ok();
        let txt = out
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        parse_offset(&txt).unwrap_or(0)
    })
}

fn parse_offset(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 3 {
        return None;
    }
    let sign = match b[0] {
        b'+' => 1,
        b'-' => -1,
        b'Z' | b'z' => return Some(0),
        _ => return None,
    };
    let hh: i64 = s[1..3].parse().ok()?;
    let rest = &s[3..];
    let mm: i64 = if let Some(r) = rest.strip_prefix(':') {
        r.get(0..2).and_then(|m| m.parse().ok()).unwrap_or(0)
    } else if rest.len() >= 2 {
        rest.get(0..2).and_then(|m| m.parse().ok()).unwrap_or(0)
    } else {
        0
    };
    Some(sign * (hh * 3600 + mm * 60))
}

/// ISO-8601 damgasını (veya yalnızca tarihi) UNIX zamanına çevirir.
/// Örn: `2026-12-07T08:43:48-08:00`, `2026-12-07T16:43:48Z`, `2026-12-07`.
pub fn parse_iso(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() < 10 {
        return None;
    }
    let y: i64 = s.get(0..4)?.parse().ok()?;
    let m: u32 = s.get(5..7)?.parse().ok()?;
    let d: u32 = s.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    let mut secs = days * 86_400;
    let rest = &s[10..];
    if rest.is_empty() {
        return Some(secs);
    }
    let time = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    let (hh, mm, ss) = if time.len() >= 8 {
        (
            time[0..2].parse::<i64>().ok()?,
            time[3..5].parse::<i64>().ok()?,
            time[6..8].parse::<i64>().ok()?,
        )
    } else if time.len() >= 5 {
        (
            time[0..2].parse::<i64>().ok()?,
            time[3..5].parse::<i64>().ok()?,
            0,
        )
    } else {
        return None;
    };
    secs += hh * 3600 + mm * 60 + ss;
    let tz_part = &time[8.min(time.len())..];
    let tz = tz_part.trim();
    if tz.is_empty() {
        // Saat dilimi belirtilmemiş: yerel kabul et.
        secs -= local_offset_secs();
    } else if tz.eq_ignore_ascii_case("z") {
        // UTC
    } else if let Some(off) = parse_offset(tz) {
        secs -= off;
    }
    Some(secs)
}

/// UNIX zamanını "7 Ara 2026" biçiminde (yerel saat) döndürür.
pub fn format_date_tr(ts: i64) -> String {
    let local = ts + local_offset_secs();
    let days = local.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{} {} {}", d, months()[(m - 1) as usize], y)
}

/// UNIX zamanını "7 Ara 2026 16:45" biçiminde (yerel saat) döndürür.
pub fn format_datetime_tr(ts: i64) -> String {
    let local = ts + local_offset_secs();
    let days = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{} {} {} {:02}:{:02}",
        d,
        months()[(m - 1) as usize],
        y,
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// UNIX zamanını ISO-8601 biçimine (yerel saat dilimiyle) çevirir.
#[allow(dead_code)]
pub fn iso_from_unix(ts: i64) -> String {
    let off = local_offset_secs();
    let local = ts + off;
    let days = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let sign = if off >= 0 { '+' } else { '-' };
    let aoff = off.abs();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60,
        sign,
        aoff / 3600,
        (aoff % 3600) / 60
    )
}

/// `yyyy-mm-dd` biçiminde yerel tarih (dosya adları için).
pub fn ymd_local(ts: i64) -> String {
    let local = ts + local_offset_secs();
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// "37:28" / "1:02:03" biçimindeki süreyi saniyeye çevirir.
pub fn parse_duration(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut total: u32 = 0;
    for p in &parts {
        let v: u32 = p.trim().parse().ok()?;
        total = total * 60 + v;
    }
    Some(total)
}

/// Saniyeyi "mm:ss" veya "h:mm:ss" biçimine çevirir.
pub fn format_duration(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Türkçe "2 hafta önce", "1 gün önce", "3 sa. önce", "1 yıl önce" gibi
/// göreli zaman metnini yaklaşık UNIX zamanına çevirir.
pub fn parse_relative_tr(text: &str) -> Option<i64> {
    let t = text.to_lowercase();
    let t = t.replace("önce", " ");
    let t = t.trim();
    if t.contains("az") || t.contains("şimdi") || t.contains("yeni") || t.contains("henüz") {
        return Some(unix_now());
    }
    if t == "dün" {
        return Some(unix_now() - 86_400);
    }
    if t == "bugün" {
        return Some(unix_now());
    }
    let num: i64 = t
        .split_whitespace()
        .find_map(|w| w.trim_matches(|c: char| !c.is_ascii_digit()).parse().ok())?;
    let unit_secs: i64 = if t.contains("saniye") || t.contains("sn.") || t.contains("sn ") {
        1
    } else if t.contains("dakika") || t.contains("dk.") || t.contains("dk ") || t.contains("dak.") {
        60
    } else if t.contains("saat") || t.contains("sa.") || t.contains("sa ") {
        3600
    } else if t.contains("gün") || t.contains("günlük") {
        86_400
    } else if t.contains("hafta") || t.contains("hf.") || t.contains("hf ") {
        7 * 86_400
    } else if t.contains("ay") {
        30 * 86_400
    } else if t.contains("yıl") || t.contains("sene") {
        365 * 86_400
    } else {
        return None;
    };
    Some(unix_now() - num * unit_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_dates() {
        let ts = parse_iso("2026-12-07T08:43:48-08:00").unwrap();
        let expected = days_from_civil(2026, 12, 7) * 86_400 + 16 * 3600 + 43 * 60 + 48;
        assert_eq!(ts, expected);
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(
            parse_iso("2026-12-07").unwrap(),
            days_from_civil(2026, 12, 7) * 86_400
        );
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("37:28"), Some(2248));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(format_duration(2248), "37:28");
    }

    #[test]
    fn duration_edges() {
        assert_eq!(parse_duration("0:00"), Some(0));
        assert_eq!(parse_duration(" 2:05 "), Some(125));
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration("1:2:3:4"), None);
        assert_eq!(format_duration(0), "00:00");
        assert_eq!(format_duration(3723), "1:02:03");
    }

    #[test]
    fn iso_offsets_and_leap_day() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(parse_iso("1970-01-01T00:00:00-02:00"), Some(2 * 3600));
        assert_eq!(parse_iso("bozuk"), None);
        assert_eq!(
            days_from_civil(2024, 2, 29),
            days_from_civil(2024, 3, 1) - 1
        );
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }

    #[test]
    fn relative_tr_to_unix() {
        let now = unix_now();
        let two_days = parse_relative_tr("2 gün önce").unwrap();
        assert!((now - two_days - 2 * 86_400).abs() <= 5);
        let three_hours = parse_relative_tr("3 sa. önce").unwrap();
        assert!((now - three_hours - 3 * 3600).abs() <= 5);
        let yesterday = parse_relative_tr("dün").unwrap();
        assert!((now - yesterday - 86_400).abs() <= 5);
        assert!((parse_relative_tr("bugün").unwrap() - now).abs() <= 5);
        assert!((parse_relative_tr("az önce").unwrap() - now).abs() <= 5);
        assert!(parse_relative_tr("bilinmeyen").is_none());
    }
}
