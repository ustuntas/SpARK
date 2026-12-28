//! "Videolar" sekmesi: bir kanalın videolarını günlük pencerelerle listeler,
//! transkript çıkarıp Türkçe Markdown olarak kütüphaneye kaydeder ve isteğe
//! bağlı olarak videoyu indirir.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, Rect, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, pos2, vec2,
};

use crate::date;
use crate::i18n;
use crate::images::ImageLoader;
use crate::library;
use crate::settings::Settings;
use crate::subscriptions::{self, Subscription};
use crate::text;
use crate::tf;
use crate::theme::*;
use crate::videos::{self, ChannelVideos, VideoItem};
use crate::widgets::{self, AppMsg, PillIcon, PillOpts};
use crate::youtube::{self, ChannelInfo};

const CARD_H: f32 = 112.0;
const DAYS: [(&str, Option<i64>); 5] = [
    ("1 Gün", Some(1)),
    ("7 Gün", Some(7)),
    ("30 Gün", Some(30)),
    ("90 Gün", Some(90)),
    ("Tümü", None),
];
const SORTS: [&str; 4] = ["Yeni", "Eski", "İzlenme", "Süre"];

// ---------------------------------------------------------------------------
// Durum
// ---------------------------------------------------------------------------

enum VideosPhase {
    Idle,
    Loading { stage: String, started: Instant },
    Error(String),
    Ready,
}

enum ChannelMsg {
    Stage(String),
    Done(Result<ChannelVideos, String>),
}

enum JobKind {
    Transcript,
    Download,
}

struct JobState {
    kind: JobKind,
    video_id: String,
    stage: String,
    started: Instant,
}

enum JobOutcome {
    Transcript {
        path: PathBuf,
        md: String,
        meta: String,
    },
    Downloaded {
        path: PathBuf,
    },
}

struct JobDone {
    kind: JobKind,
    video_id: String,
    title: String,
    result: Result<JobOutcome, String>,
}

enum JobMsg {
    Stage(String),
    Done(Box<JobDone>),
}

#[derive(Clone)]
enum Modal {
    Transcript {
        title: String,
        meta: String,
        path: PathBuf,
        md: String,
    },
    Message {
        title: String,
        message: String,
    },
}

#[derive(Clone, Copy)]
enum CardAction {
    OpenTranscript(usize),
    StartTranscript(usize),
    Download(usize),
    OpenDownloaded(usize),
}

pub struct VideosPage {
    input: String,
    phase: VideosPhase,
    channel: Option<ChannelInfo>,
    videos: Vec<VideoItem>,
    topics: Vec<String>,
    continuation: Option<String>,
    day: usize,
    sort: usize,
    search: String,
    saved_tr: HashMap<String, PathBuf>,
    saved_vid: HashMap<String, PathBuf>,
    rx: Option<Receiver<ChannelMsg>>,
    more_rx: Option<Receiver<Result<(Vec<VideoItem>, Option<String>), String>>>,
    job_rx: Option<Receiver<JobMsg>>,
    job: Option<JobState>,
    modal: Option<Modal>,
    focus_input: bool,
    scroll_top: bool,
    api_key: String,
    client_version: String,
    modal_guard: bool,
}

impl VideosPage {
    pub fn new() -> Self {
        Self {
            input: String::new(),
            phase: VideosPhase::Idle,
            channel: None,
            videos: Vec::new(),
            topics: Vec::new(),
            continuation: None,
            day: 4,
            sort: 0,
            search: String::new(),
            saved_tr: HashMap::new(),
            saved_vid: HashMap::new(),
            rx: None,
            more_rx: None,
            job_rx: None,
            job: None,
            modal: None,
            focus_input: false,
            scroll_top: false,
            api_key: String::new(),
            client_version: String::new(),
            modal_guard: false,
        }
    }

    pub fn focus_input(&mut self) {
        self.focus_input = true;
    }

    // -----------------------------------------------------------------------
    // İş başlatma
    // -----------------------------------------------------------------------

