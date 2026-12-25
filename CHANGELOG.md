# Değişiklik Günlüğü

Bu projedeki önemli değişiklikler bu dosyada belgelenir.

Biçim [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/) temel alır ve
proje [Semantik Sürümleme](https://semver.org/lang/tr/) kurallarını izler.

## [Yayımlanmadı]

### Eklenenler

- **İki dilli arayüz (Türkçe / English):** `Ayarlar → Dil` kartından arayüz
  dili anında değiştirilir ve `settings.json` içinde `"lang"` olarak saklanır
  (varsayılan `tr`). Sekmeler, düğmeler, ipuçları, boş/hata durumları, toast
  bildirimleri ve Ayarlar dahil tüm arayüz çevrilir; İngilizcede sayı + ad
  birleşimleri tekil/çoğul kurallıdır (`1 channel` / `16 channels`). Göreli
  tarihler (`2 hafta önce` → `2 weeks ago`), ay adları (`7 Ara 2026` →
  `7 Dec 2026`) ve YouTube istatistikleri (`21,5 Mn abone` → `21.5M
  subscribers`) etkin dile çevrilir; kaydedilen transkript Markdown'ının üstveri
  anahtarları dosya biçimi uyumluluğu için Türkçe kalır. Yeni `src/i18n.rs`
  modülü: `tr()`, `tf!` makrosu, `count()`, `relative()`, `localize_meta()`,
  `localize_stat()`.
- **Panoyla metin girişi:** tüm arama ve metin alanlarında (`Alternatifler`
  araması, liste filtresi, `Videolar` ve `Kütüphane` aramaları, `Ayarlar` klasör
  yolu ve `Dene` kanalı, `Kolaj` kanal ekleme) `Ctrl+A / C / X / V` ile
  kopyala-yapıştır ve orta tuşla seçimden yapıştırma çalışır; `eframe`'in
  `clipboard` özelliği etkinleştirildi.
- **Ayarlar → Yalnızca eğitim amaçlıdır bildirimi:** Ayarlar sayfasının sağ
  sütununun başında, uygulamanın yalnızca eğitim/araştırma amacıyla
  geliştirildiğini, medya içeriği barındırmadığını, telif koruması/DRM/erişim
  kısıtlarını aşmadığını ve indirilen içeriklerden kullanıcının sorumlu
  olduğunu belirten kart eklendi. Metin arayüz diline göre Türkçe ya da
  İngilizce gösterilir (`i18n` tablosunda karşılığı vardır) ve `DISCLAIMER.md`
  dosyasına yönlendirir.
- **Ayarlar → Üyelikler kartı (CRUD + arama):** Abone olunan kanallar ayrı bir
  kart altında listelenir; `Üyeliklerde ara…` kutusu başlık, handle, açıklama
  ve anahtar kelimelerde Türkçe karakter ve büyük/küçük harf duyarsız canlı
  süzme yapar (`subscriptions::filter`). Kanal adı / `@handle` / bağlantı
  yazılan hap girdi ve `Ekle` düğmesiyle kanal arka planda çözülüp üyeliklere
  eklenir; her satırdaki `Düzenle` görünen ad ve `@handle`'ı satır içinde
  düzenlemeye (`subscriptions::update`, `@handle` biçimine normalleştirme),
  `Çıkar` ise üyelikten çıkarmaya izin verir. Liste kendi kaydırma alanında
  gösterilir; değişiklikler anında `subscriptions.json`'a yazılır, toast ile
  bildirilir ve Kolaj tazelenir. Yeni `AppMsg::UpdateSubscription` olayı,
  `subscriptions::normalize_handle/update/matches/filter` işlevleri ve
  çeviriler eklendi.
- **Yasal uyarı (yalnızca eğitim amaçlı):** `DISCLAIMER.md` eklendi (Türkçe +
  English): uygulamanın yalnızca eğitim/araştırma amacıyla geliştirildiği,
  hiçbir medya içeriği barındırmadığı, DRM/erişim kısıtlarını aşmadığı, telif
  haklarına ve YouTube Hizmet Şartları'na uyumun kullanıcı sorumluluğunda
  olduğu ve sorumluluk reddi açıklanıyor. README'de belirgin uyarı bloğu ve
  Lisans bölümünde özet eklendi; `LICENSE` (MIT) metni değiştirilmedi.
  `DISCLAIMER.md` sürüm paketlerine ve `docs/PUBLISHING.md` altyapı tablosuna
  dahil edildi.

### Düzeltilenler

- `Ayarlar → Klasör seç…` penceresindeki klasör listesi taşıyor ve fare
  tekerleğiyle kaydırılamıyordu: satırlar artık kaydırma alanının kırpılmış
  iç çizicisiyle çiziliyor (liste dikdörtgeninin dışına taşmıyor, alt
  düğmelerin üzerine binmiyor) ve "başa dön" isteği yalnızca bir karede
  uygulanıyor (önceki kod her karede kaydırmayı sıfırlıyordu). Klasöre girince
  ve `Üst dizin` ile dönünce liste baştan başlıyor; fare tekerleği iki yönde de
  çalışıyor.
- `Alternatiflerini bul →` ipucu, `← Geri` ve `↑ Üst dizin` düğmelerinin
  yanında küçük boş kutu (tofu) görünüyordu: `egui`'nin gömülü yazı tipinde
  ok glifleri yok. Metinlerden ok karakterleri çıkarıldı; oklar artık fonta
  bağlı olmadan `paint_arrow_left/right/up` ile vektör olarak çiziliyor ve
  ikonlu düğmeler `widgets::icon_text_button` + `ButtonIcon` üzerinden
  kuruluyor.
- `Kanalı YouTube'da aç` düğmesinin etiketi düğme sınırını aşıp `Üye ol`
  düğmesinin üzerine biniyordu; iki düğme artık tam genişlikte alt alta
  duruyor ve uzun etiketler üç noktayla kısalıyor.
- Düğmeler tek görsel dile kavuştu: birincil, ikincil, vurgulu ikincil,
  üyelik, simge ve çip düğmeleri aynı kapsül biçimini, iç çerçeveyi, hover
  ışımasını ve basma geri bildirimini paylaşıyor; `Ara`, `Tekrar dene`,
  `← Geri`, `Kanalı YouTube'da aç`, `Daha fazla yükle`, örnek çipler ve
  `Benzerlik / Abone` seçicisi ortak bileşenlere taşındı.
- `/c/` ve `/user/` biçimli eski kanal bağlantıları normalleştirilirken kanal
  adı kayboluyordu (`https://www.youtube.com/c` gibi); artık ada göre tam
  kanal adresine (`/c/SomeName`, `/user/OldUser`) çevriliyor. Göreli tarih
  ayrıştırması `dün` ve `bugün` ifadelerini de tanıyor.

### Değiştirilenler

- **Dene kanalları varsayılanları:** fabrika ayarındaki hazır çipler artık
  yalnızca `@TED` ve `@TEDEd`; `Varsayılana dön` bu iki kanalı yazar.
  Ayarlar kartındaki düzenleme için eklenen boş satırlar artık ayar dosyasına
  yazılmıyor.
- **Test kapsamı genişletildi:** birim testleri 21 → 48'e çıkarıldı; `text`,
  `theme`, `library`, `date`, `settings`, `i18n`, `videos`, `youtube` ve
  `subscriptions` (handle normalleştirme, güncelleme, arama) modülleri için
  yeni testler eklendi.
- **Sürüm adlandırması netleştirildi:** README'ye `v2` (ürün nesli) ile
  `0.2.0` / `v0.2.0` (SemVer yazılım sürümü) arasındaki ayrımı açıklayan kısa
  bir not eklendi.

## [0.2.0] — 2026-12-25

İlk herkese açık sürüm (**SpARK v2**). Rust + `egui`/`eframe` ile yazılmış,
API anahtarı gerektirmeyen masaüstü uygulaması.

### Eklenenler

- **Alternatifler sekmesi**
  - Kanal çözümleme: kanal adı, `@handle`, kanal kimliği ya da tam bağlantı.
  - Alternatif keşfi: ilgili videolardaki kanallar + konu etiketlerinden üretilen
    arama sorguları, TR↔EN çeviri çiftleriyle konu örtüşmesi puanlaması ve
    `%50–%97` arası sezgisel eşleşme yüzdesi.
  - İki sütunlu alternatif kart ızgarası, canlı filtre kutusu,
    `Benzerlik / Abone` sıralaması, kart hover ipucu.
  - **Alternatiften alternatife gezinme:** karta tıklayınca tarayıcı açılmaz;
    kanal kaynak olur ve kendi alternatifleri aranır. Üst şeritteki `← Geri`
    düğmesi gezinme geçmişindeki önceki sonuca (filtre + sıralama korunarak)
    döner.
  - Arayüzü birebir yansıtan iskelet yükleme ekranı ve `Tekrar dene` akışı.
- **Videolar sekmesi**
  - Kanalın videoları `1 Gün / 7 Gün / 30 Gün / 90 Gün / Tümü` tarih
    filtreleriyle listelenir; `Yeni / Eski / İzlenme / Süre` sıralaması ve
    başlık/konu araması yapılır.
  - Devam jetonuyla `Daha fazla yükle` (30 → 60 → 90 …).
  - `Transkript çıkar` (yt-dlp altyazısından Türkçe üstverili Markdown) ve
    `Video indir` (kalite seçimi Ayarlar'dan) işlemleri canlı ilerleme gösterir.
- **Kolaj sekmesi**
  - Üye olunan kanalların son 10 videosu bento ızgarasında gösterilir.
  - Transkripti olan videolarda alıntı döşemeleri; `Transkript` / `Transkript
    çıkar` hapı; transkript modalı; kanal ekleme kutusu; `Yenile` ve
    `Üyelikten çık`.
- **Kütüphane sekmesi**
  - Kaydedilen transkriptlerin taranması, gün filtresi, arama, sıralama,
    Markdown görüntüleyici.
- **Ayarlar sekmesi**
  - Kütüphane kök dizini seçimi (klasör tarayıcı modalı), `light/dark` tema ve
    7 renk paleti (`spark`, `ocean`, `violet`, `emerald`, `sunset`, `amber`,
    `mint`).
  - `Dene kanalları` listesi (varsayılan: `Veritasium`, `@AIStackEngineer`,
    `@alexander-hitt`; en fazla 6 kanal).
  - Transkript dili, zaman damgaları, indirme kalitesi, araç durumu.
- **Üyelikler** — kaynak panelde ve her kartta `Üye ol / Üyesin` (uygulama içi
  işaret; `~/.config/spark/subscriptions.json`).
- **Arayüz** — elle çizilen özel başlık çubuğu, sekme çubuğu, kenar tutamaçları,
  toast bildirimleri, kart-yerel modal katmanı, açık/koyu tema.
- **Komut satırı** — `--probe`, `--videos`, `--transcript`, `--help`.
- **Testler** — 19 birim testi (tarih, görüntülenme ayrıştırma, altyazı,
  ayarlar, üyelikler, kolaj, takip sorgusu).
- **Belgeler** — ayrıntılı README, katkı rehberi, davranış kuralları, güvenlik
  politikası, sorun/PR şablonları, kurulum ve paketleme betikleri.

### Düzeltilenler

- Alternatif kartında açıklama metni, kanal logosuyla çakışıyordu; açıklama artık
  logonun altından başlıyor (kart yüksekliği 142 → 168 px).
- Kart hover ipucu ile alt rozetler üst üste biniyordu; hover'da rozetler
  çekilip yerine `Alternatiflerini bul →` ipucu geliyor.

[Yayımlanmadı]: https://github.com/ustuntas/SpARK/commits/main
[0.2.0]: https://github.com/ustuntas/SpARK/releases/tag/v0.2.0
