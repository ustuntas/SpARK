//! Basit HTTP yardımcıları.
//!
//! TLS gerektiren istekler için sistemdeki `curl` ikilisini kullanırız; böylece
//! proje ekstra TLS kütüphanesine ihtiyaç duymaz ve tek başına derlenebilir.

use std::io::Write;
use std::process::{Command, Stdio};

use crate::tf;

pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// İsteğe eklenecek varsayılan başlıklar (Türkçe arayüz için `Accept-Language`).
const ACCEPT_LANGUAGE: &str = "tr-TR,tr;q=0.9,en;q=0.8";

/// Verilen adrese GET isteği atar ve gövdeyi ham bayt olarak döner.
pub fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let output = Command::new("curl")
        .args([
            "-fsSL", // sessiz, hatalı HTTP kodunda başarısız ol, yönlendirmeleri izle
            "--compressed",
            "-m",
            "25",
            "-A",
            USER_AGENT,
            "-H",
            &format!("Accept-Language: {ACCEPT_LANGUAGE}"),
            url,
        ])
        .output()
        .map_err(|e| tf!("curl çalıştırılamadı: {}", e))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.trim().lines().last().unwrap_or("bilinmeyen hata");
        return Err(tf!("İstek başarısız ({}): {}", url, msg));
    }
    Ok(output.stdout)
}

/// GET isteği atar ve gövdeyi UTF-8 metne çevirir.
pub fn get_text(url: &str) -> Result<String, String> {
    let bytes = get_bytes(url)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// JSON gövdesini POST eder ve yanıtı UTF-8 metin olarak döner.
/// (YouTube'un `youtubei/v1/browse` devam istekleri için kullanılır.)
pub fn post_json(url: &str, body: &str) -> Result<String, String> {
    let mut child = Command::new("curl")
        .args([
            "-fsSL",
            "--compressed",
            "-m",
            "30",
            "-A",
            USER_AGENT,
            "-H",
            &format!("Accept-Language: {ACCEPT_LANGUAGE}"),
            "-H",
            "Content-Type: application/json",
            "-H",
            "Origin: https://www.youtube.com",
            "--data-binary",
            "@-",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| tf!("curl çalıştırılamadı: {}", e))?;

    if let Some(mut stdin) = child.stdin.take()
        && let Err(e) = stdin.write_all(body.as_bytes())
    {
        return Err(tf!("İstek gövdesi gönderilemedi: {}", e));
    }
    let output = child
        .wait_with_output()
        .map_err(|e| tf!("curl beklenemedi: {}", e))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.trim().lines().last().unwrap_or("bilinmeyen hata");
        return Err(tf!("İstek başarısız ({}): {}", url, msg));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