    fn start_fetch(&mut self, ctx: &egui::Context, settings: &Settings) {
        let query = self.input.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.phase = VideosPhase::Loading {
            stage: i18n::tr("Kanal aranıyor…").to_string(),
            started: Instant::now(),
        };
        self.modal = None;
        self.search.clear();
        self.day = 4;
        self.sort = 0;
        self.scroll_top = true;
        self.videos.clear();
        self.continuation = None;
        self.job = None;
        self.job_rx = None;
        self.more_rx = None;

        let (tx, rx) = mpsc::channel::<ChannelMsg>();
        self.rx = Some(rx);
        let ctx2 = ctx.clone();
        let root = settings.root_path();
        std::thread::spawn(move || {
            let progress = |s: &str| {
                let _ = tx.send(ChannelMsg::Stage(s.to_string()));
                ctx2.request_repaint();
            };
            let res = youtube::resolve_channel(&query).and_then(|ch| {
                progress(&tf!("{} bulundu · videolar getiriliyor…", ch.title));
                videos::fetch_channel_videos(&ch, &progress)
            });
            if let Ok(cv) = &res {
                let topics = channel_topics(&cv.channel);
                let _ = library::upsert_channel_index(&root, &cv.channel, &cv.videos, &topics);
            }
            let _ = tx.send(ChannelMsg::Done(res));
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn start_load_more(&mut self, ctx: &egui::Context) {
        if self.more_rx.is_some() {
            return;
        }
        let Some(ch) = self.channel.clone() else {
            return;
        };
        let Some(cont) = self.continuation.clone() else {
            return;
        };
        let state = ChannelVideos {
            channel: ch,
            videos: Vec::new(),
            continuation: Some(cont),
            api_key: self.api_key.clone(),
            client_version: self.client_version.clone(),
        };
        let (tx, rx) = mpsc::channel();
        self.more_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let progress = |s: &str| eprintln!("\u{00b7} {s}");
            let res = videos::fetch_more_videos(&state, &progress);
            let _ = tx.send(res);
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn start_transcript(
        &mut self,
        ctx: &egui::Context,
        settings: &Settings,
        idx: usize,
        outbox: &mut Vec<AppMsg>,
    ) {
        if self.job.is_some() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Zaten bir işlem sürüyor, lütfen bekleyin").into(),
            ));
            return;
        }
        let Some(video) = self.videos.get(idx).cloned() else {
            return;
        };
        let Some(channel) = self.channel.clone() else {
            return;
        };
        let topics = self.topics.clone();
        let settings = settings.clone();
        self.job = Some(JobState {
            kind: JobKind::Transcript,
            video_id: video.id.clone(),
            stage: i18n::tr("Transkript hazırlanıyor…").to_string(),
            started: Instant::now(),
        });
        self.modal = None;
        let (tx, rx) = mpsc::channel::<JobMsg>();
        self.job_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let tx_stage = tx.clone();
            let progress = |s: &str| {
                let _ = tx_stage.send(JobMsg::Stage(s.to_string()));
                ctx2.request_repaint();
            };
            let res = videos::fetch_transcript(&video.id, settings.transcript_pref, &progress)
                .and_then(|tr| {
                    let path = library::save_transcript(&channel, &video, &topics, &tr, &settings)?;
                    let md = std::fs::read_to_string(&path).unwrap_or_default();
                    let meta = tf!(
                        "{} · {} ({})",
                        channel.title,
                        tr.lang_label,
                        if tr.auto {
                            i18n::tr("otomatik altyazı")
                        } else {
                            i18n::tr("elle eklenmiş altyazı")
                        }
                    );
                    Ok(JobOutcome::Transcript { path, md, meta })
                });
            let _ = tx.send(JobMsg::Done(Box::new(JobDone {
                kind: JobKind::Transcript,
                video_id: video.id.clone(),
                title: video.title.clone(),
                result: res,
            })));
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn start_download(
        &mut self,
        ctx: &egui::Context,
        settings: &Settings,
        idx: usize,
        outbox: &mut Vec<AppMsg>,
    ) {
        if self.job.is_some() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Zaten bir işlem sürüyor, lütfen bekleyin").into(),
            ));
            return;
        }
        let Some(video) = self.videos.get(idx).cloned() else {
            return;
        };
        let Some(channel) = self.channel.clone() else {
            return;
        };
        let settings = settings.clone();
        self.job = Some(JobState {
            kind: JobKind::Download,
            video_id: video.id.clone(),
            stage: i18n::tr("Video indiriliyor…").to_string(),
            started: Instant::now(),
        });
        let (tx, rx) = mpsc::channel::<JobMsg>();
        self.job_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let tx_stage = tx.clone();
            let progress = |s: &str| {
                let _ = tx_stage.send(JobMsg::Stage(s.to_string()));
                ctx2.request_repaint();
            };
            let root = settings.root_path();
            let dir = library::videos_dir(&root, &channel.title);
            let res = videos::download_video(&video.id, &dir, settings.download_quality, &progress)
                .map(|path| {
                    let rel = path
                        .strip_prefix(library::channel_dir(&root, &channel.title))
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|_| path.to_string_lossy().into_owned());
                    let _ = library::mark_video(&root, &channel.title, &video.id, &rel);
                    JobOutcome::Downloaded { path }
                });
            let _ = tx.send(JobMsg::Done(Box::new(JobDone {
                kind: JobKind::Download,
                video_id: video.id.clone(),
                title: video.title.clone(),
                result: res,
            })));
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn open_transcript(&mut self, idx: usize) {
        let Some(v) = self.videos.get(idx) else {
            return;
        };
        let Some(path) = self.saved_tr.get(&v.id).cloned() else {
            return;
        };
        let channel_title = self
            .channel
            .as_ref()
            .map(|c| c.title.clone())
            .unwrap_or_default();
        match library::read_transcript(&path) {
            Ok(md) => {
                let lang = i18n::localize_meta(&md_meta(&md, "Altyazı dili").unwrap_or_default());
                let published = i18n::localize_meta(&md_meta(&md, "Yayın").unwrap_or_default());
                let mut parts: Vec<String> = vec![channel_title];
                if !published.is_empty() {
                    parts.push(published);
                }
                if !lang.is_empty() {
                    parts.push(lang);
                }
                self.modal_guard = true;
                self.modal = Some(Modal::Transcript {
                    title: v.title.clone(),
                    meta: parts.join(" · "),
                    path,
                    md,
                });
            }
            Err(e) => {
                self.modal_guard = true;
                self.modal = Some(Modal::Message {
                    title: i18n::tr("Transkript açılamadı").into(),
                    message: e,
                });
            }
        }
    }

    // -----------------------------------------------------------------------
    // Mesajları işle
    // -----------------------------------------------------------------------

    fn poll(&mut self, ctx: &egui::Context, settings: &Settings, outbox: &mut Vec<AppMsg>) {
        // Kanal listesi
        let mut chan_done: Option<Result<ChannelVideos, String>> = None;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(ChannelMsg::Stage(s)) => {
                        if let VideosPhase::Loading { stage, .. } = &mut self.phase {
                            *stage = s;
                        }
                    }
                    Ok(ChannelMsg::Done(res)) => {
                        chan_done = Some(res);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        chan_done = Some(Err(i18n::tr(
                            "Kanal isteği beklenmedik şekilde kapandı.",
                        )
                        .into()));
                        break;
                    }
                }
            }
        }
        if let Some(res) = chan_done {
            self.rx = None;
            match res {
                Ok(cv) => {
                    let root = settings.root_path();
                    self.saved_tr.clear();
                    self.saved_vid.clear();
                    if let Some(idx) = library::load_index(&root, &cv.channel.title) {
                        let cdir = library::channel_dir(&root, &cv.channel.title);
                        for r in idx.videos {
                            if let Some(rel) = r.transcript {
                                let p = cdir.join(rel);
                                if p.is_file() {
                                    self.saved_tr.insert(r.id.clone(), p);
                                }
                            }
                            if let Some(rel) = r.video {
                                let p = cdir.join(rel);
                                if p.is_file() {
                                    self.saved_vid.insert(r.id.clone(), p);
                                }
                            }
                        }
                    }
                    self.topics = channel_topics(&cv.channel);
                    self.continuation = cv.continuation.clone();
                    self.api_key = cv.api_key.clone();
                    self.client_version = cv.client_version.clone();
                    self.channel = Some(cv.channel);
                    self.videos = cv.videos;
                    self.phase = VideosPhase::Ready;
                    ctx.request_repaint();
                }
                Err(e) => {
                    self.phase = VideosPhase::Error(e);
                    ctx.request_repaint();
                }
            }
        }

        // Daha fazla yükle
        let mut more_done: Option<Result<(Vec<VideoItem>, Option<String>), String>> = None;
        if let Some(rx) = &self.more_rx {
            match rx.try_recv() {
                Ok(res) => more_done = Some(res),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    more_done = Some(Err(i18n::tr("Devam sayfası isteği kapandı.").into()));
                }
            }
        }
        if let Some(res) = more_done {
            self.more_rx = None;
            match res {
                Ok((items, next)) => {
                    let added = items.len();
                    // Aynı kimlikten varsa ekleme (tekrar edenleri ele).
                    let existing: std::collections::HashSet<String> =
                        self.videos.iter().map(|v| v.id.clone()).collect();
                    self.videos
                        .extend(items.into_iter().filter(|v| !existing.contains(&v.id)));
                    self.continuation = next;
                    let channel = self.channel.clone();
                    let topics = self.topics.clone();
                    if let Some(ch) = channel {
                        let root = settings.root_path();
                        let _ = library::upsert_channel_index(&root, &ch, &self.videos, &topics);
                    }
                    outbox.push(AppMsg::Toast(tf!("{} video daha yüklendi", added)));
                }
                Err(e) => outbox.push(AppMsg::Toast(tf!(
                    "Daha fazla video alınamadı: {}",
                    short(&e, 70)
                ))),
            }
            ctx.request_repaint();
        }

        // Transkript / indirme işi
        let mut job_done: Option<Box<JobDone>> = None;
        if let Some(rx) = &self.job_rx {
            loop {
                match rx.try_recv() {
                    Ok(JobMsg::Stage(s)) => {
                        if let Some(j) = &mut self.job {
                            j.stage = s;
                        }
                    }
                    Ok(JobMsg::Done(d)) => {
                        job_done = Some(d);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        job_done = Some(Box::new(JobDone {
                            kind: self
                                .job
                                .as_ref()
                                .map(|j| match j.kind {
                                    JobKind::Transcript => JobKind::Transcript,
                                    JobKind::Download => JobKind::Download,
                                })
                                .unwrap_or(JobKind::Transcript),
                            video_id: String::new(),
                            title: String::new(),
                            result: Err(
                                i18n::tr("Arka plan işi beklenmedik şekilde kapandı.").into()
                            ),
                        }));
                        break;
                    }
                }
            }
        }
        if let Some(done) = job_done {
            self.job_rx = None;
            self.job = None;
            match done.result {
                Ok(JobOutcome::Transcript { path, md, meta }) => {
                    self.saved_tr.insert(done.video_id.clone(), path.clone());
                    self.modal_guard = true;
                    self.modal = Some(Modal::Transcript {
                        title: done.title.clone(),
                        meta,
                        path: path.clone(),
                        md,
                    });
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("transkript.md")
                        .to_string();
                    outbox.push(AppMsg::Toast(tf!("Transkript kaydedildi: {}", name)));
                }
                Ok(JobOutcome::Downloaded { path }) => {
                    self.saved_vid.insert(done.video_id.clone(), path.clone());
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("video")
                        .to_string();
                    outbox.push(AppMsg::Toast(tf!("Video indirildi: {}", short(&name, 60))));
                }
                Err(e) => {
                    let title = match done.kind {
                        JobKind::Transcript => i18n::tr("Transkript alınamadı"),
                        JobKind::Download => i18n::tr("Video indirilemedi"),
                    };
                    self.modal_guard = true;
                    self.modal = Some(Modal::Message {
                        title: title.to_string(),
                        message: e,
                    });
                }
            }
            ctx.request_repaint();
        }
    }

    // -----------------------------------------------------------------------
    // Ekran
    // -----------------------------------------------------------------------

    pub fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        full: Rect,
        images: &mut ImageLoader,
        settings: &Settings,
        subs: &[Subscription],
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx, settings, outbox);
        let painter = ui.painter().clone();
        let p = pal();

        // Üst satır: kanal arama çubuğu
        let bar_w = (area.width() * 0.46).clamp(420.0, 580.0);
        let bar_rect = Rect::from_min_size(pos2(area.left(), area.top()), vec2(bar_w, 46.0));
        let loading = matches!(self.phase, VideosPhase::Loading { .. });
        let submitted = widgets::pill_input(
            ui,
            bar_rect,
            &mut self.input,
            PillOpts {
                id: "vid-input",
                hint: i18n::tr("Kanal adı, @handle ya da kanal bağlantısı…"),
                button: Some(i18n::tr("Videoları getir")),
                icon: PillIcon::Search,
                loading,
                font_size: 14.0,
            },
            self.focus_input,
        );
        self.focus_input = false;
        if submitted && !loading {
            if self.input.trim().is_empty() {
                outbox.push(AppMsg::Toast(
                    i18n::tr("Bir kanal adı ya da bağlantı yazın").into(),
                ));
                self.focus_input = true;
            } else {
                self.start_fetch(&ctx, settings);
            }
        }

        // Sağ üst: aktif kanal özeti
        if let (VideosPhase::Ready, Some(ch)) = (&self.phase, &self.channel) {
            let right_txt = format!(
                "{} · {} · {}",
                ch.title,
                i18n::localize_stat(&ch.subs_text),
                i18n::localize_stat(&ch.videos_text)
            );
            let g = widgets::g_elide(
                &painter,
                &right_txt,
                font_regular(12.5),
                p.text_muted,
                area.width() - bar_w - 24.0,
            );
            let gw = g.size().x;
            painter.galley(
                pos2(area.right() - gw, area.top() + 23.0 - g.size().y * 0.5),
                g,
                p.text_muted,
            );
        }

        let content = Rect::from_min_max(pos2(area.left(), area.top() + 46.0 + 8.0), area.max);
        match &self.phase {
            VideosPhase::Idle => self.ui_idle(ui, content, settings),
            VideosPhase::Loading { stage, started } => {
                let stage = stage.clone();
                let started = *started;
                self.ui_loading(ui, content, &stage, started);
                ctx.request_repaint_after(Duration::from_millis(40));
            }
            VideosPhase::Error(msg) => {
                let msg = msg.clone();
                self.ui_error(ui, content, &msg, settings, outbox);
            }
            VideosPhase::Ready => self.ui_ready(ui, content, images, settings, subs, outbox),
        }

        self.ui_modal(&ctx, full, outbox);
    }

    // -----------------------------------------------------------------------
    // Boş durum
    // -----------------------------------------------------------------------

    fn ui_idle(&mut self, ui: &mut Ui, area: Rect, settings: &Settings) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let content_w = area.width().min(780.0);
        let mut y = area.top() + ((area.height() - 470.0) * 0.36).max(6.0);
        let cx = area.center().x;
        let mut start_sample: Option<String> = None;

        // Logo
        let logo = Rect::from_center_size(pos2(cx, y + 32.0), vec2(64.0, 64.0));
        paint_glow(&painter, logo.center(), 132.0, p.accent, 0.22);
        gradient_pill(&painter, logo, 20.0, p.accent, p.accent_2);
        widgets::paint_video_icon(&painter, logo.center(), 26.0, p.on_accent);
        y += 64.0 + 22.0;

        // Başlık
        let tg = widgets::g_wrap_centered(
            &painter,
            i18n::tr("Kanalın videolarını keşfet"),
            font_xbold(27.0),
            p.text_primary,
            content_w,
            1,
        );
        painter.galley(pos2(cx, y), tg.clone(), p.text_primary);
        y += tg.size().y + 10.0;
        let ul = Rect::from_min_size(pos2(cx - 34.0, y), vec2(68.0, 4.0));
        gradient_pill(&painter, ul, 2.0, p.accent, p.accent_2);
        y += 4.0 + 16.0;

        // Alt açıklama
        let sub = i18n::tr(
            "Bir kanal adı ya da @handle yazın; videoları 1, 7, 30 ve 90 günlük pencerelerde listeleyin, seçtiğiniz videonun transkriptini Türkçe Markdown dosyası olarak kütüphanenize kaydedin.",
        );
        let sg = widgets::g_wrap_centered(
            &painter,
            sub,
            font_regular(14.0),
            p.text_secondary,
            content_w.min(680.0),
            3,
        );
        painter.galley(pos2(cx, y), sg.clone(), p.text_secondary);
        y += sg.size().y + 18.0;

        // "Dene:" + örnek çipler (Ayarlar → Dene kanalları)
        let samples: Vec<String> = settings
            .samples
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !samples.is_empty() {
            let chip_font = font_semi(12.5);
            let label = i18n::tr("Dene:");
            let lw = measure_text(&painter, label, font_regular(12.5)).x;
            let chip_h = 34.0;
            let widths: Vec<f32> = samples
                .iter()
                .map(|s| measure_text(&painter, s, chip_font.clone()).x + 26.0)
                .collect();
            let gap = 8.0;
            let total: f32 =
                lw + 10.0 + widths.iter().sum::<f32>() + gap * (samples.len() as f32 - 1.0);
            let mut x = cx - total * 0.5;
            let cy = y + chip_h * 0.5;
            painter.text(
                pos2(x, cy),
                Align2::LEFT_CENTER,
                label,
                font_regular(12.5),
                p.text_muted,
            );
            x += lw + 10.0;
            for (i, s) in samples.iter().enumerate() {
                let r = Rect::from_min_size(pos2(x, y), vec2(widths[i], chip_h));
                let cid = format!("vid-sample-{i}");
                if widgets::chip_button(ui, r, s.as_str(), &cid, 12.5) {
                    start_sample = Some(s.clone());
                }
                x += widths[i] + gap;
            }
        }
        y += 34.0 + 26.0;

        // Üç özellik kartı
        let cards = [
            (
                "01",
                i18n::tr("Günlük filtreler"),
                i18n::tr("1 / 7 / 30 / 90 gün ve tümü"),
                p.accent,
            ),
            (
                "02",
                i18n::tr("Transkript kaydı"),
                i18n::tr("Türkçe Markdown dosyası"),
                p.accent_2,
            ),
            (
                "03",
                i18n::tr("Kütüphanede ara"),
                i18n::tr("Başlık, konu ve tarihe göre"),
                p.accent_purple,
            ),
        ];
        let cw = ((content_w.min(720.0) - 24.0) / 3.0).floor();
        let x0 = cx - (cw * 3.0 + 24.0) * 0.5;
        for (i, (num, title, desc, accent)) in cards.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + i as f32 * (cw + 12.0), y), vec2(cw, 88.0));
            widgets::card(&painter, r, 16, p.surface, p.stroke_soft);
            let ic = Rect::from_min_size(pos2(r.left() + 16.0, r.top() + 16.0), vec2(34.0, 34.0));
            painter.rect_filled(ic, CornerRadius::same(10), with_alpha(*accent, 0.14));
            painter.text(
                ic.center(),
                Align2::CENTER_CENTER,
                *num,
                font_xbold(12.0),
                lerp_color(*accent, p.text_primary, 0.35),
            );
            painter.text(
                pos2(r.left() + 60.0, r.top() + 24.0),
                Align2::LEFT_CENTER,
                *title,
                font_semi(13.5),
                p.text_primary,
            );
            painter.text(
                pos2(r.left() + 60.0, r.top() + 44.0),
                Align2::LEFT_CENTER,
                *desc,
                font_regular(11.5),
                p.text_muted,
            );
        }
        y += 88.0 + 22.0;

        // Kütüphane dizini bilgisi
        let root = settings.root_dir.clone();
        let info = tf!("Kütüphane klasörü: {}", root);
        let ig = widgets::g_elide(&painter, &info, font_regular(11.5), p.text_faint, content_w);
        painter.galley(pos2(cx - ig.size().x * 0.5, y), ig, p.text_faint);

        if let Some(s) = start_sample {
            self.input = s;
            self.start_fetch(&ctx, settings);
            ctx.request_repaint();
        }
    }

    // -----------------------------------------------------------------------
    // Yükleniyor iskeleti
    // -----------------------------------------------------------------------

    fn ui_loading(&mut self, ui: &mut Ui, area: Rect, stage: &str, started: Instant) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let cx = area.center().x;

        // Başlık: spinner + aşama + süre
        paint_glow(&painter, pos2(cx, area.top() + 26.0), 90.0, p.accent, 0.16);
        paint_spinner(
            &painter,
            pos2(cx - 120.0, area.top() + 26.0),
            13.0,
            ctx.input(|i| i.time) as f32,
            p.accent,
        );
        painter.text(
            pos2(cx + 12.0, area.top() + 22.0),
            Align2::CENTER_CENTER,
            stage,
            font_semi(15.0),
            p.text_primary,
        );
        let sub = tf!(
            "Kanal ve video listesi hazırlanıyor · {} sn",
            format!("{:.1}", started.elapsed().as_secs_f32())
        );
        painter.text(
            pos2(cx, area.top() + 46.0),
            Align2::CENTER_CENTER,
            sub,
            font_regular(12.0),
            p.text_muted,
        );

        let pulse = 0.5 + 0.5 * (ctx.input(|i| i.time) as f32 * 2.2).sin();
        let bar = lerp_color(p.skeleton_a, p.skeleton_b, pulse * 0.85);
        let bar2 = lerp_color(p.skeleton_card, bar, 0.55);

        let mut y = area.top() + 78.0;

        // Kanal özeti iskeleti
        let av = Rect::from_center_size(pos2(area.left() + 20.0, y + 22.0), vec2(40.0, 40.0));
        painter.circle_filled(av.center(), 20.0, bar);
        painter.rect_filled(
            Rect::from_min_size(pos2(area.left() + 52.0, y + 8.0), vec2(190.0, 14.0)),
            CornerRadius::same(7),
            bar,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(area.left() + 52.0, y + 28.0), vec2(300.0, 10.0)),
            CornerRadius::same(5),
            bar2,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(area.right() - 210.0, y + 12.0), vec2(210.0, 12.0)),
            CornerRadius::same(6),
            bar2,
        );
        y += 56.0 + 10.0;

        // Filtre satırı iskeleti
        painter.rect_filled(
            Rect::from_min_size(pos2(area.left(), y), vec2(390.0, 38.0)),
            CornerRadius::same(12),
            p.surface_inset,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(area.left() + 404.0, y), vec2(300.0, 38.0)),
            CornerRadius::same(12),
            p.surface_inset,
        );
        painter.rect_filled(
            Rect::from_min_size(
                pos2(area.left() + 718.0, y),
                vec2(area.width() - 718.0, 38.0),
            ),
            CornerRadius::same(19),
            p.surface_inset,
        );
        y += 38.0 + 16.0;

        // Video kartı iskeletleri
        let mut i = 0;
        while y + CARD_H <= area.bottom() - 4.0 && i < 5 {
            let r = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), CARD_H));
            widgets::card(&painter, r, 16, p.skeleton_card, p.stroke_soft);
            let th = Rect::from_min_size(pos2(r.left() + 14.0, r.top() + 11.0), vec2(160.0, 90.0));
            painter.rect_filled(th, CornerRadius::same(12), bar);
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(th.right() + 16.0, r.top() + 18.0),
                    vec2((r.width() * 0.42).min(420.0), 15.0),
                ),
                CornerRadius::same(7),
                bar,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(th.right() + 16.0, r.top() + 44.0),
                    vec2((r.width() * 0.24).min(220.0), 11.0),
                ),
                CornerRadius::same(5),
                bar2,
            );
            painter.rect_filled(
                Rect::from_min_size(pos2(th.right() + 16.0, r.top() + 72.0), vec2(128.0, 22.0)),
                CornerRadius::same(11),
                bar2,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(r.right() - 16.0 - 134.0, r.top() + 14.0),
                    vec2(134.0, 34.0),
                ),
                CornerRadius::same(17),
                bar2,
            );
            y += CARD_H + 10.0;
            i += 1;
        }
    }

    // -----------------------------------------------------------------------
    // Hata
    // -----------------------------------------------------------------------

    fn ui_error(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        message: &str,
        settings: &Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let w = area.width().min(640.0);
        let msg_g = widgets::g_wrap_centered(
            &painter,
            message,
            font_regular(13.0),
            p.text_secondary,
            w - 80.0,
            4,
        );
        let mh = msg_g.size().y;
        let card_h = 150.0 + mh + 30.0 + 42.0 + 28.0;
        let top = area.top() + ((area.height() - card_h) * 0.30).max(0.0);
        let card = Rect::from_min_size(pos2(area.center().x - w * 0.5, top), vec2(w, card_h));
        let cx = card.center().x;

        painter.rect_filled(card, CornerRadius::same(24), p.surface);
        painter.rect_stroke(
            card,
            CornerRadius::same(24),
            Stroke::new(1.0, p.stroke_soft),
            StrokeKind::Inside,
        );

        let ic = pos2(cx, card.top() + 54.0);
        let ir = Rect::from_center_size(ic, vec2(58.0, 58.0));
        painter.rect_filled(ir, CornerRadius::same(29), with_alpha(p.accent, 0.14));
        painter.rect_stroke(
            ir,
            CornerRadius::same(29),
            Stroke::new(1.0, with_alpha(p.accent, 0.40)),
            StrokeKind::Inside,
        );
        painter.text(
            ic,
            Align2::CENTER_CENTER,
            "!",
            font_xbold(26.0),
            p.accent_text,
        );

        painter.text(
            pos2(cx, card.top() + 112.0),
            Align2::CENTER_CENTER,
            i18n::tr("Videolar getirilemedi"),
            font_xbold(21.0),
            p.text_primary,
        );
        painter.galley(pos2(cx, card.top() + 136.0), msg_g, p.text_secondary);
        painter.text(
            pos2(cx, card.top() + 136.0 + mh + 14.0),
            Align2::CENTER_CENTER,
            i18n::tr("Kanal adını veya tam kanal bağlantısını kontrol edip yeniden deneyin."),
            font_regular(11.5),
            p.text_muted,
        );
        let btn = Rect::from_min_size(
            pos2(cx - 86.0, card.top() + 136.0 + mh + 30.0),
            vec2(172.0, 42.0),
        );
        if widgets::primary_button(ui, btn, i18n::tr("Tekrar dene"), "vid-retry", true, 13.5) {
            if !self.input.trim().is_empty() {
                self.start_fetch(&ctx, settings);
            } else {
                outbox.push(AppMsg::Toast(
                    i18n::tr("Bir kanal adı ya da bağlantı yazın").into(),
                ));
                self.focus_input = true;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Sonuçlar
    // -----------------------------------------------------------------------

    fn filtered(&self) -> Vec<usize> {
        let now = date::unix_now();
        let limit = DAYS
            .get(self.day)
            .and_then(|d| d.1)
            .map(|d| now - d * 86_400);
        let q = text::fold_tr(self.search.trim());
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let chan_title = self
            .channel
            .as_ref()
            .map(|c| c.title.as_str())
            .unwrap_or("");
        let topics = self.topics.join(" ");
        let mut list: Vec<usize> = self
            .videos
            .iter()
            .enumerate()
            .filter(|(_, v)| {
                if let Some(lim) = limit {
                    match v.published {
                        Some(ts) if ts >= lim => {}
                        _ => return false,
                    }
                }
                if tokens.is_empty() {
                    return true;
                }
                let hay = text::fold_tr(&format!("{} {} {}", v.title, chan_title, topics));
                tokens.iter().all(|t| hay.contains(t))
            })
            .map(|(i, _)| i)
            .collect();
        match self.sort {
            1 => list.sort_by(|&a, &b| {
                let va = &self.videos[a];
                let vb = &self.videos[b];
                (va.published.is_none(), va.published.unwrap_or(i64::MAX))
                    .cmp(&(vb.published.is_none(), vb.published.unwrap_or(i64::MAX)))
            }),
            2 => list.sort_by(|&a, &b| {
                self.videos[b]
                    .views
                    .unwrap_or(0)
                    .cmp(&self.videos[a].views.unwrap_or(0))
            }),
            3 => list.sort_by(|&a, &b| {
                self.videos[b]
                    .duration_secs
                    .cmp(&self.videos[a].duration_secs)
            }),
            _ => list.sort_by(|&a, &b| {
                let va = &self.videos[a];
                let vb = &self.videos[b];
                (
                    va.published.is_none(),
                    std::cmp::Reverse(va.published.unwrap_or(i64::MIN)),
                )
                    .cmp(&(
                        vb.published.is_none(),
                        std::cmp::Reverse(vb.published.unwrap_or(i64::MIN)),
                    ))
            }),
        }
        list
    }

    fn ui_ready(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        images: &mut ImageLoader,
        settings: &Settings,
        subs: &[Subscription],
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let Some(ch) = self.channel.clone() else {
            return;
        };

        let mut y = area.top();

        // --- Kanal özeti şeridi ---------------------------------------------
        let avatar_rect = Rect::from_min_size(pos2(area.left(), y + 8.0), vec2(38.0, 38.0));
        let avatar_tex = images.avatar(&ch.avatar_url);
        paint_avatar(
            &painter,
            avatar_rect,
            avatar_tex.as_ref(),
            &ch.title,
            with_alpha(p.accent, 0.55),
        );
        let tx = avatar_rect.right() + 12.0;
        let name_w = measure_text(&painter, &ch.title, font_semi(15.5)).x;
        painter.text(
            pos2(tx, y + 16.0),
            Align2::LEFT_CENTER,
            &ch.title,
            font_semi(15.5),
            p.text_primary,
        );
        if !ch.handle.is_empty() {
            painter.text(
                pos2(tx + name_w + 10.0, y + 16.0),
                Align2::LEFT_CENTER,
                ch.display_handle(),
                font_regular(12.0),
                p.cyan_text,
            );
        }
        // Alt satır: istatistik + konu etiketleri
        let mut meta_parts: Vec<String> = Vec::new();
        if !ch.subs_text.is_empty() {
            meta_parts.push(i18n::localize_stat(&ch.subs_text));
        }
        if !ch.videos_text.is_empty() {
            meta_parts.push(i18n::localize_stat(&ch.videos_text));
        }
        if !self.topics.is_empty() {
            meta_parts.push(
                self.topics
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
            );
        }
        let meta = meta_parts.join("  ·  ");
        let mg = widgets::g_elide(
            &painter,
            &meta,
            font_regular(11.5),
            p.text_muted,
            area.width() - 340.0,
        );
        painter.galley(pos2(tx, y + 33.0), mg, p.text_muted);
        // Sağda: kütüphane sayacı + üyelik düğmesi
        let sub_rect = Rect::from_min_size(pos2(area.right() - 104.0, y + 7.0), vec2(104.0, 30.0));
        let subscribed = subscriptions::contains(subs, &ch);
        if widgets::sub_button(ui, sub_rect, "vid-channel-sub", subscribed, 11.5) {
            outbox.push(AppMsg::ToggleSubscription(Box::new(ch.clone())));
        }
        let saved_txt = tf!(
            "Kütüphanede: {} transkript · {} video",
            self.saved_tr.len(),
            self.saved_vid.len()
        );
        painter.text(
            pos2(sub_rect.left() - 12.0, y + 22.0),
            Align2::RIGHT_CENTER,
            saved_txt,
            font_regular(11.5),
            p.text_muted,
        );
        y += 54.0 + 10.0;

        // --- Filtre satırı ---------------------------------------------------
        let row_h = 40.0;
        let day_w = 388.0;
        let day_rect = Rect::from_min_size(pos2(area.left(), y), vec2(day_w, row_h));
        let day_labels: Vec<&str> = DAYS.iter().map(|d| i18n::tr(d.0)).collect();
        if let Some(i) = widgets::segmented(ui, day_rect, &day_labels, self.day, "vid-day", 12.5)
            && i != self.day
        {
            self.day = i;
            self.scroll_top = true;
        }
        let sort_w = 296.0;
        let sort_rect = Rect::from_min_size(pos2(day_rect.right() + 10.0, y), vec2(sort_w, row_h));
        let sort_labels: Vec<&str> = SORTS.iter().map(|s| i18n::tr(s)).collect();
        if let Some(i) =
            widgets::segmented(ui, sort_rect, &sort_labels, self.sort, "vid-sort", 12.5)
            && i != self.sort
        {
            self.sort = i;
            self.scroll_top = true;
        }
        let search_rect = Rect::from_min_size(
            pos2(sort_rect.right() + 10.0, y),
            vec2(area.right() - (sort_rect.right() + 10.0), row_h),
        );
        widgets::pill_input(
            ui,
            search_rect,
            &mut self.search,
            PillOpts {
                id: "vid-search",
                hint: i18n::tr("Başlık veya konu ara…"),
                button: None,
                icon: PillIcon::Search,
                loading: false,
                font_size: 13.0,
            },
            false,
        );
        y += row_h + 14.0;

        // --- Liste -----------------------------------------------------------
        let list_area = Rect::from_min_max(pos2(area.left(), y), pos2(area.right(), area.bottom()));
        let filtered = self.filtered();
        if filtered.is_empty() {
            let (title, hint) = if self.videos.is_empty() {
                (
                    i18n::tr("Bu kanalda video bulunamadı"),
                    i18n::tr("Kanalda hiç video yok ya da liste alınamadı."),
                )
            } else if !self.search.trim().is_empty() {
                (
                    i18n::tr("Aramayla eşleşen video yok"),
                    i18n::tr("Farklı bir başlık ya da konu deneyin."),
                )
            } else {
                (
                    i18n::tr("Bu aralıkta video yok"),
                    i18n::tr(
                        "Daha geniş bir gün aralığı seçebilir ya da \"Tümü\"ne bakabilirsiniz.",
                    ),
                )
            };
            let cw = list_area.width().min(540.0);
            let card = Rect::from_min_size(
                pos2(list_area.center().x - cw * 0.5, list_area.top() + 40.0),
                vec2(cw, 128.0),
            );
            widgets::card(&painter, card, 18, p.surface, p.stroke_soft);
            painter.text(
                pos2(card.center().x, card.top() + 48.0),
                Align2::CENTER_CENTER,
                title,
                font_semi(15.0),
                p.text_primary,
            );
            let g = widgets::g_wrap_centered(
                &painter,
                hint,
                font_regular(12.5),
                p.text_muted,
                cw - 48.0,
                2,
            );
            painter.galley(pos2(card.center().x, card.top() + 72.0), g, p.text_muted);
            return;
        }

        let total = self.videos.len();
        let job_id = self.job.as_ref().map(|j| j.video_id.clone());
        let job_stage = self.job.as_ref().map(|j| j.stage.clone());
        let job_is_download = self
            .job
            .as_ref()
            .map(|j| matches!(j.kind, JobKind::Download))
            .unwrap_or(false);
        let has_more = self.continuation.is_some();
        let more_loading = self.more_rx.is_some();
        let mut scroll_to_top = self.scroll_top;
        self.scroll_top = false;
        let mut actions: Vec<CardAction> = Vec::new();
        let mut load_more_clicked = false;
        let mut open_urls: Vec<(String, String)> = Vec::new();

        {
            let videos = &self.videos;
            let saved_tr = &self.saved_tr;
            let saved_vid = &self.saved_vid;
            let topics = &self.topics;
            let job_id = job_id.as_deref();
            let job_stage = job_stage.as_deref();
            let filtered_ref = &filtered;
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(list_area)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    let mut sa = egui::ScrollArea::vertical()
                        .id_salt("spark-videos")
                        .auto_shrink([false, false]);
                    if scroll_to_top {
                        sa = sa.vertical_scroll_offset(0.0);
                        scroll_to_top = false;
                    }
                    sa.show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
                        let avail_w = ui.available_width();
                        for &vi in filtered_ref.iter() {
                            let v = &videos[vi];
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(avail_w, CARD_H), Sense::hover());
                            let stage_for_video = if job_id == Some(v.id.as_str()) {
                                job_stage
                            } else {
                                None
                            };
                            if let Some(act) = paint_video_card(
                                ui,
                                rect,
                                &resp,
                                images,
                                v,
                                vi,
                                saved_tr.get(&v.id),
                                saved_vid.get(&v.id),
                                stage_for_video,
                                job_is_download,
                                topics,
                                &mut open_urls,
                            ) {
                                actions.push(act);
                            }
                        }
                        // Alt: "Daha fazla yükle"
                        if has_more {
                            ui.add_space(2.0);
                            let bw = 190.0;
                            let (slot, _) =
                                ui.allocate_exact_size(vec2(avail_w, 38.0), Sense::hover());
                            let btn = Rect::from_min_size(
                                pos2((avail_w - bw) * 0.5, slot.top()),
                                vec2(bw, 38.0),
                            );
                            let label = if more_loading {
                                i18n::tr("Yükleniyor…")
                            } else {
                                i18n::tr("Daha fazla yükle")
                            };
                            if widgets::subtle_button(
                                ui,
                                btn,
                                label,
                                "vid-more",
                                false,
                                !more_loading,
                                12.5,
                            ) {
                                load_more_clicked = true;
                            }
                        }
                        ui.add_space(10.0);
                    });
                },
            );
        }

        for (url, toast) in open_urls {
            outbox.push(AppMsg::OpenUrl(url, toast));
        }
        for act in actions {
            match act {
                CardAction::OpenTranscript(i) => self.open_transcript(i),
                CardAction::StartTranscript(i) => self.start_transcript(&ctx, settings, i, outbox),
                CardAction::Download(i) => self.start_download(&ctx, settings, i, outbox),
                CardAction::OpenDownloaded(i) => {
                    if let Some(v) = self.videos.get(i)
                        && let Some(path) = self.saved_vid.get(&v.id)
                    {
                        library::open_path(path);
                    }
                }
            }
        }
        if load_more_clicked {
            self.start_load_more(&ctx);
        }

        // Alt bilgi satırı
        let foot_y = area.bottom() - 2.0;
        let shown = filtered.len();
        let total_label = i18n::count(total, "video", "video", "videos");
        let info = if shown == total {
            total_label
        } else {
            format!("{shown} / {total_label}")
        };
        painter.text(
            pos2(area.left() + 2.0, foot_y),
            Align2::LEFT_BOTTOM,
            info,
            font_regular(10.5),
            p.text_faint,
        );
        if self
            .job
            .as_ref()
            .map(|j| j.kind_is_transcript())
            .unwrap_or(false)
        {
            let j = self.job.as_ref().unwrap();
            painter.text(
                pos2(area.right(), foot_y),
                Align2::RIGHT_BOTTOM,
                tf!(
                    "İşlem sürüyor: {} · {} sn",
                    j.stage,
                    format!("{:.0}", j.started.elapsed().as_secs_f32())
                ),
                font_regular(10.5),
                p.text_muted,
            );
        }
    }

    // -----------------------------------------------------------------------
    // Modal (transkript görüntüleyici / mesaj)
    // -----------------------------------------------------------------------

    fn ui_modal(&mut self, ctx: &egui::Context, full: Rect, outbox: &mut Vec<AppMsg>) {
        let guard = std::mem::take(&mut self.modal_guard);
        let Some(modal) = self.modal.clone() else {
            return;
        };
        match modal {
            Modal::Transcript {
                title,
                meta,
                path,
                md,
            } => {
                let w = (full.width() - 200.0).clamp(620.0, 900.0);
                let h = (full.height() - 130.0).clamp(360.0, 650.0);
                let card = Rect::from_center_size(full.center(), vec2(w, h));
                let mut close_clicked = false;
                let closed = widgets::modal(ctx, "vid-modal-tr", full, card, |ui, local| {
                    let p = pal();
                    let pr = ui.painter().clone();
                    let w = local.width();
                    let h = local.height();

                    // Başlık + meta
                    let tg = widgets::g_wrap(
                        &pr,
                        &title,
                        font_xbold(18.0),
                        p.text_primary,
                        w - 120.0,
                        2,
                    );
                    pr.galley(pos2(28.0, 20.0), tg.clone(), p.text_primary);
                    let meta_y = 20.0 + tg.size().y + 4.0;
                    let mg =
                        widgets::g_elide(&pr, &meta, font_regular(11.5), p.text_muted, w - 120.0);
                    pr.galley(pos2(28.0, meta_y), mg, p.text_muted);
                    let file_line = tf!(
                        "Kütüphane: {}/{}",
                        path.parent()
                            .and_then(|x| x.file_name())
                            .and_then(|x| x.to_str())
                            .unwrap_or("transkriptler"),
                        path.file_name().and_then(|x| x.to_str()).unwrap_or("")
                    );
                    let fg = widgets::g_elide(
                        &pr,
                        &file_line,
                        font_regular(11.0),
                        p.text_faint,
                        w - 120.0,
                    );
                    pr.galley(pos2(28.0, meta_y + 16.0), fg, p.text_faint);

                    // Kapat (X)
                    let x_btn = Rect::from_min_size(pos2(w - 24.0 - 34.0, 18.0), vec2(34.0, 34.0));
                    if widgets::icon_button(ui, x_btn, "vid-modal-tr-x", true, |pt, c, color| {
                        pt.line_segment(
                            [c + vec2(-6.0, -6.0), c + vec2(6.0, 6.0)],
                            Stroke::new(1.8, color),
                        );
                        pt.line_segment(
                            [c + vec2(6.0, -6.0), c + vec2(-6.0, 6.0)],
                            Stroke::new(1.8, color),
                        );
                    }) {
                        close_clicked = true;
                    }

                    // Ayraç + düğmeler
                    let div_y = 96.0;
                    pr.line_segment(
                        [pos2(24.0, div_y), pos2(w - 24.0, div_y)],
                        Stroke::new(1.0, p.stroke_soft),
                    );
                    let b1 = Rect::from_min_size(pos2(28.0, div_y + 12.0), vec2(118.0, 34.0));
                    if widgets::subtle_button(
                        ui,
                        b1,
                        i18n::tr("Dosyayı aç"),
                        "vid-modal-open",
                        true,
                        true,
                        12.0,
                    ) {
                        library::open_path(&path);
                    }
                    let b2 = Rect::from_min_size(pos2(154.0, div_y + 12.0), vec2(146.0, 34.0));
                    if widgets::subtle_button(
                        ui,
                        b2,
                        i18n::tr("Klasörde göster"),
                        "vid-modal-reveal",
                        false,
                        true,
                        12.0,
                    ) {
                        library::reveal_in_file_manager(&path);
                    }
                    let lang_note =
                        i18n::count(md.split_whitespace().count(), "kelime", "word", "words");
                    pr.text(
                        pos2(w - 28.0, div_y + 29.0),
                        Align2::RIGHT_CENTER,
                        lang_note,
                        font_regular(11.5),
                        p.text_muted,
                    );

                    // Kaydırılabilir transkript
                    let scroll_rect =
                        Rect::from_min_max(pos2(0.0, div_y + 58.0), pos2(w, h - 12.0));
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(scroll_rect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("vid-tr-scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let blocks = widgets::md_blocks(ui.painter(), &md, w - 56.0);
                                    let total: f32 = blocks.iter().map(|b| b.height()).sum();
                                    let (rect, _) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), total + 24.0),
                                        Sense::hover(),
                                    );
                                    let origin = rect.left_top() + vec2(28.0, 0.0);
                                    let clip = ui.clip_rect();
                                    widgets::paint_md_blocks(ui.painter(), &blocks, origin, clip);
                                });
                        },
                    );
                });
                if (closed && !guard) || close_clicked {
                    self.modal = None;
                    outbox.push(AppMsg::Toast(i18n::tr("Transkript kapatıldı").into()));
                }
            }
            Modal::Message { title, message } => {
                let w = 560.0_f32.min(full.width() - 80.0);
                let measure_painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    Id::unique(("vid-msg", "measure")),
                ));
                let mg = widgets::g_wrap_centered(
                    &measure_painter,
                    &message,
                    font_regular(13.0),
                    pal().text_secondary,
                    w - 80.0,
                    6,
                );
                let mh = mg.size().y;
                let card_h = 150.0 + mh + 30.0 + 42.0 + 28.0;
                let card = Rect::from_center_size(full.center(), vec2(w, card_h));
                let mut close_clicked = false;
                let closed = widgets::modal(ctx, "vid-modal-msg", full, card, |ui, local| {
                    let p = pal();
                    let pr = ui.painter().clone();
                    let cx = local.center().x;
                    let ic = pos2(cx, 56.0);
                    let ir = Rect::from_center_size(ic, vec2(56.0, 56.0));
                    pr.rect_filled(ir, CornerRadius::same(28), with_alpha(p.accent, 0.14));
                    pr.rect_stroke(
                        ir,
                        CornerRadius::same(28),
                        Stroke::new(1.0, with_alpha(p.accent, 0.40)),
                        StrokeKind::Inside,
                    );
                    pr.text(
                        ic,
                        Align2::CENTER_CENTER,
                        "!",
                        font_xbold(25.0),
                        p.accent_text,
                    );
                    pr.text(
                        pos2(cx, 112.0),
                        Align2::CENTER_CENTER,
                        &title,
                        font_xbold(19.0),
                        p.text_primary,
                    );
                    pr.galley(pos2(cx, 136.0), mg.clone(), p.text_secondary);
                    let btn =
                        Rect::from_min_size(pos2(cx - 70.0, 136.0 + mh + 30.0), vec2(140.0, 40.0));
                    if widgets::primary_button(
                        ui,
                        btn,
                        i18n::tr("Kapat"),
                        "vid-msg-close",
                        true,
                        13.0,
                    ) {
                        close_clicked = true;
                    }
                });
                if (closed && !guard) || close_clicked {
                    self.modal = None;
                }
            }
        }
    }
}

