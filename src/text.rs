//! Metin işleme yardımcıları: Türkçe duyarlı küçük harfe çevirme, kelime
//! ayırma ve Türkçe + İngilizce "işe yaramaz kelime" (stopword) listesi.

use std::collections::HashSet;
use std::sync::LazyLock;

/// Metni tek satır hâline getirir (satır sonları ve fazla boşlukları toparlar).
pub fn clean(s: &str) -> String {
    s.split_whitespace()
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Türkçe karakterleri ASCII karşılığına indirger ve küçük harfe çevirir.
/// Konu eşleştirmede "ağacı" ≈ "agaci", "Işık" ≈ "isik", "İçin" ≈ "icin" gibi
/// yazım farklarını tolere etmek için kullanılır.
pub fn fold_tr(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'İ' | 'I' | 'î' => 'i',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' | 'û' => 'u',
            'â' => 'a',
            _ => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

/// Metni küçük harfli (ASCII katlanmış) kelimelere böler (2+ karakterlik parçalar).
pub fn tokenize(s: &str) -> Vec<String> {
    fold_tr(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(str::to_string)
        .collect()
}

pub fn tokens_set(s: &str) -> HashSet<String> {
    tokenize(s).into_iter().collect()
}

/// Konu modelinde kullanıma uygun kelime mi? (3+ harf, durak kelime değil, sayı değil)
pub fn is_topic_token(t: &str) -> bool {
    t.chars().count() >= 3
        && !is_stopword(t)
        && t.chars().any(|c| c.is_alphabetic())
        && !t.chars().all(|c| c.is_ascii_digit())
}

pub fn is_stopword(t: &str) -> bool {
    STOPWORDS.contains(fold_tr(t).as_str())
}

/// Kanal adıyla karışmaması gereken, içerikle ilgisiz "marka/kanal" kelimeleri.
pub fn brand_words() -> Vec<String> {
    [
        "youtube",
        "official",
        "channel",
        "kanal",
        "kanalı",
        "video",
        "videos",
        "videolar",
        "videoları",
        "shorts",
        "live",
        "tv",
        "hd",
        "abone",
        "subscribe",
        "subscribers",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Türkçe ↔ İngilizce içerik alanı karşılıkları.
/// Konu benzerliğinde diller arası eşleşmeyi yakalamak için kullanılır.
const TRANSLATIONS: &[(&str, &str)] = &[
    ("bilim", "science"),
    ("bilimsel", "scientific"),
    ("fizik", "physics"),
    ("kimya", "chemistry"),
    ("biyoloji", "biology"),
    ("matematik", "math"),
    ("uzay", "space"),
    ("astronomi", "astronomy"),
    ("teknoloji", "technology"),
    ("mühendislik", "engineering"),
    ("yazılım", "software"),
    ("tıp", "medicine"),
    ("sağlık", "health"),
    ("tarih", "history"),
    ("felsefe", "philosophy"),
    ("psikoloji", "psychology"),
    ("ekonomi", "economy"),
    ("evren", "universe"),
    ("kozmos", "cosmos"),
    ("deney", "experiment"),
    ("deneyler", "experiments"),
    ("eğitim", "education"),
    ("öğrenme", "learning"),
    ("belgesel", "documentary"),
    ("doğa", "nature"),
    ("iklim", "climate"),
    ("enerji", "energy"),
    ("robot", "robots"),
    ("elektrik", "electricity"),
    ("müzik", "music"),
    ("oyun", "game"),
    ("spor", "sport"),
    ("havacılık", "aviation"),
    ("roket", "rocket"),
    ("nükleer", "nuclear"),
    ("kuantum", "quantum"),
    ("gezegen", "planet"),
    ("yıldız", "star"),
    ("galaksi", "galaxy"),
    ("beyin", "brain"),
    ("sinirbilim", "neuroscience"),
    ("genetik", "genetics"),
    ("evrim", "evolution"),
    ("siyaset", "politics"),
    ("askeri", "military"),
    ("silahlar", "weapons"),
    ("yemek", "food"),
    ("seyahat", "travel"),
    ("kültür", "culture"),
    ("sanat", "art"),
    ("tasarım", "design"),
    ("mimari", "architecture"),
    ("tarım", "agriculture"),
    ("gizem", "mystery"),
    ("icat", "invention"),
    ("mucit", "inventor"),
    ("para", "money"),
    ("finans", "finance"),
    ("yazılım", "coding"),
    ("uzaylı", "alien"),
    ("dinozor", "dinosaur"),
    ("coğrafya", "geography"),
    ("jeoloji", "geology"),
];

static TRANSLATION_MAP: LazyLock<std::collections::HashMap<&'static str, Vec<&'static str>>> =
    LazyLock::new(|| {
        let mut m: std::collections::HashMap<&'static str, Vec<&'static str>> =
            std::collections::HashMap::new();
        for (tr, en) in TRANSLATIONS {
            let tr = fold_tr(tr);
            let en = fold_tr(en);
            insert_partner(&mut m, tr.clone(), en.clone());
            insert_partner(&mut m, en, tr);
        }
        // İngilizce içi eş anlamlılar
        for (a, b) in [
            ("math", "mathematics"),
            ("math", "maths"),
            ("science", "sciences"),
            ("technology", "tech"),
        ] {
            let a = fold_tr(a);
            let b = fold_tr(b);
            insert_partner(&mut m, a.clone(), b.clone());
            insert_partner(&mut m, b, a);
        }
        m
    });

fn insert_partner(
    m: &mut std::collections::HashMap<&'static str, Vec<&'static str>>,
    key: String,
    value: String,
) {
    let key: &'static str = Box::leak(key.into_boxed_str());
    let value: &'static str = Box::leak(value.into_boxed_str());
    m.entry(key).or_default().push(value);
}

/// Verilen kelimenin çeviri karşılıkları (varsa).
pub fn translation_partners(token: &str) -> Option<&'static [&'static str]> {
    TRANSLATION_MAP.get(token).map(|v| v.as_slice())
}

/// Konu kelimesi `topic`, adayın kelime kümesi `hay` içinde (doğrudan ya da
/// çeviri karşılığı üzerinden) geçiyor mu?
pub fn topic_matches(topic: &str, hay: &HashSet<String>) -> bool {
    if hay.contains(topic) {
        return true;
    }
    if let Some(partners) = translation_partners(topic) {
        for p in partners {
            if hay.contains(*p) {
                return true;
            }
            if let Some(pp) = translation_partners(p)
                && pp.iter().any(|q| hay.contains(*q))
            {
                return true;
            }
        }
    }
    false
}

/// Kelimenin ilk harfini büyük yapar (etiketler için).
pub fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

static STOPWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        // --- Türkçe ---
        "ve",
        "bir",
        "bu",
        "şu",
        "o",
        "da",
        "de",
        "ile",
        "için",
        "gibi",
        "kadar",
        "daha",
        "çok",
        "en",
        "her",
        "ne",
        "neden",
        "niçin",
        "nasıl",
        "niye",
        "mi",
        "mı",
        "mu",
        "mü",
        "ki",
        "ama",
        "veya",
        "ya",
        "ise",
        "ancak",
        "fakat",
        "lakin",
        "çünkü",
        "üzere",
        "önce",
        "sonra",
        "şimdi",
        "kendi",
        "biz",
        "bizim",
        "ben",
        "benim",
        "sen",
        "sizin",
        "onlar",
        "onun",
        "bunun",
        "şunun",
        "olan",
        "olduğu",
        "olarak",
        "olur",
        "oluyor",
        "oldu",
        "var",
        "yok",
        "değil",
        "içinde",
        "dışında",
        "arasında",
        "üzerinde",
        "altında",
        "göre",
        "karşı",
        "rağmen",
        "yine",
        "artık",
        "hem",
        "hep",
        "bile",
        "sadece",
        "yalnız",
        "yeni",
        "eski",
        "büyük",
        "küçük",
        "iyi",
        "kötü",
        "güzel",
        "az",
        "tüm",
        "bütün",
        "bazı",
        "birçok",
        "hiç",
        "zaman",
        "kez",
        "defa",
        "tane",
        "şey",
        "şeyler",
        "kanal",
        "kanalı",
        "kanalın",
        "kanalımızda",
        "abone",
        "olun",
        "izleyin",
        "izle",
        "seyret",
        "izleyici",
        "bölüm",
        "bölümü",
        "seri",
        "kısmı",
        "dakika",
        "saniye",
        "saat",
        "gün",
        "hafta",
        "yıl",
        "gerçek",
        "gerçekten",
        "aslında",
        "işte",
        "evet",
        "hayır",
        "belki",
        "bence",
        "sence",
        "misin",
        "mısın",
        "musun",
        "müsün",
        "nedir",
        "neler",
        "hangi",
        "kim",
        "kimi",
        "kimse",
        "şimdi",
        "burada",
        "orada",
        "şöyle",
        "böyle",
        "öyle",
        "böylece",
        "hemen",
        "hâlâ",
        "hala",
        "elbette",
        "tabii",
        "tabi",
        "yani",
        "mesela",
        "örneğin",
        "sanki",
        "adeta",
        "neredeyse",
        "yüzden",
        "dolayı",
        "ötürü",
        "üzere",
        "karşın",
        "gelince",
        "bakalım",
        "bakın",
        "bak",
        "dinle",
        "anlat",
        "anlatım",
        "anlatan",
        "bilgi",
        "bilgiler",
        "bilgiyle",
        "içerik",
        "içerikleri",
        "kaynak",
        "kaynaklar",
        "ücretsiz",
        "resmi",
        "ünlü",
        "farklı",
        "çeşitli",
        "özel",
        "genel",
        "insan",
        "insanlar",
        "insanların",
        "hayat",
        "yaşam",
        "dünya",
        "dünyanın",
        "türkiye",
        "türkiye'nin",
        "türkiyede",
        "türkiye'de",
        "turkce",
        "türkçe",
        "yabancı",
        "ingilizce",
        "dizi",
        "film",
        "müzik",
        "oyun",
        "soru",
        "sorular",
        "cevap",
        "cevaplar",
        "konu",
        "konular",
        "konusu",
        "konusunda",
        "üzerine",
        "dair",
        "ilgili",
        "ilişkin",
        "yönelik",
        "yapılan",
        "yapıyor",
        "yapan",
        "yapmak",
        "eden",
        "ediyor",
        "edenler",
        "etmek",
        "etmekte",
        "gelen",
        "gidiyor",
        "gibiydi",
        "miydi",
        "mıydı",
        "muydur",
        "olabilir",
        "olacak",
        "olması",
        "olduğunu",
        "olduğunuz",
        "olanlar",
        "biri",
        "birini",
        "birinin",
        "birler",
        "iki",
        "üç",
        "dört",
        "beş",
        "altı",
        "yedi",
        "sekiz",
        "dokuz",
        "on",
        "yüz",
        "bin",
        "milyon",
        "milyar",
        "kez",
        "kere",
        "süre",
        "boyunca",
        "sırasında",
        "sırada",
        "arada",
        "bazen",
        "bazen",
        "çoğu",
        "çoğunlukla",
        "genellikle",
        "özellikle",
        "mutlaka",
        "kesinlikle",
        "tabii ki",
        "ha",
        "hah",
        "ey",
        "abi",
        "kanka",
        "arkadaşlar",
        "arkadaşlarımız",
        "hoş",
        "geldiniz",
        "geldin",
        "buluşma",
        "noktasına",
        "fethet",
        "karanlığı",
        "bilimle",
        "united",
        "states",
        "america",
        "american",
        "britain",
        "british",
        "usa",
        "dünya",
        "ülke",
        "ülkeler",
        // kesme işaretiyle ayrılan Türkçe ekler (Türkiye'nin → "nin" gibi)
        "nin",
        "nın",
        "nun",
        "nün",
        "in",
        "ın",
        "un",
        "ün",
        "de",
        "da",
        "te",
        "ta",
        "den",
        "dan",
        "ten",
        "tan",
        "le",
        "la",
        "yle",
        "yla",
        "ya",
        "ye",
        "na",
        "ne",
        "ca",
        "ce",
        "lı",
        "li",
        "lu",
        "lü",
        "lar",
        "ler",
        "ları",
        "leri",
        "ların",
        "lerin",
        "sı",
        "si",
        "su",
        "sü",
        // --- İngilizce ---
        "the",
        "and",
        "for",
        "with",
        "that",
        "this",
        "from",
        "your",
        "you",
        "are",
        "was",
        "were",
        "have",
        "has",
        "had",
        "what",
        "when",
        "where",
        "which",
        "who",
        "why",
        "how",
        "not",
        "but",
        "all",
        "can",
        "will",
        "just",
        "about",
        "more",
        "most",
        "some",
        "into",
        "than",
        "then",
        "them",
        "they",
        "their",
        "there",
        "here",
        "been",
        "being",
        "also",
        "like",
        "get",
        "got",
        "one",
        "two",
        "out",
        "off",
        "over",
        "under",
        "again",
        "very",
        "much",
        "many",
        "make",
        "made",
        "new",
        "now",
        "old",
        "see",
        "saw",
        "way",
        "use",
        "used",
        "using",
        "does",
        "did",
        "doing",
        "done",
        "because",
        "should",
        "could",
        "would",
        "its",
        "is",
        "of",
        "to",
        "in",
        "on",
        "at",
        "by",
        "as",
        "an",
        "or",
        "if",
        "my",
        "me",
        "we",
        "us",
        "our",
        "he",
        "she",
        "his",
        "her",
        "him",
        "be",
        "do",
        "so",
        "no",
        "up",
        "go",
        "world",
        "video",
        "videos",
        "watch",
        "subscribe",
        "channel",
        "official",
        "youtube",
        "full",
        "episode",
        "part",
        "series",
        "shorts",
        "short",
        "live",
        "best",
        "top",
        "ever",
        "things",
        "thing",
        "stuff",
        "actually",
        "really",
        "explained",
        "explain",
        "explaining",
        "explains",
        "subscribers",
        "subscriber",
        "million",
        "billion",
        "thousand",
        "first",
        "last",
        "every",
        "each",
        "other",
        "another",
        "back",
        "down",
        "only",
        "even",
        "still",
        "yet",
        "while",
        "before",
        "after",
        "between",
        "through",
        "during",
        "without",
        "within",
        "against",
        "since",
        "until",
        "upon",
        "among",
        "around",
        "find",
        "know",
        "think",
        "want",
        "need",
        "take",
        "taking",
        "give",
        "look",
        "looking",
        "come",
        "coming",
        "going",
        "went",
        "say",
        "said",
        "says",
        "tell",
        "told",
        "teaching",
        "learning",
        "explaining",
        "explains",
        "review",
        "reviews",
        "unboxing",
        "unboxings",
        "impressions",
        "hands",
        "testing",
        "tested",
        "test",
        "tests",
        "vs",
        "versus",
        "pro",
        "plus",
        "ultra",
        "max",
        "mini",
        "edition",
        "trailer",
        "teaser",
        "official",
        "clip",
        "clips",
        "highlights",
        "breakdown",
        "recap",
        "award",
        "awards",
        "thing's",
        "let",
        "lets",
        "put",
        "keep",
        "good",
        "great",
        "better",
        "right",
        "wrong",
        "way",
        "yes",
        "maybe",
        "here's",
        "that's",
        "it's",
        "don't",
        "you're",
        "we're",
        "they're",
        "i'm",
        "didn't",
        "can't",
        "won't",
        "isn't",
        "aren't",
        "wasn't",
        "weren't",
    ]
    .into_iter()
    .map(fold_tr)
    .map(|s| -> &'static str { Box::leak(s.into_boxed_str()) })
    .collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_and_fold() {
        assert_eq!(clean("  Merhaba   dünya\n\tyeni  "), "Merhaba dünya yeni");
        assert_eq!(fold_tr("Ağaç Işık İçin Şğüı"), "agac isik icin sgui");
        assert_eq!(fold_tr("IŞIK"), "isik");
        assert_eq!(
            tokenize("Evrim Ağacı ve Bilim!"),
            ["evrim", "agaci", "ve", "bilim"]
        );
        assert_eq!(title_case("bilim"), "Bilim");
        assert_eq!(title_case(""), "");
    }

    #[test]
    fn topic_tokens_and_stopwords() {
        assert!(is_stopword("ve"));
        assert!(is_stopword("Ve"));
        assert!(!is_stopword("kuantum"));
        assert!(is_topic_token("kuantum"));
        assert!(!is_topic_token("ve"));
        assert!(!is_topic_token("12"));
        assert!(!is_topic_token("ab"));
    }

    #[test]
    fn topic_matches_across_languages() {
        let hay: HashSet<String> = ["uzay", "fizik"].iter().map(|s| s.to_string()).collect();
        assert!(topic_matches("uzay", &hay));
        assert!(topic_matches("space", &hay)); // TR↔EN çeviri çifti
        assert!(topic_matches("physics", &hay));
        assert!(!topic_matches("mutfak", &hay));
        assert!(translation_partners("fizik").is_some());
        assert!(translation_partners("olmayan-kelime").is_none());
    }
}
