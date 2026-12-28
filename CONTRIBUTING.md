# Katkıda Bulunma Rehberi

SpARK'a katkı vermekten mutluluk duyarız! Hata bildirimleri, belge düzeltmeleri
ve yeni özellik önerileri dahil her türlü katkı değerlidir. Katkı verirken
[Code of Conduct](CODE_OF_CONDUCT.md) metnine uymanız beklenir.

## Dil

Sorun (issue), tartışma ve pull request kayıtlarında **Türkçe veya İngilizce**
kullanabilirsiniz; ikisi de kabul edilir. Arayüz iki dillidir (**Türkçe /
İngilizce**); kaynak metinler Türkçe yazılır ve `i18n::tr("…")` / `tf!` /
`i18n::count()` ile çevrilir. Yeni bir arayüz metni eklerken İngilizce
karşılığını `src/i18n.rs` tablosuna ekleyin.

## Başlamadan önce

- Önce mevcut [issue](https://github.com/ustuntas/SpARK/issues) kayıtlarına göz
  atın; benzer bir açık kayıt varsa oraya yorum yapmak tercih edilir.
- Büyük bir özellik veya davranış değişikliği planlıyorsanız, çalışmaya
  başlamadan önce bir issue açıp yaklaşımı paylaşın.
- Güvenlik açıkları için **issue açmayın**; [SECURITY.md](SECURITY.md)
  belgesindeki özel bildirim yolunu kullanın.

## Geliştirme ortamı

### Gereksinimler

| Araç | Amaç |
|---|---|
| Rust **1.95+** (rustup) | `eframe 0.38` / `egui 0.38` MSRV'i 1.95'tir; `edition = "2024"` |
| `curl` | HTTPS istekleri (veri katmanı `curl` alt süreci kullanır) |
| `yt-dlp` | Transkript çıkarma ve video indirme (çalışma zamanı; opsiyonel) |
| `ffmpeg` | Video indirmede ses+görüntü birleştirme (çalışma zamanı; opsiyonel) |
| `xdg-open` | Tarayıcı/dosya yöneticisi açma (çalışma zamanı) |
| X11 + OpenGL | `eframe` `glow` + `x11` özellikleriyle derlenir |

Debian/Ubuntu eşdeğeri:

```bash
sudo apt-get install -y curl ffmpeg xdg-utils \
    libx11-dev libxkbcommon-dev libgl1-mesa-dev
# yt-dlp: https://github.com/yt-dlp/yt-dlp/releases (önerilen: tek dosyalık sürüm)
```

### Kurulum ve komutlar

```bash
git clone https://github.com/ustuntas/SpARK.git
cd SpARK

cargo build                  # hata ayıklama derlemesi (~1–5 sn artımlı)
cargo run                    # uygulamayı başlat
cargo test                   # birim testleri (45 test)
cargo fmt --check            # biçim denetimi
cargo clippy --all-targets   # ipuçları (-D warnings)
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps  # belge denetimi
cargo build --release        # dağıtım derlemesi (LTO, strip)
```

Çevrimdışı çalışmak isterseniz `--offline` ekleyebilirsiniz
(`cargo build --offline`, `cargo test --offline`); bağımlılıklar önbellekte
olmalıdır.

### Arayüzü elle doğrulama

Uygulama elle çizilen bir `egui` arayüzü kullandığı için görsel değişikliklerde
ekran görüntüsüyle doğrulama önerilir. İzole bir sanal ekranda çalıştırabilirsiniz:

```bash
Xvfb :99 -screen 0 1600x1000x24 -ac +extension GLX +render -noreset &
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 cargo run
```

Başka bir kabuktan pencereyi bulup sürükleyebilir, tuş gönderebilir ve görüntü
alabilirsiniz (`xdotool`, ImageMagick `import`).

Hızlı CLI sınamaları için: `--probe`, `--videos`, `--transcript`, `--help`;
hata ayıklama için `SPARK_DEBUG=1`, dizin güncellemesi için
`SPARK_SAVE_INDEX=1` (ayrıntılar README'de).

## Pull request süreci

1. Depoyu çatallayın (fork) ve `main` üzerinden bir dal açın:
   `feat/kisa-aciklama`, `fix/kisa-aciklama`, `docs/...`, `chore/...`.
2. Değişiklikleri odaklı ve küçük tutun; ilgisiz düzenlemeleri ayrı PR'lara
   bölün.
3. Yeni mantık ekliyorsanız birim testi ekleyin (`#[cfg(test)]` bloğu ilgili
   modülün sonunda yer alır).
4. Göndermeden önce yerelde çalıştırın:

   ```bash
   cargo fmt
   cargo test
   cargo clippy --all-targets
   cargo build
   ```

5. Arayüzü etkileyen değişikliklerde ekran görüntüsü ekleyin.
6. Commit mesajları kısa ve emir kipinde olsun; bir önek kullanın:
   `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`.
7. PR açıklamasında **ne** ve **neden** değiştiğini yazın; ilgili issue'yu
   (`Closes #12`) bağlayın.

Kalite kapıları her değişiklikte yerelde çalıştırılır: `cargo fmt --all -- --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test` ve `cargo build` temiz
geçmeden birleştirme yapılmaz.

## Tasarım ilkeleri

- **API anahtarı yok:** Veriler YouTube'un herkese açık sayfalarından okunur;
  yeni bir dış servis veya çalışma zamanı bağımlılığı eklemekten kaçının.
- **Yeni crate eklemeyin:** Ağır bir bağımlılık gerekiyorsa önce issue'da
  tartışın; TLS ve medya işleri `curl`/`yt-dlp`/`ffmpeg` alt süreçleriyle yapılır.
- **Arayüz elle çizilir:** Standart `egui` widget görünümü kullanılmaz;
  `Painter` tabanlı çizim, `theme.rs` paleti ve `widgets.rs` yardımcıları
  kullanılır.
- **Kullanıcı verisi:** Ayarlar `~/.config/spark/settings.json`, üyelikler
  `~/.config/spark/subscriptions.json`, kütüphane Ayarlar'daki kök dizin
  altında tutulur. Yeni kalıcı veri eklerseniz şema sürümü ve geriye dönük
  uyumluluğu koruyun.
- **Uyarısız derleme:** `cargo build` 0 uyarı ile tamamlanmalıdır.

## Lisans

Katkılarınız [MIT Lisansı](LICENSE) altında yayımlanır; PR göndererek
katkınızın bu lisansla dağıtılmasına izin vermiş olursunuz.