impl JobState {
    fn kind_is_transcript(&self) -> bool {
        matches!(self.kind, JobKind::Transcript)
    }
}

// yardımcı: JobState'e api_key alanları gerekmiyor; VideosPage'te tutulur.

fn channel_topics(channel: &ChannelInfo) -> Vec<String> {
    channel.keywords.iter().take(10).cloned().collect()
}

fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>() + "…"
    }
}

fn md_meta(md: &str, key: &str) -> Option<String> {
    let pat = format!("**{key}:**");
    for line in md.lines().take(40) {
        if let Some(i) = line.find(&pat) {
            let rest = line[i + pat.len()..].trim().to_string();
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn paint_video_card(
    ui: &mut Ui,
    rect: Rect,
    resp: &egui::Response,
    images: &mut ImageLoader,
    v: &VideoItem,
    idx: usize,
    saved_tr: Option<&PathBuf>,
    saved_vid: Option<&PathBuf>,
    job_stage: Option<&str>,
    job_is_download: bool,
    topics: &[String],
    open_urls: &mut Vec<(String, String)>,
) -> Option<CardAction> {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let t = ctx.animate_bool_with_time(
        Id::unique(("vid-card", v.id.as_str())),
        resp.hovered(),
        0.13,
    );
    let bg = lerp_color(p.surface, p.card_hover, t);
    let border = lerp_color(p.stroke_soft, with_alpha(p.accent, 0.45), t);
    widgets::card(&painter, rect, 16, bg, border);

    let mut action: Option<CardAction> = None;

    // --- Küçük resim -------------------------------------------------------
    let thumb = Rect::from_min_size(
        pos2(rect.left() + 14.0, rect.top() + 11.0),
        vec2(160.0, 90.0),
    );
    let tex = images.thumb(&v.thumb_url);
    let mut thumb_clicked = false;
    if let Some(tex) = tex {
        let img = egui::Image::new(egui::load::SizedTexture::new(tex.id(), thumb.size()))
            .corner_radius(CornerRadius::same(12))
            .sense(Sense::click());
        let r = ui.put(thumb, img);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            thumb_clicked = true;
        }
    } else {
        widgets::card(&painter, thumb, 12, p.skeleton_card, p.stroke_soft);
        widgets::paint_play_icon(
            &painter,
            thumb.center(),
            22.0,
            with_alpha(p.text_muted, 0.75),
        );
        let r = ui.interact(
            thumb,
            Id::unique(("vid-thumb", v.id.as_str())),
            Sense::click(),
        );
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            thumb_clicked = true;
        }
    }
    if thumb_clicked {
        open_urls.push((
            library::transcript_url(&v.id),
            tf!("{} · YouTube'da açılıyor", short(&v.title, 48)),
        ));
    }
    // Süre rozeti
    if !v.duration.is_empty() {
        let f = font_semi(10.5);
        let tw = measure_text(&painter, &v.duration, f.clone()).x;
        let br = Rect::from_min_size(
            pos2(
                thumb.right() - 7.0 - (tw + 14.0),
                thumb.bottom() - 7.0 - 19.0,
            ),
            vec2(tw + 14.0, 19.0),
        );
        pill(
            &painter,
            br,
            Color32::from_rgba_unmultiplied(6, 8, 14, 205),
            None,
        );
        painter.text(
            br.center(),
            Align2::CENTER_CENTER,
            &v.duration,
            f,
            Color32::WHITE,
        );
    }

    // --- Metin sütunu ------------------------------------------------------
    let act_w = 150.0;
    let tx = thumb.right() + 16.0;
    let text_w = (rect.right() - act_w - tx - 12.0).max(80.0);
    let tg = widgets::g_wrap(
        &painter,
        &v.title,
        font_semi(14.5),
        p.text_primary,
        text_w,
        2,
    );
    painter.galley(pos2(tx, rect.top() + 11.0), tg, p.text_primary);

    let mut meta_parts: Vec<String> = Vec::new();
    let pl = library::published_label(v);
    if !pl.is_empty() {
        meta_parts.push(pl);
    }
    if !v.views_text.is_empty() {
        meta_parts.push(i18n::localize_stat(&v.views_text));
    }
    if meta_parts.is_empty() && !topics.is_empty() {
        meta_parts.push(
            topics
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" · "),
        );
    }
    let meta = meta_parts.join("  ·  ");
    let mg = widgets::g_elide(
        &painter,
        &meta,
        font_regular(12.0),
        p.text_secondary,
        text_w,
    );
    painter.galley(pos2(tx, rect.top() + 57.0), mg, p.text_secondary);

    // Rozetler (alt satır)
    let by = rect.top() + 80.0;
    let bh = 22.0;
    let bf = font_semi(10.5);
    let mut bx = tx;
    if saved_tr.is_some() {
        let label = i18n::tr("Transkript kayıtlı");
        let lw = measure_text(&painter, label, bf.clone()).x;
        let r = Rect::from_min_size(pos2(bx, by), vec2(lw + 26.0, bh));
        pill(
            &painter,
            r,
            with_alpha(p.accent, 0.13),
            Some(with_alpha(p.accent, 0.34)),
        );
        painter.circle_filled(pos2(r.left() + 11.0, r.center().y), 2.5, p.accent);
        painter.text(
            pos2(r.left() + 18.0, r.center().y),
            Align2::LEFT_CENTER,
            label,
            bf.clone(),
            p.accent_text,
        );
        bx = r.right() + 6.0;
    }
    if saved_vid.is_some() {
        let label = i18n::tr("Video indirildi");
        let lw = measure_text(&painter, label, bf.clone()).x;
        let r = Rect::from_min_size(pos2(bx, by), vec2(lw + 22.0, bh));
        if r.right() < rect.right() - act_w + 10.0 {
            pill(
                &painter,
                r,
                p.surface_inset,
                Some(with_alpha(p.overlay, 0.08)),
            );
            painter.circle_filled(pos2(r.left() + 10.0, r.center().y), 2.5, p.accent_2);
            painter.text(
                pos2(r.left() + 16.0, r.center().y),
                Align2::LEFT_CENTER,
                label,
                bf.clone(),
                p.text_secondary,
            );
        }
    }
    let _ = bx;
    if saved_tr.is_none() && saved_vid.is_none() {
        painter.text(
            pos2(tx, by + bh * 0.5),
            Align2::LEFT_CENTER,
            i18n::tr("Transkript henüz kaydedilmedi"),
            font_regular(11.0),
            p.text_faint,
        );
    }

    // --- Sağdaki işlemler --------------------------------------------------
    let primary = Rect::from_min_size(
        pos2(rect.right() - 16.0 - 134.0, rect.top() + 14.0),
        vec2(134.0, 34.0),
    );
    if let Some(stage) = job_stage {
        painter.rect_filled(primary, CornerRadius::same(17), p.surface_inset);
        painter.rect_stroke(
            primary,
            CornerRadius::same(17),
            Stroke::new(1.0, with_alpha(p.accent, 0.40)),
            StrokeKind::Inside,
        );
        paint_spinner(
            &painter,
            pos2(primary.left() + 20.0, primary.center().y),
            7.0,
            ctx.input(|i| i.time) as f32,
            p.accent,
        );
        let sg = widgets::g_elide(
            &painter,
            stage,
            font_regular(10.5),
            p.text_secondary,
            primary.width() - 44.0,
        );
        painter.galley(
            pos2(
                primary.left() + 36.0,
                primary.center().y - sg.size().y * 0.5,
            ),
            sg,
            p.text_secondary,
        );
    } else if job_is_download {
        // Başka bir videonun indirmesi sürüyor: düğmeleri soluk göster.
        let label = if saved_tr.is_some() {
            i18n::tr("Transkripti aç")
        } else {
            i18n::tr("Transkript çıkar")
        };
        painter.rect_filled(primary, CornerRadius::same(17), with_alpha(p.accent, 0.12));
        painter.rect_stroke(
            primary,
            CornerRadius::same(17),
            Stroke::new(1.0, with_alpha(p.accent, 0.25)),
            StrokeKind::Inside,
        );
        painter.text(
            primary.center(),
            Align2::CENTER_CENTER,
            label,
            font_semi(12.0),
            with_alpha(p.text_muted, 0.9),
        );
    } else if saved_tr.is_some() {
        if widgets::subtle_button(
            ui,
            primary,
            i18n::tr("Transkripti aç"),
            &format!("vid-open-{}", v.id),
            true,
            true,
            12.0,
        ) {
            action = Some(CardAction::OpenTranscript(idx));
        }
    } else if widgets::primary_button(
        ui,
        primary,
        i18n::tr("Transkript çıkar"),
        &format!("vid-tr-{}", v.id),
        true,
        12.0,
    ) {
        action = Some(CardAction::StartTranscript(idx));
    }

    let icon_y = rect.top() + 58.0;
    let dl_rect = Rect::from_min_size(pos2(rect.right() - 16.0 - 34.0, icon_y), vec2(34.0, 34.0));
    let ext_rect = dl_rect.translate(vec2(-40.0, 0.0));

    let dl_has_saved = saved_vid.is_some();
    let dl_enabled = job_stage.is_none() && (!job_is_download || dl_has_saved);
    let dl_clicked = widgets::icon_button(
        ui,
        dl_rect,
        &format!("vid-dl-{}", v.id),
        dl_enabled,
        |pt, c, color| {
            if dl_has_saved {
                widgets::paint_check(pt, c, 13.0, color);
            } else {
                widgets::paint_download_icon(pt, c, 15.0, color);
            }
        },
    );
    if dl_clicked {
        action = Some(if dl_has_saved {
            CardAction::OpenDownloaded(idx)
        } else {
            CardAction::Download(idx)
        });
    }
    let ext_clicked = widgets::icon_button(
        ui,
        ext_rect,
        &format!("vid-ext-{}", v.id),
        true,
        |pt, c, color| {
            widgets::paint_external_icon(pt, c, 14.0, color);
        },
    );
    if ext_clicked {
        open_urls.push((
            library::transcript_url(&v.id),
            tf!("{} · YouTube'da açılıyor", short(&v.title, 48)),
        ));
    }

    action
}
