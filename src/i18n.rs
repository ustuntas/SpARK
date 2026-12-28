//! Arayüz dili: Türkçe (varsayılan) ve İngilizce.
//!
//! Kaynak metinler Türkçe yazılır; `tr()` etkin dile göre İngilizce karşılığı
//! döndürür (karşılığı yoksa Türkçe kalır). Biçimli metinler için `tf!`
//! makrosu `{}` yer tutucularını sırayla doldurur; sayı + ad birleşimleri için
//! `count()` İngilizcede tekil/çoğul biçimi seçer.

use std::sync::RwLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    /// Kendi dilindeki adı (dil seçicide gösterilir).
    pub fn label(self) -> &'static str {
        match self {
            Lang::Tr => "Türkçe",
            Lang::En => "English",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Tr => "tr",
            Lang::En => "en",
        }
    }
}

static ACTIVE: RwLock<Lang> = RwLock::new(Lang::Tr);

pub fn lang() -> Lang {
    *ACTIVE.read().unwrap_or_else(|e| e.into_inner())
}

pub fn set_lang(l: Lang) {
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = l;
}

pub fn is_en() -> bool {
    lang() == Lang::En
}

/// Türkçe kaynak metni etkin dile çevirir (İngilizce karşılığı yoksa Türkçe kalır).
pub fn tr(tr: &'static str) -> &'static str {
    match lang() {
        Lang::Tr => tr,
        Lang::En => en(tr),
    }
}

/// Sayı + ad birleşimi: Türkçede ad değişmez, İngilizcede tekil/çoğul seçilir.
/// Örn: `count(3, "kanal", "channel", "channels")` → "3 kanal" / "3 channels".
pub fn count(n: usize, tr: &'static str, en_one: &'static str, en_many: &'static str) -> String {
    match lang() {
        Lang::Tr => format!("{n} {tr}"),
        Lang::En => format!("{n} {}", if n == 1 { en_one } else { en_many }),
    }
}

/// `{}` yer tutuculu şablonu etkin dile çevirir ve argümanları sırayla doldurur.
pub fn fmt(tr_tpl: &'static str, args: &[String]) -> String {
    let tpl = match lang() {
        Lang::Tr => tr_tpl,
        Lang::En => en(tr_tpl),
    };
    let mut out = String::with_capacity(tpl.len() + 16);
    let mut rest = tpl;
    let mut i = 0;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        match args.get(i) {
            Some(a) => out.push_str(a),
            None => out.push_str("{}"),
        }
        i += 1;
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

/// YouTube'dan Türkçe gelen istatistik metinlerini ("21,5 Mn abone", "860 B video",
/// "10 Mn görüntüleme") etkin dile çevirir; Türkçede metni olduğu gibi döndürür.
pub fn localize_stat(s: &str) -> String {
    if !is_en() || s.is_empty() {
        return s.to_string();
    }
    let out = s
        .replace("görüntüleme", "views")
        .replace("izlenme", "views")
        .replace("abone", "subscribers")
        .replace(" Mn ", "M ")
        .replace(" Mn", "M")
        .replace(" Mr ", "B ")
        .replace(" Mr", "B")
        .replace(" B ", "K ")
        .replace(" B", "K")
        .replace(" bin ", "K ");
    // Ondalık virgülünü noktaya çevir (21,5 → 21.5).
    let chars: Vec<char> = out.chars().collect();
    let mut res = String::with_capacity(out.len());
    for (i, c) in chars.iter().enumerate() {
        if *c == ','
            && i > 0
            && i + 1 < chars.len()
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit()
        {
            res.push('.');
        } else {
            res.push(*c);
        }
    }
    if res.ends_with(" video") && !res.starts_with("1 ") {
        res.push('s');
    }
    res
}

/// Türkçe göreli zaman metnini ("2 hafta önce") İngilizceye çevirir
/// (Türkçe etkinken metni olduğu gibi döndürür).
pub fn relative(text: &str) -> String {
    let t = text.trim();
    if !is_en() || t.is_empty() {
        return t.to_string();
    }
    let low = t.to_lowercase();
    if matches!(low.as_str(), "az önce" | "şimdi" | "henüz" | "yeni") {
        return "just now".into();
    }
    if low == "dün" {
        return "yesterday".into();
    }
    let parts: Vec<&str> = low.split_whitespace().collect();
    if parts.len() != 3 || parts[2] != "önce" {
        return t.to_string();
    }
    let (num, unit) = (parts[0], parts[1]);
    let unit_en = match unit {
        "saniye" => "second",
        "dakika" => "minute",
        "saat" | "sa." => "hour",
        "gün" => "day",
        "hafta" => "week",
        "ay" => "month",
        "yıl" | "sene" => "year",
        _ => return t.to_string(),
    };
    let n: f32 = num.replace(',', ".").parse().unwrap_or(0.0);
    let plural = if (n - 1.0).abs() < 0.01 {
        unit_en.to_string()
    } else {
        format!("{unit_en}s")
    };
    format!("{num} {plural} ago")
}

/// Kütüphanede saklanan Türkçe üstveri değerlerini ("7 Ara 2026 · 2 hafta önce",
/// "Türkçe (otomatik oluşturuldu)") etkin dile çevirir. Dosya biçimi değişmez.
pub fn localize_meta(s: &str) -> String {
    if !is_en() {
        return s.to_string();
    }
    let out = s
        .replace("otomatik oluşturuldu", "auto-generated")
        .replace("elle eklendi", "manual")
        .replace("Türkçe", "Turkish")
        .replace("İngilizce", "English");
    let parts: Vec<String> = out
        .split(" · ")
        .map(|part| {
            let p = part.trim();
            if p.ends_with("önce") || p == "dün" || p == "az önce" || p == "şimdi" || p == "henüz"
            {
                return relative(p);
            }
            p.split_whitespace()
                .map(|w| {
                    let m = match w {
                        "Oca" => "Jan",
                        "Şub" => "Feb",
                        "Nis" => "Apr",
                        "Haz" => "Jun",
                        "Tem" => "Jul",
                        "Ağu" => "Aug",
                        "Eyl" => "Sep",
                        "Eki" => "Oct",
                        "Kas" => "Nov",
                        "Ara" => "Dec",
                        other => other,
                    };
                    m.to_string()
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    parts.join(" · ")
}

/// Biçimli çeviri: `tf!("{} kanal", n)` → "3 channels" (etkin dile göre).
#[macro_export]
macro_rules! tf {
    ($tpl:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::fmt($tpl, &[$(format!("{}", $arg)),*])
    };
}

/// Türkçe kaynak metnin İngilizce karşılığı.
fn en(tr: &'static str) -> &'static str {
    match tr {
        // ---- ortak / sekmeler ----
        "{} sn" => "{} s",
        "Alternatifler" => "Alternatives",
        "Videolar" => "Videos",
        "Kolaj" => "Collage",
        "Kütüphane" => "Library",
        "Ayarlar" => "Settings",
        "SpARK" => "SpARK",
        "Dene:" => "Try:",
        "Yenile" => "Refresh",
        "Kapat" => "Close",
        "İptal" => "Cancel",
        "Git" => "Go",
        "Ara" => "Search",
        "Geri" => "Back",
        "Aç" => "Open",
        "Kanal" => "Channel",
        "Video" => "Video",
        "Transkript" => "Transcript",
        "Başlık" => "Title",
        "Yayın" => "Published",
        "Süre" => "Duration",
        "Görüntülenme" => "Views",
        "Bağlantı" => "Link",
        "Konular" => "Topics",
        "Kaydedilme" => "Saved",
        "Türkçe" => "Turkish",
        "İngilizce" => "English",
        "Otomatik" => "Auto",
        "En iyi" => "Best",
        "Koyu" => "Dark",
        "Açık" => "Light",
        "Otomatik altyazı" => "Auto subtitles",
        "otomatik altyazı" => "auto-generated subtitles",
        "elle eklenmiş altyazı" => "manual subtitles",
        "Altyazı dili" => "Subtitle language",

        // ---- uygulama (app.rs) ----
        "Kanal Alternatifleri" => "Channel Alternatives",
        "Video Listesi ve Transkript" => "Video List & Transcripts",
        "Abonelikler · Son 10 video kolajı" => "Subscriptions · Collage of last 10 videos",
        "Kitaplık" => "Library",
        "Arama arka plan görevi beklenmedik şekilde kapandı." => {
            "The search background task ended unexpectedly."
        }
        "Bu kanala yakın bir alternatif bulunamadı" => {
            "No close alternative found for this channel"
        }
        "Bir kanal adı, @handle ya da bağlantı yazın" => {
            "Enter a channel name, @handle or link"
        }
        "Bu kanalın alternatiflerini aramak için yeterli bilgi yok" => {
            "Not enough information to search alternatives for this channel"
        }
        "Kanal bilgileri alınıyor…" => "Fetching channel info…",
        "Üye olundu: {} · Kolaj sekmesinde" => "Subscribed: {} · see the Collage tab",
        "Zaten üyesiniz: {}" => "Already subscribed: {}",
        "Üyelikten çıkıldı: {}" => "Unsubscribed: {}",
        "Kanal adı, @handle ya da YouTube bağlantısı…" => {
            "Channel name, @handle or YouTube link…"
        }
        "Başka bir kanal ara…" => "Search another channel…",
        "Kanala " => "Discover ",
        "alternatif" => "alternatives",
        " keşfet" => " for a channel",
        "Bir YouTube kanalı adı, @handle ya da bağlantı ver; o kanalın içeriğine en yakın alternatif kanalları puanlayıp sıralayalım." => {
            "Enter a YouTube channel name, @handle or link; we'll score and rank the alternative channels closest to its content."
        }
        "Kanalı tanı" => "Identify the channel",
        "Son videolar, anahtar kelimeler ve açıklamadan içerik konuları çıkarılır." => {
            "Content topics are extracted from recent videos, keywords and the description."
        }
        "İlgili videoları tara" => "Scan related videos",
        "Popüler videoların öneri listelerinde görünen benzer kanallar toplanır." => {
            "Similar channels appearing in recommendation lists of popular videos are collected."
        }
        "Alternatifleri puanla" => "Score the alternatives",
        "Konu uyumu ve ilgili videolardaki sıklığa göre en yakın kanallar sıralanır." => {
            "Channels are ranked by topic match and frequency in related videos."
        }
        "Enter ile ara  ·  Ctrl+L aramaya odaklan  ·  veriler YouTube'dan canlı alınır" => {
            "Press Enter to search  ·  Ctrl+L focuses search  ·  data fetched live from YouTube"
        }
        "Kanal sayfaları ve ilgili videolar taranıyor · {} sn" => {
            "Scanning channel pages and related videos · {} s"
        }
        "Bir şeyler ters gitti" => "Something went wrong",
        "Kanal adını veya tam kanal bağlantısını kontrol edip yeniden deneyin." => {
            "Check the channel name or full channel link and try again."
        }
        "Tekrar dene" => "Try again",
        "İÇERİK KONULARI" => "CONTENT TOPICS",
        "ARAMA SORGULARI" => "SEARCH QUERIES",
        "Taranan video" => "Scanned video",
        "Kanalı YouTube'da aç" => "Open channel on YouTube",
        "{} · YouTube'da açılıyor" => "{} · opening on YouTube",
        "Alternatif Kanallar" => "Alternative Channels",
        "Benzerlik" => "Similarity",
        "Abone" => "Subscribers",
        "Bir karta tıklayın: o kanalın alternatifleri aranır · veriler YouTube'dan canlı alınır" => {
            "Click a card to search that channel's alternatives · data fetched live from YouTube"
        }
        "Farklı bir kanal adı deneyin ya da kanalın tam bağlantısını yapıştırın." => {
            "Try a different channel name or paste the channel's full link."
        }
        "Filtreyle eşleşen kanal yok" => "No channels match the filter",
        "Filtreyi temizleyip tüm alternatiflere göz atabilirsiniz." => {
            "Clear the filter to browse all alternatives."
        }
        "Listede filtrele…" => "Filter list…",
        "%{} eşleşme" => "{}% match",
        "İlgili videolarda ×{}" => "In related videos ×{}",
        "Konu" => "Topic",
        "Konu eşleşmesi" => "Topic match",
        "Alternatiflerini bul" => "Find alternatives",
        "{} alternatif · {} sn" => "{} alternatives · {} s",

        // ---- widgets ----
        "Üyesin" => "Subscribed",
        "Üye ol" => "Subscribe",

        // ---- Ayarlar ----
        "Görünüm, kütüphane dizini, transkript ve indirme tercihleri" => {
            "Appearance, library folder, transcript and download preferences"
        }
        "Ayarlar kaydedildi · {}" => "Settings saved · {}",
        "Kütüphane dizini güncellendi" => "Library folder updated",
        "Görünüm" => "Appearance",
        "tema ve vurgu rengi" => "theme and accent colour",
        "Tema" => "Theme",
        "Okyanus" => "Ocean",
        "Zümrüt" => "Emerald",
        "Gün Batımı" => "Sunset",
        "Mürdüm" => "Plum",
        "Gül" => "Rose",
        "Altın" => "Gold",
        "Nane" => "Mint",
        "Kırmızı & turuncu" => "Red & orange",
        "Mavi & turkuaz" => "Blue & turquoise",
        "Yeşil & lime" => "Green & lime",
        "Turuncu & pembe" => "Orange & pink",
        "Mor & orkide" => "Purple & orchid",
        "Pembe & fuşya" => "Pink & fuchsia",
        "Amber & sarı" => "Amber & yellow",
        "Su yeşili & camgöbeği" => "Aqua & cyan",
        "Açık tema uygulandı" => "Light theme applied",
        "Koyu tema uygulandı" => "Dark theme applied",
        "Palet: {}" => "Palette: {}",
        "{} paleti uygulandı" => "{} palette applied",
        "Dil" => "Language",
        "arayüz dili" => "interface language",
        "Dil Türkçe olarak ayarlandı" => "Language set to Turkish",
        "Dil İngilizce olarak ayarlandı" => "Language set to English",
        "Dil tercihi kaydedildi" => "Language preference saved",
        "ana dizin ve istatistikler" => "root folder and statistics",
        "Klasör seç…" => "Choose folder…",
        "Dizini aç" => "Open folder",
        "Transkriptler ve indirilen videolar bu dizin altında kanal adıyla açılan klasörlerde saklanır: <Kanal Adı>/transkriptler ve <Kanal Adı>/videolar." => {
            "Transcripts and downloaded videos are stored in folders named after the channel under this root: <Channel Name>/transkriptler and <Channel Name>/videolar."
        }
        "Alternatifler ve Videolar sekmelerindeki \"Dene:\" çiplerinde görünür; boş bırakılanlar gizlenir. En fazla 6 kanal." => {
            "Shown as \"Try:\" chips in the Alternatives and Videos tabs; blank rows are hidden. At most 6 channels."
        }
        "Dene kanalları" => "Try channels",
        "hazır çipler" => "preset chips",
        "+ Kanal ekle" => "+ Add channel",
        "Kanal adı, @handle ya da bağlantı…" => "Channel name, @handle or link…",
        "Dene kanalları kaydedildi" => "Try channels saved",
        "Dene kanalı kaydedildi: {}" => "Try channel saved: {}",
        "Transkript ve indirme" => "Transcript & download",
        "dil, zaman damgası, kalite" => "language, timestamp, quality",
        "Altyazı dili tercihi güncellendi" => "Subtitle language preference updated",
        "Önce Türkçe, yoksa İngilizce, yoksa ilk bulunan altyazı." => {
            "Turkish first, then English, else the first available subtitle."
        }
        "Türkçe altyazı; yoksa İngilizceye düşülür." => {
            "Turkish subtitle; falls back to English."
        }
        "İngilizce altyazı; yoksa Türkçeye düşülür." => {
            "English subtitle; falls back to Turkish."
        }
        "Zaman damgalarını ekle" => "Add timestamps",
        "Markdown dosyasında her paragrafın başında [mm:ss] damgası olsun." => {
            "Prefix each paragraph in the Markdown file with an [mm:ss] timestamp."
        }
        "Zaman damgaları açıldı" => "Timestamps enabled",
        "Zaman damgaları kapatıldı" => "Timestamps disabled",
        "Video indirme kalitesi" => "Video download quality",
        "İndirme kalitesi: {}" => "Download quality: {}",
        "Araçlar" => "Tools",
        "yt-dlp ve ffmpeg durumu" => "yt-dlp and ffmpeg status",
        "hazır" => "ready",
        "bulunamadı" => "not found",
        "Kurulu değil — transkript ve indirme için gerekli" => {
            "Not installed — required for transcripts and downloads"
        }
        "Video birleştirme için hazır" => "Ready for video merging",
        "Kurulu değil — video birleştirme için gerekli" => {
            "Not installed — required for video merging"
        }
        "Not: Transkriptler özgün altyazıdan (otomatik ya da elle eklenmiş) alınır; otomatik çeviri altyazıları YouTube tarafından engellendiğinden kullanılmaz." => {
            "Note: Transcripts come from the original subtitles (manual or automatic); auto-translated subtitles are not used because YouTube blocks them."
        }
        "Ayar dosyası: {}" => "Settings file: {}",
        "Varsayılana dön" => "Reset to defaults",
        "Ayarlar varsayılana döndürüldü" => "Settings reset to defaults",
        "Kütüphane klasörünü seç" => "Choose library folder",
        "Transkript ve videolar bu klasör altındaki kanal dizinlerine kaydedilir." => {
            "Transcripts and videos are saved into channel folders under this folder."
        }
        "Klasör yolu yaz…" => "Type folder path…",
        "Üst dizin" => "Parent folder",
        "Ev" => "Home",
        "Masaüstü" => "Desktop",
        "Belgeler" => "Documents",
        "İndirilenler" => "Downloads",
        "Bu klasörde alt klasör yok" => "No subfolders in this folder",
        "Bu klasörü seç" => "Select this folder",
        "Seçilecek dizin: {}" => "Selected folder: {}",
        "Kütüphane dizini: {}" => "Library folder: {}",
        "Klasör okunamadı: {}" => "Could not read folder: {}",
        "Klasör bulunamadı: {}" => "Folder not found: {}",

        // ---- Videolar sayfası ----
        "1 Gün" => "1 Day",
        "7 Gün" => "7 Days",
        "30 Gün" => "30 Days",
        "90 Gün" => "90 Days",
        "Tümü" => "All",
        "Yeni" => "Newest",
        "Eski" => "Oldest",
        "İzlenme" => "Views",
        "Kanal aranıyor…" => "Searching channel…",
        "{} bulundu · videolar getiriliyor…" => "Found {} · fetching videos…",
        "Zaten bir işlem sürüyor, lütfen bekleyin" => {
            "An operation is already in progress, please wait"
        }
        "Transkript hazırlanıyor…" => "Preparing transcript…",
        "Video indiriliyor…" => "Downloading video…",
        "Transkript açılamadı" => "Could not open transcript",
        "Kanal isteği beklenmedik şekilde kapandı." => "Channel request ended unexpectedly.",
        "Devam sayfası isteği kapandı." => "Continuation page request ended.",
        "{} video daha yüklendi" => "{} more videos loaded",
        "Daha fazla video alınamadı: {}" => "Could not fetch more videos: {}",
        "Arka plan işi beklenmedik şekilde kapandı." => "Background job ended unexpectedly.",
        "Transkript kaydedildi: {}" => "Transcript saved: {}",
        "Video indirildi: {}" => "Video downloaded: {}",
        "Transkript alınamadı" => "Could not get transcript",
        "Video indirilemedi" => "Could not download video",
        "Kanal adı, @handle ya da kanal bağlantısı…" => {
            "Channel name, @handle or channel link…"
        }
        "Videoları getir" => "Get videos",
        "Bir kanal adı ya da bağlantı yazın" => "Enter a channel name or link",
        "Kanalın videolarını keşfet" => "Explore the channel's videos",
        "Bir kanal adı ya da @handle yazın; videoları 1, 7, 30 ve 90 günlük pencerelerde listeleyin, seçtiğiniz videonun transkriptini Türkçe Markdown dosyası olarak kütüphanenize kaydedin." => {
            "Type a channel name or @handle; list videos in 1, 7, 30 and 90-day windows and save the transcript of the video you choose as a Turkish Markdown file in your library."
        }
        "Günlük filtreler" => "Daily filters",
        "1 / 7 / 30 / 90 gün ve tümü" => "1 / 7 / 30 / 90 days and all",
        "Transkript kaydı" => "Transcript record",
        "Türkçe Markdown dosyası" => "Turkish Markdown file",
        "Kütüphanede ara" => "Search the library",
        "Başlık, konu ve tarihe göre" => "By title, topic and date",
        "Kütüphane klasörü: {}" => "Library folder: {}",
        "Kanal ve video listesi hazırlanıyor · {} sn" => {
            "Preparing channel and video list · {} s"
        }
        "Videolar getirilemedi" => "Could not fetch videos",
        "Başlık veya konu ara…" => "Search title or topic…",
        "Bu kanalda video bulunamadı" => "No videos found on this channel",
        "Kanalda hiç video yok ya da liste alınamadı." => {
            "The channel has no videos or the list could not be fetched."
        }
        "Aramayla eşleşen video yok" => "No videos match the search",
        "Farklı bir başlık ya da konu deneyin." => "Try a different title or topic.",
        "Bu aralıkta video yok" => "No videos in this range",
        "Daha geniş bir gün aralığı seçebilir ya da \"Tümü\"ne bakabilirsiniz." => {
            "Pick a wider day range or check \"All\"."
        }
        "Yükleniyor…" => "Loading…",
        "Daha fazla yükle" => "Load more",
        "İşlem sürüyor: {} · {} sn" => "Working: {} · {} s",
        "Kütüphane: {}/{}" => "Library: {}/{}",
        "Dosyayı aç" => "Open file",
        "Klasörde göster" => "Show in folder",
        "Transkript kapatıldı" => "Transcript closed",
        "Kütüphanede" => "In library",
        "Kütüphanede: {} transkript · {} video" => "In library: {} transcripts · {} videos",
        "Transkript kayıtlı" => "Transcript saved",
        "Video indirildi" => "Video downloaded",
        "Transkript henüz kaydedilmedi" => "Transcript not saved yet",
        "Transkripti aç" => "Open transcript",
        "{}/{}" => "{}/{}",
        "{} · {} ({})" => "{} · {} ({})",

        // ---- Kolaj sayfası ----
        "Videolar getiriliyor…" => "Fetching videos…",
        "Kanal aranıyor, lütfen bekleyin" => "Searching channel, please wait",
        "Transkript okunamadı" => "Could not read transcript",
        "Kanal bulunamadı: {}" => "Channel not found: {}",
        "Kanal araması beklenmedik şekilde kapandı" => "Channel search ended unexpectedly",
        "Transkript işi beklenmedik şekilde kapandı" => "Transcript job ended unexpectedly",
        "Üye olmak için kanal adı, @handle ya da bağlantı…" => {
            "Channel name, @handle or link to subscribe…"
        }
        "Henüz üye olduğun kanal yok" => "You have no subscribed channels yet",
        "Yukarıdaki kutuya bir kanal adı yazıp Üye ol'a bas; son 10 videosu burada transkriptleriyle birlikte kolaj olarak görünsün." => {
            "Type a channel name in the box above and press Subscribe; its last 10 videos appear here as a collage with their transcripts."
        }
        "Üyelikten çık" => "Unsubscribe",
        "son" => "last",
        "videolar getiriliyor…" => "fetching videos…",
        "videolar alınamadı" => "could not fetch videos",
        "Videolar alınamadı" => "Could not fetch videos",
        "TRANSKRİPT" => "TRANSCRIPT",
        "Transkript çıkar" => "Extract transcript",

        // ---- Kütüphane sayfası ----
        "Başlık, konu, kanal ya da tarih ara…" => "Search title, topic, channel or date…",
        "Kütüphane tarandı" => "Library scanned",
        "Kütüphane tarandı: {} kayıt" => "Library scanned: {} records",
        "transkript" => "transcript",
        "kayıt" => "record",
        "Kütüphaneniz henüz boş" => "Your library is empty",
        "Videolar sekmesinde bir kanal açın, bir videonun transkriptini çıkarın; kayıtlar burada listelensin." => {
            "Open a channel in the Videos tab and extract a video's transcript; its records will be listed here."
        }
        "Aramayla eşleşen kayıt yok" => "No records match the search",
        "Farklı bir başlık, konu ya da tarih deneyin." => {
            "Try a different title, topic or date."
        }
        "Bu aralıkta kayıt yok" => "No records in this range",
        "Daha geniş bir gün aralığı seçin ya da \"Tümü\"ne bakın." => {
            "Pick a wider day range or check \"All\"."
        }
        "Videoyu aç" => "Open video",

        // ---- youtube.rs (aşamalar ve hatalar) ----
        "Son videolar taranıyor…" => "Scanning recent videos…",
        "İçerik konuları çıkarılıyor…" => "Extracting content topics…",
        "İlgili videolar ve benzer kanallar taranıyor…" => {
            "Scanning related videos and similar channels…"
        }
        "İlgili videolarda görülen kanallar inceleniyor…" => {
            "Reviewing channels seen in related videos…"
        }
        "Adaylar puanlanıyor…" => "Scoring candidates…",
        "Kanal profilleri tamamlanıyor…" => "Completing channel profiles…",
        "Bir kanal adı, @handle veya YouTube kanal bağlantısı girin." => {
            "Enter a channel name, @handle or YouTube channel link."
        }
        "Bu bir video bağlantısına benziyor. Lütfen kanal bağlantısı, @handle veya kanal adı girin." => {
            "This looks like a video link. Please enter a channel link, @handle or channel name."
        }
        "“{}” ile eşleşen bir kanal bulunamadı." => "No channel matched “{}”.",
        "Bağlantıdan kanal adresi çıkarılamadı. Örn: https://www.youtube.com/@handle" => {
            "Could not extract a channel address from the link. E.g.: https://www.youtube.com/@handle"
        }
        "Kanal sayfası ayrıştırılamadı. Bağlantıyı ya da adı kontrol edin." => {
            "Could not parse the channel page. Check the link or name."
        }
        "Arama sayfası ayrıştırılamadı." => "Could not parse the search page.",
        "paralel görev sonuç üretmedi" => "parallel task produced no result",

        // ---- videos.rs ----
        "Kanal videoları getiriliyor…" => "Fetching channel videos…",
        "Kanalın video listesi ayrıştırılamadı. Kanalda video olmayabilir." => {
            "Could not parse the channel's video list. The channel may have no videos."
        }
        "Daha eski videolar getiriliyor… ({} video)" => "Fetching older videos… ({} videos)",
        "Daha fazla video getiriliyor…" => "Fetching more videos…",
        "Devam yanıtı çözümlenemedi: {}" => "Could not parse continuation response: {}",
        "{} görüntüleme" => "{} views",
        "görüntüleme" => "views",
        "Almanca" => "German",
        "Fransızca" => "French",
        "İspanyolca" => "Spanish",
        "İtalyanca" => "Italian",
        "Portekizce" => "Portuguese",
        "Rusça" => "Russian",
        "Arapça" => "Arabic",
        "Japonca" => "Japanese",
        "Korece" => "Korean",
        "Çince" => "Chinese",
        "Felemenkçe" => "Dutch",
        "Lehçe" => "Polish",
        "Ukraynaca" => "Ukrainian",
        "Farsça" => "Persian",
        "yt-dlp çalıştırılamadı: {}" => "Could not run yt-dlp: {}",
        "bilinmeyen hata" => "unknown error",
        "Altyazı listesi alınamadı: {}" => "Could not get subtitle list: {}",
        "Altyazı indirilemedi: {}" => "Could not download subtitles: {}",
        "Transkript için `yt-dlp` kurulu olmalı (örn. `sudo pacman -S yt-dlp`)." => {
            "`yt-dlp` must be installed for transcripts (e.g. `sudo pacman -S yt-dlp`)."
        }
        "Altyazı dilleri kontrol ediliyor…" => "Checking subtitle languages…",
        "Bu videoda altyazı bulunamadı (ne elle eklenmiş ne otomatik altyazı var)." => {
            "No subtitles found for this video (neither manual nor automatic)."
        }
        "Geçici dizin oluşturulamadı: {}" => "Could not create temp folder: {}",
        "Altyazı indiriliyor: {}…" => "Downloading subtitles: {}…",
        "Altyazı dosyası boş görünüyor." => "The subtitle file looks empty.",
        "Transkript alınamadı." => "Could not get transcript.",
        "Video indirmek için `yt-dlp` kurulu olmalı (örn. `sudo pacman -S yt-dlp`)." => {
            "`yt-dlp` must be installed to download videos (e.g. `sudo pacman -S yt-dlp`)."
        }
        "Video dizini oluşturulamadı: {}" => "Could not create video folder: {}",
        "Video indiriliyor… %{}" => "Downloading video… {}%",
        "Video birleştiriliyor…" => "Merging video…",
        "Ses işleniyor…" => "Processing audio…",
        "yt-dlp beklenemedi: {}" => "Could not wait for yt-dlp: {}",
        "Video indirilemedi: {}" => "Could not download video: {}",
        "İndirme tamamlandı ancak dosya bulunamadı." => {
            "Download completed but the file was not found."
        }
        "Bu işlem için `yt-dlp` gerekli." => "`yt-dlp` is required for this action.",
        "Video bilgisi alınamadı: {}" => "Could not get video info: {}",

        // ---- library.rs / settings.rs / subscriptions.rs / http.rs ----
        "Kanal dizini oluşturulamadı: {}" => "Could not create channel folder: {}",
        "Kitaplık dizini yazılamadı: {}" => "Could not write library index: {}",
        "Transkript dizini oluşturulamadı: {}" => "Could not create transcript folder: {}",
        "Transkript dosyası yazılamadı: {}" => "Could not write transcript file: {}",
        "Transkript dosyası okunamadı ({}): {}" => "Could not read transcript file ({}): {}",
        "Ayarlar dizini oluşturulamadı: {}" => "Could not create settings folder: {}",
        "Ayarlar kaydedilemedi: {}" => "Could not save settings: {}",
        "Dizin oluşturulamadı ({}): {}" => "Could not create folder ({}): {}",
        "Üyelik dizini oluşturulamadı: {}" => "Could not create subscription folder: {}",
        "Üyelikler kaydedilemedi: {}" => "Could not save subscriptions: {}",
        "curl çalıştırılamadı: {}" => "Could not run curl: {}",
        "İstek başarısız ({}): {}" => "Request failed ({}): {}",
        "İstek gövdesi gönderilemedi: {}" => "Could not send request body: {}",
        "curl beklenemedi: {}" => "Could not wait for curl: {}",

        // ---- Ayarlar: üyelik yönetimi ve yasal uyarı ----
        "Yalnızca eğitim amaçlıdır" => "For educational use only",
        "telif hakları ve sorumluluk" => "copyright and liability",
        "SpARK yalnızca eğitim, araştırma ve kişisel öğrenme amacıyla geliştirilmiştir. Hiçbir medya içeriği barındırmaz veya dağıtmaz; telif korumasını, DRM'yi ya da erişim kısıtlarını aşmaz. İndirdiğiniz içeriklerin telif haklarına ve YouTube Hizmet Şartları'na uymak sizin sorumluluğunuzdadır. Ayrıntılar için DISCLAIMER.md." => {
            "SpARK is developed solely for educational, research and personal learning purposes. It does not host or distribute any media content and does not bypass copyright protection, DRM or access restrictions. You are responsible for complying with copyright law and the YouTube Terms of Service for the content you download. See DISCLAIMER.md for details."
        }
        "Üyelikler" => "Subscriptions",
        "abone olunan kanallar" => "subscribed channels",
        "Üyeliklerde ara…" => "Search subscriptions…",
        "Üyeliklerde eşleşen kanal yok" => "No subscriptions match the search",
        "Henüz üyelik yok. Yukarıdan kanal ekleyin ya da kartlardaki Üye ol düğmesini kullanın." => {
            "No subscriptions yet. Add a channel above or use the Subscribe button on channel cards."
        }
        "Düzenle" => "Edit",
        "Çıkar" => "Remove",
        "Kaydet" => "Save",
        "Ekle" => "Add",
        "Kanal adı" => "Channel name",
        "Kanal adı veya @handle boş olamaz" => "Channel name or @handle cannot be empty",
        "Üyelik güncellendi: {}" => "Subscription updated: {}",
        "Üyelik bulunamadı" => "Subscription not found",

        _ => tr,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dil durumu süreç genelinde paylaşıldığı için testler sırayla koşar.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn translates_and_falls_back() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Tr);
        assert_eq!(tr("Ayarlar"), "Ayarlar");
        set_lang(Lang::En);
        assert_eq!(tr("Ayarlar"), "Settings");
        assert_eq!(tr("tanımsız anahtar"), "tanımsız anahtar");
        assert_eq!(fmt("{} sn", &["4.2".into()]), "4.2 s");
        assert_eq!(count(1, "kanal", "channel", "channels"), "1 channel");
        assert_eq!(count(3, "kanal", "channel", "channels"), "3 channels");
        assert_eq!(
            localize_stat("21,5 Mn abone · 860 B video"),
            "21.5M subscribers · 860K videos"
        );
        assert_eq!(localize_stat("10 Mn görüntüleme"), "10M views");
        assert_eq!(relative("2 hafta önce"), "2 weeks ago");
        assert_eq!(relative("1 gün önce"), "1 day ago");
        assert_eq!(
            localize_meta("≈ 22 Ara 2026 · 2 hafta önce"),
            "≈ 22 Dec 2026 · 2 weeks ago"
        );
        assert_eq!(
            localize_meta("Türkçe (otomatik oluşturuldu)"),
            "Turkish (auto-generated)"
        );
        // Ayarlar: eğitim bildirimi ve üyelik yönetimi anahtarları.
        assert_eq!(tr("Yalnızca eğitim amaçlıdır"), "For educational use only");
        assert_eq!(tr("Üyelikler"), "Subscriptions");
        assert_eq!(tr("Üyeliklerde ara…"), "Search subscriptions…");
        assert_eq!(tr("Düzenle"), "Edit");
        assert_eq!(tr("Çıkar"), "Remove");
        assert_eq!(tr("Kaydet"), "Save");
        assert_eq!(tr("Ekle"), "Add");
        assert_eq!(
            tr("Üyeliklerde eşleşen kanal yok"),
            "No subscriptions match the search"
        );
        set_lang(Lang::Tr);
    }

    #[test]
    fn format_macro_and_plural() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Tr);
        assert_eq!(
            tf!("{} bulundu · videolar getiriliyor…", "Veritasium"),
            "Veritasium bulundu · videolar getiriliyor…"
        );
        set_lang(Lang::En);
        assert_eq!(
            tf!("{} bulundu · videolar getiriliyor…", "Veritasium"),
            "Found Veritasium · fetching videos…"
        );
        assert_eq!(count(1, "video", "video", "videos"), "1 video");
        set_lang(Lang::Tr);
    }

    #[test]
    fn dialect_helpers_and_fallback() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Tr);
        assert_eq!(count(1, "kanal", "channel", "channels"), "1 kanal");
        assert_eq!(relative("2 hafta önce"), "2 hafta önce");
        assert_eq!(localize_stat("10 Mn görüntüleme"), "10 Mn görüntüleme");
        assert_eq!(fmt("{} ve {}", &["a".into()]), "a ve {}");
        assert_eq!(Lang::Tr.code(), "tr");
        assert_eq!(Lang::Tr.label(), "Türkçe");

        set_lang(Lang::En);
        assert_eq!(relative("1 saat önce"), "1 hour ago");
        assert_eq!(relative("2 saat önce"), "2 hours ago");
        assert_eq!(relative("az önce"), "just now");
        assert_eq!(relative("dün"), "yesterday");
        assert_eq!(relative("geçen hafta"), "geçen hafta");
        assert_eq!(
            localize_meta("İngilizce (elle eklendi)"),
            "English (manual)"
        );
        assert_eq!(localize_stat("1 video"), "1 video");
        assert_eq!(localize_stat("2 video"), "2 videos");
        assert_eq!(localize_stat("860 B video"), "860K videos");
        assert_eq!(Lang::En.code(), "en");
        assert_eq!(Lang::En.label(), "English");
        set_lang(Lang::Tr);
    }
}
