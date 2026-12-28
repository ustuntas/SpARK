# SpARK v2 — YouTube Kanal Alternatifleri, Video Listesi ve Transkript Kütüphanesi

[![Release](https://img.shields.io/github/v/release/ustuntas/SpARK?sort=semver)](https://github.com/ustuntas/SpARK/releases)
[![License: MIT](https://img.shields.io/badge/lisans-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.95%2B-orange.svg)](https://www.rust-lang.org)

Bir YouTube kanalı verdiğinizde o kanala benzer / alternatif kanalları bulup
modern bir arayüzde listeleyen; ayrıca kanalın videolarını **1 / 7 / 30 / 90 gün
ve tümü** filtreleriyle listeleyip seçtiğiniz videonun **transkriptini Türkçe
üstverili bir Markdown dosyası** olarak kaydeden, isteğe bağlı olarak videoyu
indiren ve tüm bunları aranabilir bir **kütüphanede** toplayan masaüstü
uygulaması. Kanallara **üye olabilir** ve üye olduğunuz kanalların **son 10
videosunu** transkriptleriyle birleşen modern bir **bento kolajında**
izleyebilirsiniz. Rust + `egui`/`eframe` ile yazılmıştır; tüm arayüz elle çizilir
(özel başlık çubuğu, kenar tutamaçları, degrade vurgular, yükleme iskeleti,
toast bildirimleri, kart-yerel modal katmanı, açık/koyu tema ve seçilebilir
vurgu paletleri). Arayüz **Türkçe ve İngilizce** kullanılabilir; dil Ayarlar →
**Dil** kartından değiştirilir.

> **API anahtarı gerekmez.** Veriler YouTube'un herkese açık sayfalarından canlı
> olarak okunur: kanal sayfası (`ytInitialData`), kanal RSS akışı, ilgili
> videoların izleme sayfaları, kanal arama sonuçları ve video listesi
> `richGridRenderer` + devam (continuation) istekleri. Transkript ve video
> indirme için sistemdeki `yt-dlp` (ve birleştirme için `ffmpeg`) kullanılır.

> [!IMPORTANT]
> **Yalnızca eğitim ve araştırma amaçlıdır / For educational and research use only.**
> SpARK hiçbir medya içeriği barındırmaz veya dağıtmaz; telif korumasını,
> DRM'yi ya da erişim kısıtlarını aşmaz. Uygulamayı kullanarak YouTube Hizmet
> Şartları'na ve yürürlükteki telif mevzuatına uymakla yükümlüsünüz. Ayrıntılar
> ve sorumluluk reddi: [DISCLAIMER.md](DISCLAIMER.md).

> **Sürüm adlandırması:** Ad ve arayüzdeki `v2` ürün neslini (ikinci SpARK),
> `0.2.0` / `v0.2.0` ise [SemVer](https://semver.org/lang/tr/) yazılım sürümünü
> belirtir; ikisi bilinçli olarak ayrı tutulur.

## Ekran görüntüleri

| Karşılama ekranı (Türkçe) | Alternatif kanallar (Türkçe) | Ayarlar — eğitim bildirimi ve Üyelikler (Türkçe) |
|---|---|---|
| ![Karşılama ekranı](docs/screenshots/welcome.png) | ![Alternatif kanallar](docs/screenshots/alternatives.png) | ![Ayarlar](docs/screenshots/settings.png) |

| Karşılama ekranı (English) | Settings — educational notice and Subscriptions (English) |
|---|---|
| ![Welcome](docs/screenshots/welcome_en.png) | ![Settings](docs/screenshots/settings_en.png) |

> Görüntüler uygulamanın kendi arayüzünden alınmıştır (koyu tema, `spark` paleti).
> Arayüz hem Türkçe hem İngilizce kullanılabilir; dil seçimi Ayarlar → **Dil**
> kartındadır ve `settings.json` içinde `"lang"` olarak saklanır.

## Sekmeler ve özellikler

Üstteki sekme çubuğu beş bölümden oluşur (`Alternatifler`, `Videolar`,
`Kolaj`, `Kütüphane`, `Ayarlar`); alt başlık etkin sekmeye göre değişir ve
başlık çubuğunda küçük bir **v2** rozeti bulunur. Boş sekmelerdeki **“Dene:”**
çipleri Ayarlar → **Dene kanalları** kartından düzenlenir (varsayılan: `@TED`, `@TEDEd`).

### 1. Alternatifler (v1 özellikleri)

- **Kanal çözümleme** — kanal adı (`veritasium`), `@handle` (`@evrimagaci`) ya da
  tam kanal bağlantısı (`https://www.youtube.com/@mkbhd`).
- **Alternatif keşfi** — kaynak kanalın son videolarındaki “ilgili kanallar”,
  konu etiketleri üzerinden yapılan kanal aramaları ve ilgili kanalların kanal
  sayfalarından zenginleştirilmiş profiller (açıklama, abone, video sayısı,
  konu etiketleri).
- **Puanlama** — konu örtüşmesi (TR↔EN çeviri çiftleriyle), ilgili video
  sayısı ve popülerlik bileşenlerinden oluşan bir skor; arayüzde
  **%50–%97 arası sezgisel bir “eşleşme yüzdesi”** olarak gösterilir.
- **Arayüz** — hero arama çubuğu, kaynak kanal paneli, iki sütunlu alternatif
  kart ızgarası, canlı filtre kutusu, `Benzerlik / Abone` sıralaması.
- **Alternatiften alternatife gezinme** — bir alternatif karta tıklandığında
  tarayıcı açılmaz; o kanal yeni kaynak olur ve **kendi alternatifleri** aranır
  (`followup_query`: önce `@handle`, yoksa kanal bağlantısı). Kaynak panelindeki
  `Kanalı YouTube'da aç` düğmesi kanalı tarayıcıda açar. Üst şeritteki
  **Geri** düğmesi (ok simgesi fonta bağımlı olmadan çizilir), gezinme
  geçmişindeki bir önceki sonuca (filtre ve sıralama dahil) anında döner; elle
  yapılan yeni bir arama geçmişi sıfırlar.
- **Kart düzeni** — alternatif kartında açıklama, 56 px'lik logonun 8 px
  altından başlar (çakışma olmaz) ve 2 satırla sınırlıdır; hover'da alt
  rozetler çekilip yerine çizilen sağ ok simgesiyle `Alternatiflerini bul`
  ipucu gelir.
- **Yükleme deneyimi** — sonuç düzeniyle birebir aynı iskelet ve aşama metniyle
  nabız atan placeholder'lar; hata durumunda **Tekrar dene** akışı.
- **Üyelik** — kaynak kanal panelinin altındaki `Kanalı YouTube'da aç`
  düğmesinin yanındaki **Üye ol / Üyesin** düğmesi ve her alternatif kartının
  sağ altındaki küçük **Üye ol / Üyesin** hapı ile kanala üye olunur/çıkılır
  (durum anında `subscriptions.json`'a yazılır ve Kolaj sekmesine yansır).
- **Dene çipleri** — boş ekrandaki “Dene:” çipleri Ayarlar'daki *Dene
  kanalları* listesinden gelir.

### 2. Videolar

- **Kanal arama** — sekmenin üstündeki hap biçimli arama kutusuna kanal adı,
  `@handle` ya da bağlantı yazılır (`Enter` ile başlatılır).
- **Tarih filtreleri** — `1 Gün`, `7 Gün`, `30 Gün`, `90 Gün`, `Tümü`
  segmentleri. Filtre, videoların yayın zamanına (`published`, RSS'ten kesin
  tarih) göre uygulanır; göreli tarih etiketleri de gösterilir.
- **Sıralama** — `Yeni`, `Eski`, `İzlenme`, `Süre`.
- **Arama** — başlık, kanal adı ve konu etiketleri üzerinde Türkçe karakter
  duyarsız token/alt dizgi araması (tüm kelimeler eşleşmelidir).
- **Video kartları** — küçük resim, süre, başlık, kanal · tarih · görüntülenme,
  konu çipleri; transkripti kayıtlı olanlarda **“Transkript kayıtlı”** rozeti.
- **Eylemler** — `Transkript çıkar` (yt-dlp ile altyazıdan Markdown üretir,
  kütüphaneye kaydeder ve modalda gösterir; dosya varsa `Transkripti aç`
  modalı açılır), indirme simgesi (video indirme; kalite Ayarlar'dan seçilir;
  ilerleme kartın birincil düğmesinde `Video indiriliyor… %NN` /
  `Video birleştiriliyor…` olarak görünür), harici bağlantı simgesi ve küçük
  resim/başlık tıklaması (YouTube'da açar). Hatalar modal içinde açıklayıcı
  mesajla bildirilir.
- **Daha fazla yükle** — YouTube'un devam (continuation) jetonuyla 30'arlı
  sayfalar eklenir (30 → 60 → 90 …). Yüklenen/eklenen katalog kanalın
  `kitaplik.json` dizinini günceller; böylece Kütüphane'de arama ve Ayarlar'daki
  istatistikler bu katalogdan yararlanır.
- **Hata / tekrar dene** akışı — kanal bulunamazsa ya da istek başarısız olursa
  hata kartı ve `Tekrar dene` düğmesi görünür.
- **Üyelik** — kanal özeti şeridinin sağındaki **Üye ol / Üyesin** düğmesi
  kanalı üyeliklere ekler/çıkarır.
- **Dene çipleri** — boş ekrandaki “Dene:” çipleri Ayarlar'daki *Dene
  kanalları* listesinden gelir.

### 3. Kolaj

Üye olduğunuz kanalların **son 10 videosunu** modern bir **bento kolajı**
hâlinde gösterir; transkriptler kolajın parçasıdır.

- **Üst satır** — kanal ekleme kutusu (`Üye olmak için kanal adı, @handle ya da
  bağlantı…` → kanal çözülür, üye olunur ve kolajı yüklenir), sağda `Yenile`
  düğmesi (tüm kanalların videolarını ve transkript eşlemesini tazeler) ve özet
  istatistik (`N kanal · N video · N transkript`).
- **Bento ızgarası (4 sütun)** — hero (2×2), dört küçük (1×1), üç geniş (2×1)
  ve kalan küçük döşemeler; toplam 10 video. Hero ve geniş döşemeler yüksek
  çözünürlüklü küçük resmi (`maxresdefault`, yoksa `mqdefault`) kullanır;
  görseller kırpılarak (cover) yuvarlatılmış köşelerle çizilir, altlarına
  degrade karartma ve başlık eklenir.
- **Alıntı döşemeleri (transkript + video birleşimi)** — geniş (2×1)
  döşemelerde video için transkript varsa döşeme fotoğraf yerine tipografik
  bir **alıntı kartına** dönüşür: vurgu tonlu zemin, dev tırnak işareti,
  `TRANSKRİPT` mini etiketi, Markdown'dan çıkarılan ilk ~300 karakterlik alıntı,
  zaman damgası (ör. `00:12`), video başlığı ve süre. Tıklamak transkript
  modalını açar.
- **Transkript düğmeleri** — görsel döşemelerin sağ altında: transkript varsa
  degrade **Transkript** hapı (modal açar); yoksa koyu cam **Transkript çıkar**
  hapı (yt-dlp ile arka planda altyazıdan transkript çıkarır, kütüphaneye
  kaydeder, döşemeyi alıntı kartına dönüştürür ve modalda gösterir). İşlem
  sırasında hap spinner + aşama metnine dönüşür; aynı anda tek iş çalışır.
- **Harici düğme** — her döşemenin sağ altındaki cam daire videoyu YouTube'da
  açar; alıntı döşemelerinde de vardır.
- **Bölüm başlığı** — kanal avatarı, adı, `@handle`, `abone · video · son N
  video · K transkript` özeti; sağda `Üyelikten çık`, kanalı YouTube'da açma ve
  yenileme simgeleri.
- **Durumlar** — yükleme sırasında 10 döşemelik iskelet + hero üzerinde spinner
  ve aşama metni; hata durumunda açıklama ve `Tekrar dene`; videolar boşsa
  bilgi kutusu.
- **Boş durum** — hiç üyelik yoksa kolaj ikonu, açıklama ve (Ayarlar'daki
  listeye göre) en fazla 3 **“Dene:”** çipi gösterilir; çipe tıklamak kanalı
  çözüp üye yapar.
- **Transkript modalı** — Kütüphane'deki modalın aynısı: başlık, kanal · dil,
  dosya yolu, kelime sayısı, `Dosyayı aç` / `Klasörde göster`, kaydırılabilir
  Markdown gövdesi. Hatalar mesaj modalında gösterilir.
- **Klavye** — `Ctrl+L` / `Ctrl+K` kanal ekleme kutusunu odaklar; `Esc` açık
  modalı kapatır.

### 4. Kütüphane

- **Taranan ana dizin** — Ayarlar'da seçilen kök dizin altındaki tüm kanal
  klasörleri taranır (`<köks>/<Kanal>/kitaplik.json`); transkripti ya da
  videosu diskte bulunan kayıtlar listelenir. Diskten dosya silinirse kart da
  düşer.
- **Arama** — başlık, kanal adı, handle, yayın etiketi ve konu etiketleri
  üzerinde Türkçe duyarsız token/alt dizgi araması (`Ctrl+L` / `Ctrl+K` bu
  kutuyu odaklar).
- **Filtreler** — `1 Gün / 7 Gün / 30 Gün / 90 Gün / Tümü` gün segmenti ve
  `Yeni / Eski` sıralaması.
- **Kartlar** — kanal avatarı, başlık, “kanal · tarih · süre · görüntülenme”,
  `Transkript` / `Video` rozetleri, konu çipleri; `Aç` (transkript varsa
  Markdown'ı uygulama içi modalda gösterir), `Videoyu aç` (video indirildiyse
  dosyayı varsayılan oynatıcıda açar), klasör simgesi (klasörde göster),
  harici bağlantı simgesi (YouTube'da aç).
- **Transkript modalı** — başlık, kanal, yayın, dosya yolu, kelime sayısı;
  `Dosyayı aç` ve `Klasörde göster` düğmeleri; Markdown içeriği (başlıklar,
  madde listeleri, paragraflar, kalın zaman damgaları) kaydırılabilir gövdede
  yeniden çizilir. `Esc` ya da kart dışına tıklama kapatır.
- **Boş / az kayıt** — kitaplık boşsa kök yolunu gösteren davetkâr boş durum
  kartı; arama/filtre sonucu boşsa ayrı bir bilgi kartı; sağ üstte `Yenile`
  düğmesi ve özet istatistikler; listenin altında kayıt sayısı yazan alt bilgi.

### 5. Ayarlar

İki kolonlu düzen: solda **Dil**, **Görünüm**, **Kütüphane** ve **Dene
kanalları**, sağda **Yalnızca eğitim amaçlıdır** bildirimi, **Transkript ve
indirme**, **Üyelikler** ile **Araçlar**.

- **Yalnızca eğitim amaçlıdır** — uygulamanın yalnızca eğitim, araştırma ve
  kişisel öğrenme amacıyla geliştirildiğini, hiçbir medya içeriği
  barındırmadığını/dağıtmadığını, telif koruması, DRM ya da erişim
  kısıtlarını aşmadığını ve indirilen içerikler için telif hakları ile YouTube
  Hizmet Şartları'na uyumun kullanıcı sorumluluğunda olduğunu bildiren kart.
  Metin arayüz diline göre Türkçe ya da İngilizce gösterilir; ayrıntılar için
  [DISCLAIMER.md](DISCLAIMER.md).
- **Üyelikler** — abone olunan kanalların ayrı bir kart altında yönetimi
  (CRUD): üstteki hap girdiyle kanal adı / `@handle` / bağlantı yazılıp `Ekle`
  ile aranır ve eklenir (zaten üyeyse uyarı verilir); `Üyeliklerde ara…`
  kutusu başlık, handle, açıklama ve anahtar kelimelerde Türkçe karakter ve
  büyük/küçük harf duyarsız canlı süzme yapar; her satırdaki `Düzenle`
  görünen adı ve `@handle`'ı satır içinde düzenlemeye, `Çıkar` üyelikten
  çıkarmaya izin verir. Liste kendi kaydırma alanında gösterilir (en çok 324
  piksel yüksekliğinde, taşma yok); değişiklikler anında
  `subscriptions.json`'a yazılır, toast ile bildirilir ve Kolaj tazelenir.

- **Dil** — arayüz dili (`Türkçe` / `English`). Seçim anında tüm arayüz yeniden
  çizilir, `settings.json`'a `"lang"` olarak yazılır ve toast ile bildirilir.
  Sekmeler, düğmeler, ipuçları, boş/hata durumları, göreli tarihler
  (`2 hafta önce` → `2 weeks ago`), ay adları ve YouTube istatistikleri
  (`21,5 Mn abone` → `21.5M subscribers`) çevrilir; kaydedilen transkript
  Markdown'ının üstveri anahtarları dosya biçimi uyumluluğu için Türkçe kalır,
  görüntülenirken çevrilir.
- **Görünüm** — `Koyu / Açık` tema segmenti ve **8 vurgu paleti** ızgarası.
  Her hücrede degrade şerit, üç renk noktası, palet adı ve kısa açıklama
  bulunur; seçili hücre vurgu çerçevesi ve onay işaretiyle işaretlenir.
  Değişiklik anında uygulanır ve `settings.json`'a yazılır.
- **Kütüphane** — geçerli ana dizin yolu, `Klasör seç…` (klasör seçici modalı),
  `Dizini aç`, istatistikler (`N kanal · N transkript · N video · boyut`) ve
  dizin yapısını özetleyen açıklama. Klasör seçici modalında:
  yol girdisi (`Git`), `Üst dizin` (çizilen yukarı ok simgesiyle),
  `Ev / Masaüstü / Belgeler / İndirilenler` kısayolları, alt klasör listesi ve
  `İptal` / `Bu klasörü seç` düğmeleri vardır. Yazılan yolda bulunmayan bir klasör adı girilirse seçim anında
  oluşturulur (ebeveyni varsa).
- **Dene kanalları** — boş sekmelerdeki “Dene:” çiplerini besleyen liste.
  En az 3, en çok 6 satır; her satır bir hap girdidir (`Kanal adı, @handle ya
  da bağlantı…`). Başlık sağındaki `+ Kanal ekle` yeni satır ekler; 3'ten fazla
  satırda her satırın sağında `×` silme düğmesi çıkar. Değişiklikler anında
  `settings.json`'a yazılır; boş bırakılan satırlar çiplerde gizlenir.
  `Varsayılana dön` listeyi fabrika değerlerine (`@TED`, `@TEDEd`)
  döndürür.
- **Transkript ve indirme** — `Altyazı dili` (`Otomatik`, `Türkçe`, `İngilizce`;
  tercih edilen dil yoksa sırayla diğerine düşülür), zaman damgaları anahtarı
  (Markdown dosyasındaki `[mm:ss]` damgaları), video indirme kalitesi
  (`1080p`, `720p`, `En iyi`).
- **Araçlar** — `yt-dlp` ve `ffmpeg` hazır/bulunamadı durumu, sürüm/notlar,
  sınırlama notu (transkript özgün/elle altyazıdan alınır; otomatik çeviri
  altyazıları YouTube tarafından engellendiği için kullanılmaz), ayar dosyası
  yolu ve `Varsayılana dön` (kök dizini korur).

## Gereksinimler

| Gereksinim | Not |
|---|---|
| Rust (edition 2024) | **1.95+** (rustup önerilir; `eframe 0.38`/`egui 0.38` MSRV'i 1.95'tir). Geliştirme ortamı: Rust 1.100.1 |
| Derleme bağımlılıkları (Linux) | `libx11-dev`, `libxkbcommon-dev`, `libgl1-mesa-dev` (Debian/Ubuntu adları; `x11` + `glow` için) |
| `curl` | HTTPS istekleri `curl` alt süreciyle yapılır (TLS için harici crate yok) |
| `yt-dlp` | Transkript çıkarma ve video indirme için zorunlu (`/usr/bin/yt-dlp` önerilir) |
| `ffmpeg` | Video indirmede ses+görüntü birleştirme için (indirme kullanılacaksa) |
| `xdg-open` | Karta veya düğmelere basınca tarayıcıyı/dosya yöneticisini açar |
| X11 + OpenGL (glow) | `eframe` `x11` + `glow` özellikleriyle derlenir |
| Open Sans (opsiyonel) | `~/.fonts/OpenSans-*.ttf` veya `/usr/share/fonts/TTF/OpenSans-*.ttf` varsa kullanılır; yoksa `egui` gömülü yazı tipine düşer |

`yt-dlp` ve `ffmpeg` yoksa uygulama açılır; Ayarlar → Araçlar eksikleri
bildirir, transkript/indirme işlemleri açıklayıcı hata verir.

## Kurulum

### Hazır ikili (Linux x86_64 / aarch64)

En son sürümü indirip kuran betik:

```bash
curl -fsSL https://raw.githubusercontent.com/ustuntas/SpARK/main/scripts/install.sh | bash
```

Betik, mimariye uygun `spark-<sürüm>-<hedef>.tar.gz` paketini
[Releases](https://github.com/ustuntas/SpARK/releases) sayfasından indirir, SHA256
özetini doğrular ve şunları kurar:

| Kurulan dosya | Konum (varsayılan `--prefix ~/.local`) |
|---|---|
| İkili | `~/.local/bin/spark` |
| Masaüstü kısayolu | `~/.local/share/applications/spark.desktop` |
| Simge | `~/.local/share/icons/hicolor/scalable/apps/spark.svg` |

Seçenekler: `--version v0.2.0` (belirli sürüm), `--prefix /usr/local` (başka
önek), `--repo sahip/ad`, `--dry-run` (indirmeden planı göster). Ortam
değişkenleri: `SPARK_PREFIX`, `SPARK_VERSION`, `SPARK_REPO`.

Paketleri elle de indirebilirsiniz: Releases sayfasındaki
`spark-<sürüm>-x86_64-unknown-linux-gnu.tar.gz` ve
`spark-<sürüm>-aarch64-unknown-linux-gnu.tar.gz` dosyaları (yanlarında `.sha256`).
Sürüm paketleri Ubuntu 22.04 (glibc 2.35+) ortamında derlenir ve Releases
sayfasına eklenir; `x86_64` ve `aarch64` Linux için hazırdır (yerel derleme,
derlendiği sistemin glibc sürümüne bağlıdır). Masaüstü kısayolu olmadan doğrudan
çalıştırmak için:

```bash
mkdir -p /tmp/spark && tar -C /tmp/spark -xzf spark-<sürüm>-x86_64-unknown-linux-gnu.tar.gz
/tmp/spark/spark-<sürüm>-x86_64-unknown-linux-gnu/spark
```

### Kaynaktan derleme

```bash
git clone https://github.com/ustuntas/SpARK.git
cd SpARK

# Çevrimiçi (crates.io'dan indirir):
cargo build --release

# Çevrimdışı (crates önbellekte varsa):
cargo build --offline          # debug: ~1–5 sn artımlı derleme

# Testler:
cargo test                     # 48 test
```

Çalıştırma:

```bash
./target/debug/spark            # veya ./target/release/spark
```

> `[profile.dev]` içinde `opt-level = 1`, bağımlılıklar için `opt-level = 2`
> tanımlıdır; debug derlemede bile arayüz akıcıdır. Release profili (`LTO`,
> `strip`, `panic = "abort"`) küçük ve hızlı bir ikili üretir.

Paket üretmek için: `./scripts/package-release.sh` (`dist/…tar.gz` + `.sha256`).

## Kullanım

### Alternatifler

1. **Alternatifler** sekmesindeki büyük arama çubuğuna kanal adı, `@handle`
   ya da kanal bağlantısı yazın; **Enter**'a basın ya da **Ara**'ya tıklayın.
2. Sonuçlar gelene kadar iskelet düzen ve aşama metni görünür.
3. Listede **filtre kutusu** (`Listede filtrele…`), **Benzerlik / Abone**
   sıralaması ve kartlar bulunur. **Karta tıklamak** tarayıcı açmaz: o kanal
   kaynak olur ve kendi alternatifleri aranır; arama kutusu kanalın
   `@handle`'ını (yoksa kanal bağlantısını) gösterir. Kanala tarayıcıdan
   gitmek için kaynak panelindeki `Kanalı YouTube'da aç` düğmesini kullanın.
4. Başka bir alternatife tıklayıp zinciri derinleştirebilirsiniz; üst şeritteki
   **← Geri** düğmesi önceki kanalın sonuçlarına döner (elle yeni bir arama
   yapmak geçmişi sıfırlar).
5. Hata olursa **Tekrar dene** son sorguyu yeniden dener.
6. Kaynak kanal panelindeki **Üye ol** düğmesi ya da kartların sağ altındaki
   küçük **Üye ol** hapıyla kanala üye olabilirsiniz (`Üyesin` → tıklayınca
   üyelikten çıkılır). Bu düğme karta tıklamadan bağımsızdır; üyeliği
   değiştirir, gezinmeyi başlatmaz.

### Kolaj (üyelikler)

1. **Kolaj** sekmesine geçin; üyeliğiniz yoksa boş durumdaki **Dene:** çipleri
   ya da üstteki kutuya kanal adı / `@handle` / bağlantı yazıp **Enter** ile
   üye olun.
2. Her kanal için son 10 video bento kolajı yüklenir; transkripti olan geniş
   döşemeler alıntı kartına dönüşür, diğerlerinde **Transkript** /
   **Transkript çıkar** hapı bulunur. Hero'ya ya da alıntı döşemesine tıklamak
   transkripti modalda açar; görsel döşemeye tıklamak videoyu YouTube'da açar.
3. `Üyelikten çık` kanalı kolajdan kaldırır; `Yenile` tüm kolajı tazeler.

### Videolar

1. **Videolar** sekmesine geçin; arama kutusuna kanalı yazıp **Enter**'a basın.
2. Segmentlerle tarih aralığını (`1 Gün` … `Tümü`), sağdaki segmentle sıralamayı
   (`Yeni / Eski / İzlenme / Süre`) değiştirin; arama kutusuna başlık/konu
   yazarak listeyi daraltın.
3. Bir kartta:
   - **Transkript çıkar / Transkripti aç** — altyazı indirilir, Türkçe
     üstverili Markdown yazılır ve modalda gösterilir. İşlem sırasında düğme
     durum metni gösterir; hata olursa toast/hata metni çıkar.
   - **İndir** (aşağı ok simgesi) — video seçilen kalitede `<Kanal>/videolar/`
     altına `Başlık [videoId].mp4` olarak indirilir; ilerleme yüzdesi kartın
     birincil düğmesinde akar, bitince toast çıkar ve kartta “Video indirildi”
     rozeti belirir.
   - **Küçük resim / başlık / harici bağlantı simgesi** — YouTube'da açar.
4. Listenin altındaki **Daha fazla yükle** bir sonraki 30 videoyu ekler.

### Kütüphane

1. **Kütüphane** sekmesine geçin; kayıtlı transkript ve videolar kart olarak
   listelenir. `Ctrl+L` / `Ctrl+K` arama kutusunu odaklar.
2. Gün segmenti ve `Yeni / Eski` sıralamasıyla daraltın; arama kutusu başlık,
   kanal, handle, tarih etiketi ve konu etiketlerinde arar.
3. `Aç` transkripti modalda açar; `Videoyu aç` indirilen videoyu oynatıcıda
   açar; klasör simgesi kaydın klasörünü dosya yöneticisinde gösterir.

### Klavye kısayolları

| Kısayol | İşlev |
|---|---|
| `Enter` | Odaklanılan arama kutusundaki sorguyu başlatır / klasör seçicide yolu açar |
| `Ctrl+L` / `Ctrl+K` | Etkin sekmenin arama kutusuna odaklanır (Alternatifler, Videolar, Kolaj, Kütüphane, Ayarlar klasör seçici) |
| `Esc` | Açık modalı / klasör seçiciyi kapatır |
| `Alt+F4` (pencere yöneticisi) | Pencereyi kapatır |

### Pencere

- Çerçevesiz (decorations kapalı) ve opaktır; başlık çubuğu uygulama içinde
  çizilir. Başlık çubuğunun orta kısmından **sürükleyerek** pencereyi
  taşıyabilir, **çift tıklayarak** büyütebilir/küçültebilirsiniz.
- Sağ üstteki düğmeler: simge durumuna küçült, büyüt/geri yükle, kapat.
- Kenar ve köşelerden (5 px şerit, 12 px köşe) **sürükleyerek** yeniden
  boyutlandırabilirsiniz; imleç yönü gösterir.
- En küçük pencere boyutu `1000×680`, açılış boyutu `1220×840`'tır.

## Komut satırı

```bash
./target/debug/spark --help
./target/debug/spark --probe veritasium              # alternatif kanallar (v1)
./target/debug/spark --videos @evrimagaci            # kanalın videoları (son 60)
SPARK_SAVE_INDEX=1 ./target/debug/spark --videos veritasium   # + kitaplik.json güncelle
./target/debug/spark --transcript A_5xGnBny0k
./target/debug/spark --transcript "https://www.youtube.com/watch?v=A_5xGnBny0k"
SPARK_DEBUG=1 ./target/debug/spark --probe mkbhd     # aday puanlama dökümü
```

- `--probe <kanal>` — arayüzü açmadan alternatif keşfi veri hattını çalıştırır;
  kaynak kanal bilgileri, konu etiketleri, üretilen sorgular, taranan video,
  süre ve alternatifleri yazdırır. `SPARK_DEBUG=1` aday puanlama dökümünü ekler.
- `--videos <kanal>` — kanalı çözer, videoları (RSS'ten kesin tarihlerle ve
  devam jetonuyla ilk 30) listeler: sıra, tarih, göreli tarih, süre, başlık ve
  video kimliği. `SPARK_SAVE_INDEX=1` ise kanal dizinini oluşturur/günceller
  (Ayarlar'daki kök dizin altında `<Kanal>/kitaplik.json`).
- `--transcript <video>` — video kimliği ya da URL alır; üstveriyi ve
  transkripti çıkarır, Ayarlar'daki dil tercihine göre altyazıyı seçer,
  Markdown dosyasını `<kök>/<Kanal>/transkriptler/` altına kaydeder ve
  `kitaplik.json`'ı günceller.

Hatalar `HATA: …` biçiminde stderr'e yazılır ve süreç sıfırdan farklı bir
çıkış koduyla sonlanır.

## Kütüphane dizin yapısı

Kök dizin Ayarlar'daki **Kütüphane** kartından seçilir (varsayılan
`$HOME/SpARK-Kütüphanesi`). Her kanal bu kök altında kendi adıyla (sanitize
edilmiş: `/ \ : * ? " < > |` ve kontrol karakterleri `_` olur; boşluklar
korunur) bir klasör açar ve tüm kayıtlar oraya yazılır:

```
<kök>/
└── Veritasium/
    ├── kitaplik.json                              # kanal + video dizini
    ├── transkriptler/
    │   └── 2026-12-07_stealth-is-so-much-weirder-than-i-thought_A_5xGnBny0k.md
    └── videolar/
        └── We're trying something new... [ONAuUyml0yI].mp4
```

- **Transkript dosya adı:** `<YYYY-MM-DD>_<slug>_<videoId>.md` — tarih videonun
  yayın günüdür (yoksa kaydedilme günü), `slug` başlığın Türkçe ASCII
  katlanmış hâlidir.
- **Video dosya adı:** yt-dlp çıktısı `Başlık [videoId].mp4` (başlıktaki
  geçersiz karakterleri yt-dlp temizler).
- **`kitaplik.json`** — kanal üstverisi (`channel_title`, `channel_handle`,
  `channel_id`, `channel_url`, `avatar_url`, `topics`, `updated_at`) ve
  `videos` dizisi (`id`, `title`, `thumb_url`, `duration`, `views`,
  `views_text`, `published`, `published_label`, `topics`,
  `transcript`: `transkriptler/<dosya>`, `video`: `videolar/<dosya>`,
  `saved_at`). Yollar kanal klasörüne göredir. Video listesi yüklemeleri de bu
  dizini günceller; transkript/indirme kayıtları ilgili alanları doldurur.

### Transkript Markdown biçimi

Başlık ve üstveri **Türkçe**dir; transkript metni videonun özgün dilindeki
altyazıdan (elle eklenmiş ya da otomatik) olduğu gibi alınır — çeviri yapılmaz
(bkz. Bilinen sınırlamalar). Örnek:

```markdown
# Stealth is so much weirder than I thought...

- **Kanal:** Veritasium (@veritasium)
- **Yayın:** 7 Ara 2026
- **Süre:** 37:28
- **Görüntülenme:** 10 Mn görüntüleme
- **Bağlantı:** https://www.youtube.com/watch?v=A_5xGnBny0k
- **Altyazı dili:** İngilizce (elle eklendi)
- **Konular:** science videos, science, science education, …
- **Kaydedilme:** 24 Ara 2026 17:25

---

## Transkript

**00:00** — … ilk paragraf …

**00:20** — … ikinci paragraf …
```

Paragraflar ~420 karakterlik bloklara bölünür; her blok `**mm:ss** — ` zaman
damgasıyla başlar (Ayarlar'da kapatılabilir; kapalıysa damgasız yazılır).

## Ayarlar

Kalıcı ayarlar `$XDG_CONFIG_HOME/spark/settings.json` (yoksa
`~/.config/spark/settings.json`) dosyasında tutulur; her değişiklik anında
kaydedilir. Örnek:

```json
{
  "root_dir": "/home/kullanici/SpARK-Kütüphanesi",
  "theme": "dark",
  "palette": "spark",
  "lang": "tr",
  "transcript_pref": "auto",
  "timestamps": true,
  "download_quality": "1080",
  "samples": ["@TED", "@TEDEd"]
}
```

| Alan | Değerler | Varsayılan |
|---|---|---|
| `root_dir` | mutlak yol veya `~` ile başlayan yol | `$HOME/SpARK-Kütüphanesi` |
| `theme` | `"dark"`, `"light"` | `"dark"` |
| `palette` | `PALETTES` kimlikleri (aşağıya bakın) | `"spark"` |
| `lang` | `"tr"`, `"en"` (arayüz dili) | `"tr"` |
| `transcript_pref` | `"auto"`, `"tr"`, `"en"` | `"auto"` |
| `timestamps` | `true` / `false` | `true` |
| `download_quality` | `"1080"`, `"720"`, `"best"` | `"1080"` |
| `samples` | en çok 6 kanal girdisi (ad, `@handle` ya da bağlantı); boşlar atılır, tekrarlar (büyük/küçük harf duyarsız) ve kırpılmış boşluklar temizlenir; alan yoksa varsayılan 2 kanal (`@TED`, `@TEDEd`), boş dizi ise çip yok | `["@TED", "@TEDEd"]` |

Bilinmeyen ya da bozuk alanlar varsayılana düşer; dosya yoksa tümüyle
varsayılanlar kullanılır (`Settings::load` → `Settings::from_value`).

### Üyelikler (`subscriptions.json`)

Üyelikler ayarlardan ayrı, `~/.config/spark/subscriptions.json` dosyasında
saklanır:

```json
{
  "version": 1,
  "channels": [
    {
      "added_at": 1798125386,
      "id": "UCHnyfMqiRRG1u-2MsSQLbXA",
      "title": "Veritasium",
      "handle": "@veritasium",
      "url": "https://www.youtube.com/channel/UCHnyfMqiRRG1u-2MsSQLbXA",
      "description": "…",
      "subs_text": "21,5 Mn abone",
      "subs": 21500000,
      "videos_text": "…",
      "avatar_url": "…",
      "keywords": ["science", "…"],
      "full_info": true
    }
  ]
}
```
- Kanal kimliği `id` → `handle` → `title` önceliğiyle belirlenir
  (`subscriptions::channel_key`); aynı kanalın iki kez eklenmesi engellenir.
- Eski/yedek biçimler de okunur: kayıt düz kanal nesnesi olabilir ya da
  `{"channel": {...}}` sarmalayıcısı içerebilir; tekrarlı kayıtlar atlanır.
- Dosya bozuksa/okunamazsa boş liste döner; üyelik değişiklikleri anında
  diske yazılır (`subscriptions::save`, pretty JSON).
- Üyelikler `Ayarlar → Üyelikler` kartından da yönetilir: listeleme, canlı
  arama (`subscriptions::filter`), ekleme, satır içi düzenleme
  (`subscriptions::update`) ve çıkarma. Kart yalnızca `AppMsg` olayları
  üretir; tek doğruluk kaynağı `AppState::subs` olarak kalır.

### Tema ve vurgu paletleri

Tema iki kip (koyu / açık) ve sekiz vurgu paletinden oluşur. Palet değişimi
arayüzdeki tüm vurgu, degrade, rozet, odak, seçim, hover ve kaydırma çubuğu
renklerini anında günceller (`theme::set_theme` → `Palette::from_mode` →
`apply_visuals`). Koyu tema lacivert zeminli, açık tema yumuşak beyaz-gri
zeminlidir; her iki kipte de aynı palet kimlikleri kullanılabilir.

| Kimlik | Ad | Açıklama | Vurgu |
|---|---|---|---|
| `spark` | Spark | Kırmızı & turuncu | `#FF2D55` |
| `ocean` | Okyanus | Mavi & turkuaz | `#2E7DFF` |
| `emerald` | Zümrüt | Yeşil & lime | `#12B981` |
| `sunset` | Gün Batımı | Turuncu & pembe | `#FF6B35` |
| `violet` | Mürdüm | Mor & orkide | `#8B5CFF` |
| `rose` | Gül | Pembe & fuşya | `#F43F8E` |
| `amber` | Altın | Amber & sarı | `#F59E0B` |
| `mint` | Nane | Su yeşili & camgöbeği | `#06B6D4` |

## Mimari

```
src/
├── main.rs         Giriş noktası: GUI (run_gui), --probe, --videos, --transcript, --help
├── app.rs          Uygulama kabuğu: SpARKApp, sekme çubuğu (Tab), başlık çubuğu,
│                   yeniden boyut tutamaçları, toast, outbox (OpenUrl/Toast/ApplyTheme),
│                   Alternatifler sekmesinin tüm akışı (Idle/Loading/Error/Ready),
│                   alternatiften alternatife gezinme (drill_into/go_back,
│                   NavEntry geçmişi, ← Geri düğmesi)
├── page_collage.rs Kolaj sekmesi: üyeliklerin son 10 videosunu bento ızgarasında
│                   (SLOTS, hero/geniş/küçük döşemeler) gösterir; alıntı döşemeleri
│                   (excerpt_from_md), Transkript / Transkript çıkar hapı, arka
│                   planda yt-dlp ile transkript çıkarma işi, kanal ekleme kutusu,
│                   Dene çipleri, Üyelikten çık, Yenile, transkript/mesaj modalları
├── page_videos.rs  Videolar sekmesi: kanal arama, gün/sıralama/arama filtreleri,
│                   devam jetonuyla "Daha fazla yükle", transkript çıkarma, video
│                   indirme, kart çizimi, transkript modalı
├── page_library.rs Kütüphane sekmesi: tarama, arama/sıralama/gün filtresi, kartlar,
│                   Markdown transkript modalı, boş durumlar
├── page_settings.rs Ayarlar sekmesi: iki kolon, tema/palet ızgarası, klasör seçici
│                   modalı (DirBrowser), Dene kanalları kartı (ui_samples),
│                   araç durumu (yt-dlp/ffmpeg), toggle/segmented
├── widgets.rs      Ortak çizim ve etkileşim yardımcıları: pill_input, segmented,
│                   modal (backdrop+body Area, TSTransform ile kart-yerel gövde),
│                   g_wrap*/elide, flow_place, draw_flow_chips, PillIcon/PillOpts,
│                   AppMsg (OpenUrl, Toast, ApplyTheme, SaveSettings,
│                   ToggleSubscription, AddSubscription), birleşik buton sistemi
│                   (button_core, ButtonKind, ButtonIcon, icon_text_button,
│                   link_button, chip_button, sub_button, segmented),
│                   ikon çizimleri (paint_spark, paint_video_icon, paint_collage_icon,
│                   paint_book_icon, paint_gear_icon, paint_check, paint_arrow_left/
│                   right/up — font glifine bağlı olmayan ok simgeleri…)
├── theme.rs        Renk paleti (Palette, PALETTES, pal(), WHITE), koyu/açık kip,
│                   set_theme/apply_visuals, font kurulumu (Open Sans), çizim
│                   yardımcıları (paint_background, paint_glow, gradient_pill,
│                   paint_spinner, paint_avatar, pill, lerp_color, with_alpha…)
├── settings.rs     Kalıcı ayarlar: ThemeMode, TranscriptPref, DownloadQuality,
│                   Settings (load/from_value/save JSON; samples + DEFAULT_SAMPLES +
│                   MAX_SAMPLES), root_path, expand_tilde, default_root,
│                   settings_path, ensure_dir
├── subscriptions.rs Üyelik kalıcılığı: Subscription { channel, added_at },
│                   channel_key, contains, add, remove, load, save
│                   (~/.config/spark/subscriptions.json)
├── library.rs      Kütüphane katmanı: dizin adları (sanitize_dir_name, slugify,
│                   channel_dir/transcripts_dir/videos_dir/index_path), ChannelIndex/
│                   VideoRecord (kitaplik.json), upsert_channel_index,
│                   save_transcript (Türkçe Markdown + dizin güncelleme),
│                   scan_library, library_stats, read_transcript, open_path,
│                   reveal_in_file_manager, human_bytes
├── i18n.rs         Arayüz dili: Lang {Tr, En}, set_lang/lang/is_en, tr() çeviri
│                   tablosu (~300 çift), tf! makrosu ({} doldurma), count()
│                   (İngilizce tekil/çoğul), relative/localize_meta/localize_stat
├── videos.rs       Video/transkript/indirme katmanı: fetch_channel_videos,
│                   fetch_more_videos (continuation), fetch_video_meta, fetch_transcript
│                   (yt-dlp --list-subs / --write-subs / --write-auto-subs, json3/vtt),
│                   download_video (yt-dlp + ffmpeg, kalite), yt_dlp_version,
│                   parse_views, Transcript::blocks/plain_text
├── youtube.rs      Alternatif keşfi veri katmanı: resolve_channel, find_alternatives,
│                   followup_query (alternatifin kendi alternatifleri için sorgu),
│                   extract_initial_data, RSS, ilgili kanallar, puanlama, paralel_map
├── date.rs         Tarih/süre yardımcıları: ISO 8601 ayrıştırma (ofsetler dahil),
│                   ymd_local, format_date_tr, format_datetime_tr, format_duration,
│                   unix_now, iso_from_unix
├── text.rs         Türkçe ASCII katlama (fold_tr), tokenleştirme, durak/marka
│                   kelimeleri, TR↔EN çeviri çiftleri, konu eşleştirme
├── images.rs       Görsel yükleyici: avatar (176×176), thumb (320×180),
│                   thumb_big (640×360; hero/geniş kolaj döşemeleri), 4 işçi thread,
│                   mpsc, bellek içi önbellek
└── http.rs         curl tabanlı get_bytes / get_text / post_json
```

### Veri hattı (`youtube::find_alternatives`)

1. **Kanalı çöz** (`resolve_channel`) — girdi bir URL ise doğrudan kanal
   sayfası; değilse kanal araması (`?sp=EgIQAg%3D%3D`) ve `@handle`/ad
   eşleştirmesi.
2. **Kanal sayfası** — `ytInitialData` JSON'u iki olası biçimden çıkarılır
   (`<script id="yt-initial-data">` ya da `var ytInitialData = {...};`),
   başlık, handle, abone/video sayısı, açıklama, avatar ve anahtar kelimeler
   ayrıştırılır.
3. **RSS akışı** — kanalın son videoları alınır; ilk 4 popüler video izleme
   sayfasından `lockupViewModel` içindeki ilgili kanallar çıkarılır (paralel).
4. **Konu bazlı arama** — kanalın konu etiketleri ve açıklama kelimelerinden
   üretilen sorgularla (TR↔EN çeviri çiftleriyle) kanal araması.
5. **Zenginleştirme** — yalnızca ilgili videolardan gelen adayların kanal
   sayfaları 12 işçiyle (en fazla 24 aday) çekilir.
6. **Puanlama** — `skor = 0.58 × konu_örtüşmesi + 0.24 × min(ilişkili, 3)/3 +
   0.18 × popülerlik`; aynı kanal adı, marka kanalları vb. elenir. İlk 16 aday
   sonuç listesine alınır; eksik profilleri 8 işçiyle tamamlanır.
7. **Eşleşme yüzdesi** — `50 + skor × 58`, 55–97 aralığına kırpılır
   (`match_pct`). *Sezgisel bir puandır, YouTube'un resmî bir ölçüsü değildir.*

### Video listesi (`videos::fetch_channel_videos` → `fetch_more_videos`)

1. Kanalın `/channel/<id>/videos` sayfası çekilir; `ytInitialData` içindeki
   `richGridRenderer` öğelerinden `lockupViewModel` kayıtları (video kimliği,
   başlık, süre, görüntülenme, yayın metni) çıkarılır.
2. Sayfadaki **devam jetonu** (`continuationItemRenderer` → `token`) ile
   `https://www.youtube.com/youtubei/v1/browse?key=…` uç noktasına POST
   yapılarak sonraki 30'arlı sayfalar alınır.
3. Kanalın RSS akışı (`feeds/videos.xml?channel_id=…`) son videolar için
   **kesin tarihi** verir; listedeki videolarla `videoId` üzerinden eşleştirilip
   `published` doldurulur. Tarihi RSS'te olmayan eski videolarda göreli metin
   ve yaklaşık (`exact_date = false`) tarih kullanılır.
4. Konu etiketleri (konu çipleri) kanalın anahtar kelimelerinden alınır;
   `Daha fazla yükle` aynı devam akışını kullanarak listeye 30 video daha ekler
   ve bir sonraki jetonu saklar.

### Transkript (`videos::fetch_transcript`)

- `yt-dlp --extractor-args youtube:player_client=android_vr --list-subs <id>`
  ile altyazı listesi alınır; tercih (`auto` / `tr` / `en`) sırasıyla mevcut
  diller aranır. **Elle eklenmiş** altyazı otomatik olandan önce tercih edilir.
- Seçilen dil `--sub-langs <kod> --write-subs --write-auto-subs --sub-format
  json3/vtt` ile geçici dizine indirilir; `json3` (olay tabanlı) ya da VTT
  ayrıştırılıp `Transcript { segments, lang_label, auto, … }` oluşturulur.
- `library::save_transcript` Türkçe başlıklı Markdown'ı yazar ve
  `kitaplik.json`'ı günceller.
- **Otomatik çeviri** (`tlang` parametresi) YouTube tarafında 429 döndüğünden
  kullanılmaz; yalnızca videonun özgün/elle altyazısı alınır.

### Video indirme (`videos::download_video`)

- `yt-dlp -f <kalite> --merge-output-format mp4 --newline -o <çıktı> <url>`
  (varsayılan istemci ile; `android_vr` istemcisi indirmede kullanılmaz).
  Kalite komutları: `1080p → bv*[height<=1080]+ba/b[height<=1080]/b`,
  `720p → bv*[height<=720]+ba/b[height<=720]/b`, `En iyi → bv*+ba/b`.
- Çıktı `<kök>/<Kanal>/videolar/` altına `Başlık [videoId].mp4` olarak yazılır;
  ilerleme yüzdesi arka plandan arayüze `--newline` satırlarıyla akar.
  `ffmpeg` yoksa ya da birleştirme başarısızsa açıklayıcı hata döner.

### Arayüz teknik notları

- `eframe`/`egui` 0.38, `App::ui(&mut self, ui, frame)`; tüm çizim özel
  `Painter` çağrılarıyla yapılır, etkileşimler `ui.interact` / `Sense::click()`
  ve `allocate_exact_size` dönüş dikdörtgenleriyle yönetilir.
- **Dil (i18n):** kaynak metinler Türkçe yazılır; arayüz `i18n::tr("…")` ile
  etkin dile çevirir, biçimli metinler `tf!("… {} …", arg)` makrosuyla,
  sayı+ad birleşimleri `i18n::count(n, "kanal", "channel", "channels")` ile
  kurulur. Etkin dil `i18n::set_lang` (global `RwLock<Lang>`) ile değişir;
  `App::new` ve `AppMsg::ApplyTheme` ayarlardan yükler. Karşılığı olmayan
  anahtar Türkçe kalır.
- **Modal katmanı:** `widgets::modal(ctx, id, full, card, body)` bir backdrop
  `Area` (tam ekran, tıklamayı yutan koyu örtü) ve bir body `Area` açar.
  Body içindeki `Ui` karta göre `(0,0)`–`card.size()` yerel koordinatlarla
  çalışır; `ctx.set_transform_layer(layer, TSTransform::from_translation(card.min))`
  ile hem çizim hem tıklama ötelenir. Kart dışına tıklama ya da `Esc` kapatır.
  Açılış karesinde dış-tıklama sayılmaması için sayfa başına `modal_guard`
  bayrağı ilk karede tüketilir.
- **Sekmeler:** `app::Tab::{Alternatives, Videos, Collage, Library, Settings}`;
  sekme çubuğu 44 mantıksal piksel yüksekliğinde, aktif sekme vurgu dolgulu
  hap + alt çizgiyle işaretlenir. `Library` sekmesine geçerken `mark_dirty()`
  ile dizin yeniden taranır; `Collage` sekmesine geçerken `collage.on_enter()`
  transkript eşlemesini tazeler.
- **Outbox:** Sayfalar `Vec<AppMsg>` döndürür (`OpenUrl`, `Toast`,
  `ApplyTheme`, `SaveSettings`, `ToggleSubscription`, `AddSubscription`);
  `app::ui` bu mesajları işler (tarayıcı açma, toast gösterme, tema uygulama +
  `settings.save()`, ayar kaydetme, üyelik ekleme/çıkarma + `subscriptions.save()`).
- **Kolaj döşemeleri:** 4 sütunlu ızgarada `SLOTS` sabiti hücreleri
  `(sütun, satır, genişlik, yükseklik)` birimleriyle tanımlar; ölçüler
  `collage_metrics(card_w)` ile kart genişliğinden türetilir (pencereyle
  ölçeklenir). Görseller `draw_cover_image` ile kırpılır; transkript varsa
  geniş döşeme tipografik alıntı kartına dönüşür (`excerpt_from_md`),
  döşeme eylemleri `ColAction` listesiyle toplanıp `show()` sonunda işlenir.
- **Arka plan işleri:** Kolajda kanal videoları `FetchMsg` kanalıyla (her
  kanal için ayrı thread, `fetch_channel_videos` + `upsert_channel_index`),
  transkript çıkarma tek iş sırasıyla `JobMsg` kanalıyla yürütülür; kanal
  çözümleme `resolve_rx` ile asenkron yapılır.

## Bilinen sınırlamalar

- **Otomatik çeviri yoktur.** Transkript dosyasının başlığı/üstverisi
  Türkçedir, ancak altyazı metni videonun özgün dilindedir (elle eklenmiş ya
  da otomatik altyazı). YouTube'un çeviri altyazıları (`tlang`) 429 döndürdüğü
  için tercih edilmez; Türkçe altyazısı olmayan videolarda İngilizce/özgün
  altyazı kaydedilir.
- **Göreli tarihler yaklaşıktır.** RSS'te bulunamayan eski videolarda yayın
  tarihi “≈ 2 ay önce” gibi göreli metinden türetilir; gün filtresi bu
  yaklaşık zamana göre çalışır. RSS'ten gelen tarihler kesindir.
- **`yt-dlp` ve `ffmpeg` zorunludur** (transkript/indirme için). İkisi de
  harici çağrılır; yt-dlp sürümü YouTube değişiklikleriyle uyumlu olmalıdır
  (geliştirme: 2026.12.12). Transkript/indirme sırasında oluşan hatalar
  arayüzde açıklayıcı mesajla bildirilir; otomatik yeniden deneme yoktur.
- **Video indirme** diskte yer kaplar; kütüphane yeniden taranırken dosya
  varlığı denetlenir. İndirme sırasında uygulama kapatılırsa yarım dosyalar
  `.part` olarak kalabilir; otomatik temizlik yoktur.
- **Kütüphane taraması senkrondur** (sekme açılırken/yenilenirken tüm
  `kitaplik.json` dosyaları okunur); çok büyük arşivlerde sekmeye geçiş bir
  miktar gecikebilir.
- **Eşleşme yüzdesi sezgiseldir** (konu örtüşmesi + ilgili video sayısı +
  popülerlik); kaynak kanalın etiketleri ve videoları değiştikçe sonuçlar
  değişebilir; YouTube sayfa yapısı değişirse ayrıştırıcıların güncellenmesi
  gerekebilir.
- **Veriler kazınır** (API değil); kotasız ve anahtarsız olmasının karşılığında
  İnternet bağlantısı ve `curl` gerekir. İstekler zaman aşımına (25 sn) tabidir.
- **Yalnızca X11 + OpenGL (`glow`)** hedeflenir; Wayland oturumlarında çalışmaz.
  Pencere çerçevesi uygulama tarafından çizilir (frameless).
- **Arayüz dili Türkçe ve İngilizce** destekler (Ayarlar → Dil). YouTube
  istekleri `Accept-Language: tr-TR` ile yapıldığından kanal/veri metinleri
  Türkçe biçimli gelir; abone/video/görüntülenme istatistikleri İngilizcede
  `i18n::localize_stat` ile çevrilir (“21,5 Mn abone” → “21.5M subscribers”).
  Komut satırı (`--probe`, `--videos`, `--transcript`) çıktıları ve kaydedilen
  transkript Markdown'ının üstveri anahtarları (`**Yayın:**`, `**Altyazı
  dili:**` …) Türkçe kalır; kayıt görüntülenirken değerler çevrilir.
- **Bridge/çeviri sözlüğü sınırlıdır** — çeviri eşleşmesi yalnızca `text.rs`
  içindeki sabit çeviri çiftleriyle (yaygın teknik konu terimleri) sınırlıdır.
- Global kısayol kaydı yoktur; kısayollar yalnızca pencere odaktayken çalışır.
- Pencere simgesi (`.png`/`.desktop`) tanımlı değildir; masaüstünde genel
  uygulama ikonu görünür.
- **OCR yoktur**: metni görüntüden (ör. videoda gömülü altyazı) çıkarma
  yeteneği yoktur; transkript yalnızca altyazı akışından alınır.
- **Kolaj her kanal için son 10 videoyla sınırlıdır** (`TOP_N = 10`); ilk
  açılışta (ve yenilemede) her kanal için ağdan video listesi çekilir, bu
  yüzden ilk yükleme birkaç saniye sürebilir (iskelet + aşama metni gösterilir).
  Tek bir transkript çıkarma işi aynı anda yürür; diğer döşemelerin
  `Transkript çıkar` hapı iş sırası boyunca pasif görünür.
- **Alıntı döşemeleri yalnızca geniş (2×1) yuvalarda** ve transkripti olan
  videolarda oluşur; alıntı, Markdown'ın `## Transkript` bölümünün ilk ~300
  karakterinden kelime sınırına dikkat edilerek kısaltılır.
- **Üyelik durumu uygulama içi bir işarettir** (gerçek YouTube aboneliği
  değildir); kanal bilgileri kanal çözümlemesi sırasında alınan verilerle
  saklanır, ad/handle değişirse kimlik önce `id`, sonra `handle`, en son
  `title` üzerinden eşlenir.
- **Kolaj ilk yüklemede kütüphane dizinini de günceller** (`kitaplik.json`
  üzerinden transkript eşlemesi yapılır); kök dizin sonradan değiştirilirse
  transkript eşlemesi bir sonraki eşitlemede yeni dizinden okunur.

## Geliştirme notları

- Hızlı derleme: `cargo build --offline` (önbellekteki crates ile ~1–5 sn
  artımlı). Uyarısız derleme hedeflenir: 0 uyarı, 0 hata.
- Testler: `cargo test` (48 test) — `date` (takvim dönüşümü, ISO/süre
  ayrıştırma, göreli zaman), `text` (Türkçe katlama, durak kelimeler, TR↔EN
  konu eşleşmesi), `theme` (palet kimlikleri, renk yardımcıları), `library`
  (ad temizleme, yol/dizin, insan-okunur boyut, dizin JSON gidiş-dönüş),
  `videos` (görüntülenme, altyazı listesi, JSON3, VTT, indirme yüzdesi),
  `youtube` (takip sorgusu, kanal URL normalleştirme, anahtar kelimeler,
  avatar küçültme, kompakt sayılar, HTML/JSON ayrıştırma), `settings`
  (varsayılanlar, örnek kanallar, alan ayrıştırma, sınırlama), `subscriptions`
  (ekleme/çıkarma, JSON gidiş-dönüş, anahtar önceliği, handle normalleştirme,
  güncelleme, arama), `page_collage`, `i18n` (çeviri, çoğul, göreli zaman, üstveri/istatistik
  yerelleştirme).
- Kalite kapıları: `cargo fmt --all -- --check`, `cargo clippy --all-targets`,
  `cargo build --locked`, `cargo test --locked`, `RUSTDOCFLAGS="-D warnings"
  cargo doc --no-deps` — her değişiklikte yerelde çalıştırılır.
- Sürüm ve dağıtım: `Cargo.toml` sürümü + `CHANGELOG.md` güncellenir; `v*`
  etiketi gönderilir, `scripts/package-release.sh` x86_64/aarch64 paketlerini
  üretir ve paketler GitHub Release'e eklenir. `scripts/install.sh` release'ten
  kurar, `scripts/publish-github.sh` depoyu yayımlar
  (bkz. [docs/PUBLISHING.md](docs/PUBLISHING.md)).
- Bağımlılıklar: `eframe 0.38` (`glow`, `x11`, `default_fonts`, `clipboard`), `egui 0.38`,
  `serde_json 1`, `quick-xml 0.41`, `image 0.25` (`png`, `jpeg`),
  `fuzzy-matcher 0.3`. Yeni crate eklenmedi; TLS ve harici araçlar için
  `curl`/`yt-dlp`/`ffmpeg` alt süreçleri kullanılır.
- Glif/simge çizimleri `theme.rs` ve `widgets.rs` içindeki küçük çizim
  yardımcılarıyla yapılır; görsel dil paleti `theme.rs` sabitlerinden yönetilir
  (`pal()` kopyası, `PALETTES`, `ThemeMode`).
- Yerel aykırılık: X11'de mod kısayolları ve sürükleme `xdotool`/`import` gibi
  araçlarla uçtan uca doğrulanabilir; pencere sınıfı `spark`'tır
  (`xdotool search --class spark`).
- CLI ile hızlı sınama: `--videos`, `--transcript`, `--probe`, `SPARK_DEBUG=1`,
  `SPARK_SAVE_INDEX=1`.

## Katkıda bulunma

Katkılar memnuniyetle karşılanır! Geliştirme ortamı, kod stili ve PR süreci için
[CONTRIBUTING.md](CONTRIBUTING.md) belgesine; topluluk kuralları için
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) belgesine bakın. Güvenlik açıklarını
lütfen [SECURITY.md](SECURITY.md)'deki özel bildirim yoluyla iletin (herkese açık
issue açmayın). Sürüm notları [CHANGELOG.md](CHANGELOG.md) dosyasındadır;
yayımlama altyapısı ve adımları için [docs/PUBLISHING.md](docs/PUBLISHING.md).

Hata bildirimi ve öneri için hazır şablonlar
[.github/ISSUE_TEMPLATE](.github/ISSUE_TEMPLATE) altındadır.

## Lisans

[MIT](LICENSE) © 2026 Murat Üstüntaş

SpARK, YouTube veya Google ile ilişkili değildir. YouTube, Google LLC'nin
tescilli markasıdır. Uygulama yalnızca herkese açık sayfaları okur ve indirdiği
verileri kullanıcının seçtiği kendi dizinlerine kaydeder.

### Yasal uyarı (yalnızca eğitim amaçlı)

SpARK **yalnızca eğitim, araştırma ve kişisel öğrenme amacıyla** geliştirilmiş
bir araçtır. Hiçbir medya içeriği barındırmaz, dağıtmaz veya yayınlamaz; telif
korumasını, dijital hak yönetimini (DRM) ya da ücretli/abonelik içeriklerinin
erişim kısıtlarını aşmaz. Transkript ve video indirme işlemleri, kullanıcının
kendi sisteminde kurulu `yt-dlp` aracı üzerinden, yalnızca herkese açık
sayfalardaki verilerle yapılır.

Kullanıcılar **YouTube Hizmet Şartları'na** ve yürürlükteki telif hakları
mevzuatına uymakla yükümlüdür. İndirilen veya kaydedilen içerikler hak
sahibinin izni olmadan çoğaltılmamalı, paylaşılmamalı, yeniden yayınlanmamalı
veya ticari amaçla kullanılmamalıdır. Yazılım **"olduğu gibi"** sunulur;
geliştirici, uygulamanın kullanımından doğabilecek doğrudan/dolaylı
zararlardan veya üçüncü kişilerce ileri sürülebilecek telif ihlali taleplerinden
sorumlu tutulamaz.

Tam metin (Türkçe + English): **[DISCLAIMER.md](DISCLAIMER.md)**. Bu belge MIT
Lisansı'nın yerini almaz; lisans metni [`LICENSE`](LICENSE) dosyasındadır.
