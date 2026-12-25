mod app;
mod date;
mod http;
mod i18n;
mod images;
mod library;
mod page_collage;
mod page_library;
mod page_settings;
mod page_videos;
mod settings;
mod subscriptions;
mod text;
mod theme;
mod videos;
mod widgets;
mod youtube;

use crate::settings::Settings;
use crate::videos::VideoItem;
use crate::youtube::ChannelInfo;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--probe" {
        let query = args[2..].join(" ");
        run_probe(&query);
        return;
    }
    if args.len() >= 3 && args[1] == "--videos" {
        let query = args[2..].join(" ");
        run_videos(&query);
        return;
    }
    if args.len() >= 3 && args[1] == "--transcript" {
        let target = args[2].clone();
        run_transcript(&target);
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }
    if let Err(e) = run_gui() {
        eprintln!("SpARK başlatılamadı: {e}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "SpARK v2 — YouTube kanal alternatifleri, video listesi ve transkript kütüphanesi\n\n\
         Kullanım:\n  \
           spark                          Arayüzü başlat\n  \
           spark --probe <kanal>          Alternatif kanalları komut satırından test et\n  \
           spark --videos <kanal>         Kanalın videolarını listele (son 90 gün + tümü)\n  \
           spark --transcript <video>     Videounun transkriptini çıkarıp kütüphaneye kaydet\n\n\
         Örnekler:\n  \
           spark\n  \
           spark --probe veritasium\n  \
           spark --videos @evrimagaci\n  \
           spark --transcript A_5xGnBny0k\n  \
           spark --transcript https://www.youtube.com/watch?v=A_5xGnBny0k\n  \
           SPARK_DEBUG=1 spark --probe mkbhd   # aday puanlama dökümü\n\n\
         Kolaj sekmesi: üye olunan kanalların son 10 videosu bento kolajı hâlinde\
         (transkriptler alıntı döşemeleriyle birleşir). Üyelikler\
         ~/.config/spark/subscriptions.json dosyasında saklanır.\n\
         Kütüphane dizini ve Dene kanalları Ayarlar sekmesinden düzenlenir\
         (~/.config/spark/settings.json)."
    );
}

fn run_gui() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("SpARK v2")
            .with_app_id("spark")
            .with_inner_size([1220.0, 840.0])
            .with_min_inner_size([1000.0, 680.0])
            .with_decorations(false)
            .with_transparent(false)
            .with_resizable(true),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "SpARK v2",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(app::SpARKApp::new(&cc.egui_ctx)))
        }),
    )
}

fn run_probe(query: &str) {
    let progress = |s: &str| eprintln!("· {s}");
    match youtube::find_alternatives(query, &progress) {
        Ok(out) => {
            println!(
                "Kaynak kanal : {} ({})",
                out.source.title, out.source.handle
            );
            println!(
                "  abone: {} | {} | id: {}",
                out.source.subs_text, out.source.videos_text, out.source.id
            );
            println!("  konu etiketleri: {:?}", out.topic_chips);
            println!("  üst kelimeler: {:?}", out.top_tokens);
            println!("  sorgular: {:?}", out.queries);
            println!("  taranan video: {:?}", out.scanned_video);
            println!("  avatar: {}", out.source.avatar_url);
            println!("  süre: {} ms", out.elapsed_ms);
            if std::env::var("SPARK_DEBUG").is_ok() {
                println!("--- aday dökümü ---");
                for d in &out.debug {
                    println!("  {d}");
                }
                println!("---");
            }
            println!("Alternatifler ({}):", out.alternatives.len());
            for (i, a) in out.alternatives.iter().enumerate() {
                println!("      avatar: {}", a.channel.avatar_url);
                println!(
                    "{:>2}. [%{:>2}] {:<42} {:<22} {:<16} ilişkili:{} konu:{}",
                    i + 1,
                    a.match_pct,
                    a.channel.title.to_string(),
                    a.channel.display_handle(),
                    a.channel.subs_text,
                    a.related_count,
                    a.from_topic,
                );
                let d = &a.channel.description;
                if !d.is_empty() {
                    println!("      {}", d.chars().take(110).collect::<String>());
                }
            }
        }
        Err(e) => {
            eprintln!("HATA: {e}");
            std::process::exit(1);
        }
    }
}

