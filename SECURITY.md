# Güvenlik Politikası

## Desteklenen sürümler

| Sürüm | Güvenlik desteği |
|---|---|
| 0.2.x | :white_check_mark: |
| < 0.2 | :x: |

## Güvenlik açığı bildirimi

Lütfen güvenlik açıklarını **herkese açık issue olarak bildirmeyin**.

Bunun yerine GitHub'ın özel bildirim kanalını kullanın:

1. Depo sayfasında **Security** sekmesini açın,
2. **Report a vulnerability** düğmesine basın,
3. Açıklamanızda şunları paylaşın:
   - Etkilenen sürüm/commit,
   - Yeniden üretme adımları veya kavram kanıtı,
   - Olası etki (ör. yerel dosya erişimi, komut çalıştırma, veri sızıntısı).

Bildirimi 72 saat içinde alındı sayar, 7 gün içinde ilk değerlendirmeyi
paylaşırız. Düzeltme yayımlandıktan sonra, sizin onayınızla teşekkür amacıyla
sizi anabiliriz.

## Kapsam

SpARK bir masaüstü uygulamasıdır; çalışma zamanında ağ iletişimi ve dosya
erişimi davranışı aşağıdaki bileşenlere dayanır:

- **YouTube'dan okuma:** Yalnızca herkese açık kanal/video sayfaları ve RSS
  akışları HTTPS üzerinden, `curl` alt süreciyle indirilir.
- **Dış araçlar:** `yt-dlp` (transkript ve video indirme) ve `ffmpeg` (birleştirme)
  sistemde kurulu kullanıcı araçları olarak alt süreçle çalıştırılır. Bu araçların
  güncel sürümü kullanılması kullanıcının sorumluluğundadır.
- **Yerel dosyalar:** Transkriptler, indirilen videolar ve `kitaplik.json`
  yalnızca Ayarlar'da seçilen **kök dizin** altında, kanal başlığından üretilen
  güvenli dizin adlarıyla yazılır. Kanal başlıkları dizin adına dönüştürülürken
  yol ayırıcıları ve tehlikeli karakterler temizlenir.
- **Yazı tipleri:** `~/.fonts`, `~/.local/share/fonts` ve sistem yazı tipi
  dizinlerinden okunur; harici bir yazı tipi indirilmez.

Kapsam dışı: kullanıcının kendi sistemindeki zayıf izinler, üçüncü taraf
araçların (`yt-dlp`, `ffmpeg`, `curl`) kendi güvenlik açıkları veya sahte
YouTube içeriğinden kaynaklanan sosyal mühendislik.

## İyi uygulamalar

- Uygulamanın en güncel sürümünü kullanın.
- `yt-dlp` ve `ffmpeg` araçlarını düzenli güncelleyin (Ayarlar → Araçlar
  bölümü sürüm durumunu gösterir).
- Üçüncü taraf bağımsız ikili dosyaları yalnızca resmi kaynaklarından indirin.