fn run_videos(query: &str) {
    let progress = |s: &str| eprintln!("· {s}");
    let res = youtube::resolve_channel(query).and_then(|ch| {
        progress(&format!("{} bulundu · videolar getiriliyor…", ch.title));
        videos::fetch_channel_videos(&ch, &progress)
    });
    match res {
        Ok(cv) => {
            println!(
                "Kanal: {} {}",
                cv.channel.title,
                cv.channel.display_handle()
            );
            println!(
                "Video sayısı: {} (devam: {})",
                cv.videos.len(),
                cv.has_more()
            );
            for (i, v) in cv.videos.iter().enumerate() {
                println!(
                    "{:>3}. {}  {:<15} {:<8} {}  [{}]",
                    i + 1,
                    date::format_date_tr(v.published.unwrap_or(0)),
                    format!("≈{}", v.published_text),
                    v.duration,
                    v.title,
                    v.id
                );
            }
            if std::env::var("SPARK_SAVE_INDEX").is_ok() {
                let settings = Settings::load();
                let topics: Vec<String> = cv.channel.keywords.iter().take(10).cloned().collect();
                match library::upsert_channel_index(
                    &settings.root_path(),
                    &cv.channel,
                    &cv.videos,
                    &topics,
                ) {
                    Ok(()) => println!("İndeks güncellendi: {}", settings.root_path().display()),
                    Err(e) => eprintln!("İndeks yazılamadı: {e}"),
                }
            }
        }
        Err(e) => {
            eprintln!("HATA: {e}");
            std::process::exit(1);
        }
    }
}

fn run_transcript(target: &str) {
    let settings = Settings::load();
    let progress = |s: &str| eprintln!("· {s}");
    let meta = match videos::fetch_video_meta(target) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("HATA: {e}");
            std::process::exit(1);
        }
    };
    let pref = settings.transcript_pref;
    let tr = match videos::fetch_transcript(&meta.id, pref, &progress) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("HATA: {e}");
            std::process::exit(1);
        }
    };
    let channel = ChannelInfo {
        id: meta.channel_id.clone(),
        title: meta.channel_title.clone(),
        handle: String::new(),
        url: format!("https://www.youtube.com/channel/{}", meta.channel_id),
        description: String::new(),
        subs_text: String::new(),
        subs: None,
        videos_text: String::new(),
        avatar_url: String::new(),
        keywords: Vec::new(),
        full_info: false,
    };
    let published_text = meta.published.map(date::format_date_tr).unwrap_or_default();
    let video = VideoItem {
        id: meta.id.clone(),
        title: meta.title.clone(),
        thumb_url: format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", meta.id),
        duration: date::format_duration(meta.duration_secs),
        duration_secs: meta.duration_secs,
        views_text: meta
            .views
            .map(|v| format!("{v} görüntüleme"))
            .unwrap_or_default(),
        views: meta.views,
        published_text: published_text.clone(),
        published: meta.published,
        exact_date: meta.published.is_some(),
    };
    match library::save_transcript(&channel, &video, &channel.keywords, &tr, &settings) {
        Ok(path) => {
            println!("Transkript kaydedildi: {}", path.display());
            println!(
                "  dil: {} ({}), segment: {}, blok: {}",
                tr.lang_label,
                if tr.auto { "otomatik" } else { "elle" },
                tr.segments.len(),
                tr.blocks(420).len()
            );
        }
        Err(e) => {
            eprintln!("HATA: {e}");
            std::process::exit(1);
        }
    }
}
