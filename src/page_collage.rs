//! "Kolaj" sekmesi: üye olunan kanalların son 10 videosunu modern bir bento
//! kolajı hâlinde gösterir. Transkripti olan videolar kolajda tipografik
//! alıntı döşemeleriyle birleştirilir; her döşemeden transkript açılabilir,
//! olmayanlar için doğrudan kolajdan transkript çıkarılabilir.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, UiBuilder, pos2, vec2,
};

use crate::i18n;
use crate::images::ImageLoader;
use crate::library;
use crate::settings::Settings;
use crate::subscriptions::{self, Subscription};
use crate::tf;
use crate::theme::*;
use crate::videos::{self, ChannelVideos, VideoItem};
use crate::widgets::{self, AppMsg, PillIcon, PillOpts};
use crate::youtube::{self, ChannelInfo};

/// Bir kanalın kolajında gösterilen video sayısı.
const TOP_N: usize = 10;
/// Bento ızgarası: (sütun, satır, genişlik birimi, yükseklik birimi) — 4 sütun.
const SLOTS: [(usize, usize, usize, usize); TOP_N] = [
    (0, 0, 2, 2), // hero
    (2, 0, 1, 1),
    (3, 0, 1, 1),
    (2, 1, 1, 1),
    (3, 1, 1, 1),
    (0, 2, 2, 1), // geniş (alıntı adayı)
    (2, 2, 1, 1),
    (3, 2, 1, 1),
    (0, 3, 2, 1), // geniş (alıntı adayı)
    (2, 3, 2, 1), // geniş (alıntı adayı)
];
const GAP: f32 = 12.0;
const PAD: f32 = 18.0;
const HEADER_H: f32 = 58.0;
const HERO_RADIUS: u8 = 16;
const TILE_RADIUS: u8 = 14;

// ---------------------------------------------------------------------------
// Durum
// ---------------------------------------------------------------------------

enum LoadState {
    Loading { stage: String },
    Ready(Vec<VideoItem>),
    Error(String),
}

struct TrInfo {
    path: PathBuf,
    excerpt: String,
    stamp: String,
}

struct ChanEntry {
    key: String,
    channel: ChannelInfo,
    state: LoadState,
    transcripts: HashMap<String, TrInfo>,
}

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

enum FetchMsg {
    Stage {
        key: String,
        stage: String,
    },
    Done {
        key: String,
        result: Result<ChannelVideos, String>,
    },
}

enum JobMsg {
    Stage(String),
    Done(Box<JobDone>),
}

struct JobDone {
    key: String,
    video: VideoItem,
    result: Result<JobOk, String>,
}

struct JobOk {
    path: PathBuf,
    md: String,
    meta: String,
}

struct JobState {
    key: String,
    video_id: String,
    stage: String,
}

enum ColAction {
    OpenTranscript { entry: usize, slot: usize },
    OpenYoutube { video_id: String, title: String },
    Extract { entry: usize, slot: usize },
    Unsubscribe(usize),
    RefreshChannel(usize),
    OpenChannel(usize),
}

pub struct CollagePage {
    channels: Vec<ChanEntry>,
    fetch_tx: Sender<FetchMsg>,
    fetch_rx: Receiver<FetchMsg>,
    resolve_rx: Option<Receiver<Result<ChannelInfo, String>>>,
    input: String,
    focus_input: bool,
    scroll_top: bool,
    transcripts_dirty: bool,
    last_root: Option<PathBuf>,
    modal: Option<Modal>,
    modal_guard: bool,
    job: Option<JobState>,
    job_rx: Option<Receiver<JobMsg>>,
}

impl CollagePage {
    pub fn new() -> Self {
        let (fetch_tx, fetch_rx) = mpsc::channel();
        Self {
            channels: Vec::new(),
            fetch_tx,
            fetch_rx,
            resolve_rx: None,
            input: String::new(),
            focus_input: false,
            scroll_top: false,
            transcripts_dirty: true,
            last_root: None,
            modal: None,
            modal_guard: false,
            job: None,
            job_rx: None,
        }
    }

    pub fn focus_input(&mut self) {
        self.focus_input = true;
    }

    /// Sekmeye her girişte transkript eşlemesini tazeler (başka sekmelerde
    /// çıkarılan transkriptler kolaja yansısın).
    pub fn on_enter(&mut self) {
        self.transcripts_dirty = true;
    }

    // -----------------------------------------------------------------------
    // Eşitleme (üyelik listesi → kanal durumları)
    // -----------------------------------------------------------------------

    fn sync(&mut self, ctx: &egui::Context, settings: &Settings, subs: &[Subscription]) {
        let keys: Vec<String> = subs
            .iter()
            .map(|s| subscriptions::channel_key(&s.channel))
            .collect();
        self.channels.retain(|e| keys.contains(&e.key));

        // Mevcut kayıtların kanal bilgisini tazele (zenginleştirilmiş alanları koru).
        for e in self.channels.iter_mut() {
            let Some(s) = subs
                .iter()
                .find(|s| subscriptions::channel_key(&s.channel) == e.key)
            else {
                continue;
            };
            let old = &e.channel;
            let mut merged = s.channel.clone();
            if merged.id.is_empty() {
                merged.id = old.id.clone();
            }
            if merged.handle.is_empty() {
                merged.handle = old.handle.clone();
            }
            if merged.url.is_empty() {
                merged.url = old.url.clone();
            }
            if merged.avatar_url.is_empty() {
                merged.avatar_url = old.avatar_url.clone();
            }
            if merged.subs_text.is_empty() {
                merged.subs_text = old.subs_text.clone();
            }
            if merged.videos_text.is_empty() {
                merged.videos_text = old.videos_text.clone();
            }
            if merged.keywords.is_empty() {
                merged.keywords = old.keywords.clone();
            }
            e.channel = merged;
        }

        // Yeni üyelikler için video getirmeyi başlat.
        let mut to_start: Vec<ChannelInfo> = Vec::new();
        for s in subs {
            let k = subscriptions::channel_key(&s.channel);
            if !self.channels.iter().any(|e| e.key == k) {
                self.channels.push(ChanEntry {
                    key: k,
                    channel: s.channel.clone(),
                    state: LoadState::Loading {
                        stage: i18n::tr("Videolar getiriliyor…").into(),
                    },
                    transcripts: HashMap::new(),
                });
                to_start.push(s.channel.clone());
            }
        }
        for ch in to_start {
            self.start_fetch(ctx, settings, &ch);
        }

        // Kök dizin değiştiyse ya da kirliyse transkriptleri yeniden yükle.
        let root = settings.root_path();
        if self.transcripts_dirty || self.last_root.as_ref() != Some(&root) {
            self.last_root = Some(root);
            for e in self.channels.iter_mut() {
                e.transcripts = load_transcripts(
                    &self.last_root.clone().unwrap_or_default(),
                    &e.channel.title,
                );
            }
            self.transcripts_dirty = false;
        }
    }

    // -----------------------------------------------------------------------
    // İş başlatma
    // -----------------------------------------------------------------------

    fn start_fetch(&mut self, ctx: &egui::Context, settings: &Settings, ch: &ChannelInfo) {
        let key = subscriptions::channel_key(ch);
        let ch = ch.clone();
        let settings = settings.clone();
        let tx = self.fetch_tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let tx_stage = tx.clone();
            let key_stage = key.clone();
            let progress = |s: &str| {
                let _ = tx_stage.send(FetchMsg::Stage {
                    key: key_stage.clone(),
                    stage: s.to_string(),
                });
                ctx2.request_repaint();
            };
            let res = videos::fetch_channel_videos(&ch, &progress).inspect(|cv| {
                let topics: Vec<String> = cv.channel.keywords.iter().take(10).cloned().collect();
                let root = settings.root_path();
                let _ = library::upsert_channel_index(&root, &cv.channel, &cv.videos, &topics);
            });
            let _ = tx.send(FetchMsg::Done { key, result: res });
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn refresh_channel(&mut self, ctx: &egui::Context, settings: &Settings, entry: usize) {
        let ch = self.channels.get_mut(entry).map(|e| {
            e.state = LoadState::Loading {
                stage: i18n::tr("Videolar getiriliyor…").into(),
            };
            e.channel.clone()
        });
        if let Some(ch) = ch {
            self.start_fetch(ctx, settings, &ch);
        }
    }

    fn refresh_all(&mut self, ctx: &egui::Context, settings: &Settings) {
        let channels: Vec<ChannelInfo> = self.channels.iter().map(|e| e.channel.clone()).collect();
        for e in self.channels.iter_mut() {
            e.state = LoadState::Loading {
                stage: i18n::tr("Videolar getiriliyor…").into(),
            };
        }
        for ch in channels {
            self.start_fetch(ctx, settings, &ch);
        }
        self.transcripts_dirty = true;
        self.scroll_top = true;
    }

    fn start_resolve(&mut self, ctx: &egui::Context, query: &str, outbox: &mut Vec<AppMsg>) {
        if self.resolve_rx.is_some() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Kanal aranıyor, lütfen bekleyin").into(),
            ));
            return;
        }
        let q = query.trim().to_string();
        if q.is_empty() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Bir kanal adı, @handle ya da bağlantı yazın").into(),
            ));
            self.focus_input = true;
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.resolve_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let res = youtube::resolve_channel(&q);
            let _ = tx.send(res);
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn start_transcript(
        &mut self,
        ctx: &egui::Context,
        settings: &Settings,
        key: &str,
        video: &VideoItem,
        outbox: &mut Vec<AppMsg>,
    ) {
        if self.job.is_some() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Zaten bir işlem sürüyor, lütfen bekleyin").into(),
            ));
            return;
        }
        let Some(entry) = self.channels.iter().find(|e| e.key == key) else {
            return;
        };
        let channel = entry.channel.clone();
        let video = video.clone();
        let topics: Vec<String> = channel.keywords.iter().take(10).cloned().collect();
        let settings = settings.clone();
        self.job = Some(JobState {
            key: key.to_string(),
            video_id: video.id.clone(),
            stage: i18n::tr("Transkript hazırlanıyor…").into(),
        });
        let (tx, rx) = mpsc::channel::<JobMsg>();
        self.job_rx = Some(rx);
        let ctx2 = ctx.clone();
        let key = key.to_string();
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
                    Ok(JobOk { path, md, meta })
                });
            let _ = tx.send(JobMsg::Done(Box::new(JobDone {
                key,
                video,
                result: res,
            })));
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn open_transcript(&mut self, entry: usize, slot: usize) {
        let Some(e) = self.channels.get(entry) else {
            return;
        };
        let LoadState::Ready(videos) = &e.state else {
            return;
        };
        let Some(v) = videos.get(slot) else { return };
        let Some(ti) = e.transcripts.get(&v.id) else {
            return;
        };
        match library::read_transcript(&ti.path) {
            Ok(md) => {
                let lang = md_meta(&md, "Altyazı dili")
                    .map(|l| i18n::localize_meta(&l))
                    .unwrap_or_else(|| i18n::tr("transkript").to_string());
                let meta = format!("{} · {}", chan_name(&e.channel), lang);
                self.modal_guard = true;
                self.modal = Some(Modal::Transcript {
                    title: v.title.clone(),
                    meta,
                    path: ti.path.clone(),
                    md,
                });
            }
            Err(err) => {
                self.modal_guard = true;
                self.modal = Some(Modal::Message {
                    title: i18n::tr("Transkript okunamadı").into(),
                    message: err,
                });
            }
        }
    }

    // -----------------------------------------------------------------------
    // Mesajları işle
    // -----------------------------------------------------------------------

    fn poll(&mut self, ctx: &egui::Context, settings: &Settings, outbox: &mut Vec<AppMsg>) {
        // 1) Kanal videoları
        loop {
            match self.fetch_rx.try_recv() {
                Ok(FetchMsg::Stage { key, stage }) => {
                    if let Some(e) = self.channels.iter_mut().find(|e| e.key == key)
                        && let LoadState::Loading { stage: st } = &mut e.state
                    {
                        *st = stage;
                    }
                }
                Ok(FetchMsg::Done { key, result }) => {
                    let root = settings.root_path();
                    if let Some(e) = self.channels.iter_mut().find(|e| e.key == key) {
                        match result {
                            Ok(cv) => {
                                e.channel = cv.channel.clone();
                                e.state =
                                    LoadState::Ready(cv.videos.into_iter().take(TOP_N).collect());
                                e.transcripts = load_transcripts(&root, &e.channel.title);
                            }
                            Err(err) => e.state = LoadState::Error(err),
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }

        // 2) Kanal ekleme (resolve)
        if let Some(rx) = &self.resolve_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.resolve_rx = None;
                    match res {
                        Ok(ch) => {
                            self.input.clear();
                            outbox.push(AppMsg::AddSubscription(Box::new(ch)));
                        }
                        Err(e) => {
                            outbox.push(AppMsg::Toast(tf!("Kanal bulunamadı: {}", short(&e, 80))))
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.resolve_rx = None;
                    outbox.push(AppMsg::Toast(
                        i18n::tr("Kanal araması beklenmedik şekilde kapandı").into(),
                    ));
                }
            }
        }

        // 3) Transkript işi
        let mut done: Option<Box<JobDone>> = None;
        let mut disconnected = false;
        if let Some(rx) = &self.job_rx {
            loop {
                match rx.try_recv() {
                    Ok(JobMsg::Stage(s)) => {
                        if let Some(j) = &mut self.job {
                            j.stage = s;
                        }
                    }
                    Ok(JobMsg::Done(d)) => {
                        done = Some(d);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.job_rx = None;
            self.job = None;
            outbox.push(AppMsg::Toast(
                i18n::tr("Transkript işi beklenmedik şekilde kapandı").into(),
            ));
        }
        if let Some(d) = done {
            self.job_rx = None;
            self.job = None;
            match d.result {
                Ok(ok) => {
                    if let Some(e) = self.channels.iter_mut().find(|e| e.key == d.key)
                        && let Some(info) = build_tr_info(&ok.path)
                    {
                        e.transcripts.insert(d.video.id.clone(), info);
                    }
                    self.modal_guard = true;
                    self.modal = Some(Modal::Transcript {
                        title: d.video.title.clone(),
                        meta: ok.meta,
                        path: ok.path.clone(),
                        md: ok.md,
                    });
                    let name = ok
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("transkript.md")
                        .to_string();
                    outbox.push(AppMsg::Toast(tf!("Transkript kaydedildi: {}", name)));
                }
                Err(e) => {
                    self.modal_guard = true;
                    self.modal = Some(Modal::Message {
                        title: i18n::tr("Transkript alınamadı").into(),
                        message: e,
                    });
                }
            }
            ctx.request_repaint();
        }
    }

    // -----------------------------------------------------------------------
    // Sayfa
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
        self.sync(&ctx, settings, subs);
        self.poll(&ctx, settings, outbox);
        let painter = ui.painter().clone();
        let p = pal();

        // --- Üst satır: kanal ekleme kutusu --------------------------------
        let bar_w = (area.width() * 0.44).clamp(400.0, 560.0);
        let bar_rect = Rect::from_min_size(pos2(area.left(), area.top()), vec2(bar_w, 46.0));
        let adding = self.resolve_rx.is_some();
        let submitted = widgets::pill_input(
            ui,
            bar_rect,
            &mut self.input,
            PillOpts {
                id: "col-input",
                hint: i18n::tr("Üye olmak için kanal adı, @handle ya da bağlantı…"),
                button: Some(i18n::tr("Üye ol")),
                icon: PillIcon::Search,
                loading: adding,
                font_size: 13.5,
            },
            self.focus_input,
        );
        self.focus_input = false;
        if submitted && !adding {
            let q = self.input.clone();
            self.start_resolve(&ctx, &q, outbox);
        }

        // Sağda: Yenile + özet istatistik
        let refresh_rect = Rect::from_min_size(
            pos2(area.right() - 92.0, area.top() + 5.0),
            vec2(92.0, 36.0),
        );
        let refresh_clicked = widgets::subtle_button(
            ui,
            refresh_rect,
            i18n::tr("Yenile"),
            "col-refresh",
            false,
            true,
            12.0,
        );
        let mut n_videos = 0usize;
        let mut n_tr = 0usize;
        for e in &self.channels {
            if let LoadState::Ready(vs) = &e.state {
                n_videos += vs.len();
                n_tr += vs
                    .iter()
                    .filter(|v| e.transcripts.contains_key(&v.id))
                    .count();
            }
        }
        let stats = format!(
            "{}  ·  {}  ·  {}",
            i18n::count(subs.len(), "kanal", "channel", "channels"),
            i18n::count(n_videos, "video", "video", "videos"),
            i18n::count(n_tr, "transkript", "transcript", "transcripts")
        );
        let sg = widgets::g_elide(
            &painter,
            &stats,
            font_regular(12.0),
            p.text_muted,
            area.width() - bar_w - 130.0,
        );
        painter.galley(
            pos2(
                refresh_rect.left() - 14.0 - sg.size().x,
                area.top() + 23.0 - sg.size().y * 0.5,
            ),
            sg,
            p.text_muted,
        );
        if refresh_clicked {
            self.refresh_all(&ctx, settings);
        }

        let content = Rect::from_min_max(pos2(area.left(), area.top() + 46.0 + 12.0), area.max);
        if self.channels.is_empty() {
            self.ui_empty(ui, content, settings, outbox);
        } else {
            self.ui_sections(ui, content, images, settings, outbox);
        }

        self.ui_modal(&ctx, full);
    }

    fn ui_empty(&mut self, ui: &mut Ui, area: Rect, settings: &Settings, outbox: &mut Vec<AppMsg>) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let cw = area.width().min(640.0);
        let cx = area.center().x;
        let card_h = 280.0;
        let top = area.top() + ((area.height() - card_h) * 0.30).max(12.0);
        let card = Rect::from_min_size(pos2(cx - cw * 0.5, top), vec2(cw, card_h));
        widgets::card(&painter, card, 22, p.surface, p.stroke_soft);

        let ic = pos2(cx, card.top() + 56.0);
        let ir = Rect::from_center_size(ic, vec2(62.0, 62.0));
        painter.rect_filled(ir, CornerRadius::same(31), with_alpha(p.accent, 0.12));
        painter.rect_stroke(
            ir,
            CornerRadius::same(31),
            Stroke::new(1.0, with_alpha(p.accent, 0.34)),
            StrokeKind::Inside,
        );
        widgets::paint_collage_icon(&painter, ic, 28.0, p.accent_text);

        painter.text(
            pos2(cx, card.top() + 112.0),
            Align2::CENTER_CENTER,
            i18n::tr("Henüz üye olduğun kanal yok"),
            font_semi(16.5),
            p.text_primary,
        );
        let g = widgets::g_wrap_centered(
            &painter,
            i18n::tr(
                "Yukarıdaki kutuya bir kanal adı yazıp Üye ol'a bas; son 10 videosu burada transkriptleriyle birlikte kolaj olarak görünsün.",
            ),
            font_regular(12.5),
            p.text_muted,
            cw - 64.0,
            3,
        );
        painter.galley(pos2(cx, card.top() + 136.0), g, p.text_muted);

        // "Dene:" çipleri (Ayarlar → Dene kanalları)
        let samples: Vec<String> = settings
            .samples
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(3)
            .collect();
        let mut clicked: Option<String> = None;
        if !samples.is_empty() {
            let chip_font = font_semi(12.0);
            let label = i18n::tr("Dene:");
            let lw = measure_text(&painter, label, font_regular(12.0)).x;
            let widths: Vec<f32> = samples
                .iter()
                .map(|s| measure_text(&painter, s, chip_font.clone()).x + 26.0)
                .collect();
            let gap = 8.0;
            let total: f32 =
                lw + 10.0 + widths.iter().sum::<f32>() + gap * (samples.len() as f32 - 1.0);
            let mut x = cx - total * 0.5;
            let y = card.bottom() - 52.0;
            painter.text(
                pos2(x, y + 17.0),
                Align2::LEFT_CENTER,
                label,
                font_regular(12.0),
                p.text_muted,
            );
            x += lw + 10.0;
            for (i, s) in samples.iter().enumerate() {
                let r = Rect::from_min_size(pos2(x, y), vec2(widths[i], 34.0));
                let cid = format!("col-sample-{i}");
                if widgets::chip_button(ui, r, s, &cid, 12.0) {
                    clicked = Some(s.clone());
                }
                x += widths[i] + gap;
            }
        }
        if let Some(q) = clicked {
            self.start_resolve(&ctx, &q, outbox);
        }
    }

    fn ui_sections(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        images: &mut ImageLoader,
        settings: &Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let mut scroll_to_top = self.scroll_top;
        self.scroll_top = false;
        let job_view: Option<(String, String, String)> = self
            .job
            .as_ref()
            .map(|j| (j.key.clone(), j.video_id.clone(), j.stage.clone()));
        let mut actions: Vec<ColAction> = Vec::new();

        {
            let channels = &self.channels;
            let job_ref = job_view
                .as_ref()
                .map(|(k, v, s)| (k.as_str(), v.as_str(), s.as_str()));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(area)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    let mut sa = egui::ScrollArea::vertical()
                        .id_salt("spark-collage")
                        .auto_shrink([false, false]);
                    if scroll_to_top {
                        sa = sa.vertical_scroll_offset(0.0);
                        scroll_to_top = false;
                    }
                    sa.show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 16.0);
                        let avail_w = ui.available_width();
                        for (ci, e) in channels.iter().enumerate() {
                            let h = section_height(e, avail_w);
                            let (rect, _resp) =
                                ui.allocate_exact_size(vec2(avail_w, h), Sense::hover());
                            paint_section(ui, rect, e, ci, images, job_ref, &mut actions);
                        }
                        ui.add_space(8.0);
                    });
                },
            );
        }

        for act in actions {
            match act {
                ColAction::OpenTranscript { entry, slot } => self.open_transcript(entry, slot),
                ColAction::OpenYoutube { video_id, title } => {
                    outbox.push(AppMsg::OpenUrl(
                        library::transcript_url(&video_id),
                        tf!("{} · YouTube'da açılıyor", short(&title, 48)),
                    ));
                }
                ColAction::Extract { entry, slot } => {
                    let info = self.channels.get(entry).and_then(|e| match &e.state {
                        LoadState::Ready(vs) => vs.get(slot).cloned().map(|v| (e.key.clone(), v)),
                        _ => None,
                    });
                    if let Some((key, v)) = info {
                        self.start_transcript(&ctx, settings, &key, &v, outbox);
                    }
                }
                ColAction::Unsubscribe(entry) => {
                    if let Some(e) = self.channels.get(entry) {
                        outbox.push(AppMsg::ToggleSubscription(Box::new(e.channel.clone())));
                    }
                }
                ColAction::RefreshChannel(entry) => self.refresh_channel(&ctx, settings, entry),
                ColAction::OpenChannel(entry) => {
                    if let Some(e) = self.channels.get(entry)
                        && !e.channel.url.is_empty()
                    {
                        outbox.push(AppMsg::OpenUrl(
                            e.channel.url.clone(),
                            tf!("{} · YouTube'da açılıyor", chan_name(&e.channel)),
                        ));
                    }
                }
            }
        }

        let animating = self.job.is_some()
            || self.resolve_rx.is_some()
            || self
                .channels
                .iter()
                .any(|e| matches!(e.state, LoadState::Loading { .. }));
        if animating {
            ctx.request_repaint_after(Duration::from_millis(90));
        }
    }

    // -----------------------------------------------------------------------
    // Modal (transkript görüntüleyici / mesaj)
    // -----------------------------------------------------------------------

    fn ui_modal(&mut self, ctx: &egui::Context, full: Rect) {
        let guard = std::mem::take(&mut self.modal_guard);
        enum Shown {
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
        let shown = match self.modal.as_ref() {
            None => return,
            Some(Modal::Transcript {
                title,
                meta,
                path,
                md,
            }) => Shown::Transcript {
                title: title.clone(),
                meta: meta.clone(),
                path: path.clone(),
                md: md.clone(),
            },
            Some(Modal::Message { title, message }) => Shown::Message {
                title: title.clone(),
                message: message.clone(),
            },
        };
        match shown {
            Shown::Transcript {
                title,
                meta,
                path,
                md,
            } => {
                let w = (full.width() - 200.0).clamp(620.0, 900.0);
                let h = (full.height() - 130.0).clamp(360.0, 650.0);
                let card = Rect::from_center_size(full.center(), vec2(w, h));
                let mut close_clicked = false;
                let closed = widgets::modal(ctx, "col-modal-tr", full, card, |ui, local| {
                    let p = pal();
                    let pr = ui.painter().clone();
                    let cw = local.width();
                    let ch = local.height();

                    // Kapat düğmesi
                    let xr = Rect::from_min_size(pos2(cw - 46.0, 14.0), vec2(32.0, 32.0));
                    let xresp = ui.interact(xr, Id::unique("col-tr-close"), Sense::click());
                    let xt = ctx.animate_bool_with_time(
                        Id::unique("col-tr-close-anim"),
                        xresp.hovered(),
                        0.10,
                    );
                    if xt > 0.01 {
                        pr.rect_filled(
                            xr,
                            CornerRadius::same(10),
                            with_alpha(p.overlay, 0.08 * xt),
                        );
                    }
                    let xc = lerp_color(p.text_muted, p.text_primary, xt);
                    let cc = xr.center();
                    pr.line_segment(
                        [pos2(cc.x - 5.0, cc.y - 5.0), pos2(cc.x + 5.0, cc.y + 5.0)],
                        Stroke::new(1.5, xc),
                    );
                    pr.line_segment(
                        [pos2(cc.x + 5.0, cc.y - 5.0), pos2(cc.x - 5.0, cc.y + 5.0)],
                        Stroke::new(1.5, xc),
                    );
                    if xresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        close_clicked = true;
                    }

                    // Başlık + meta + dosya yolu
                    let tg =
                        widgets::g_wrap(&pr, &title, font_semi(17.0), p.text_primary, cw - 96.0, 2);
                    let th = tg.size().y;
                    pr.galley(pos2(28.0, 20.0), tg, p.text_primary);
                    pr.text(
                        pos2(28.0, 26.0 + th + 4.0),
                        Align2::LEFT_CENTER,
                        &meta,
                        font_regular(12.0),
                        p.text_secondary,
                    );
                    let pg = widgets::g_elide(
                        &pr,
                        &path.display().to_string(),
                        font_regular(10.5),
                        p.text_faint,
                        cw - 56.0,
                    );
                    pr.galley(pos2(28.0, 46.0 + th + 4.0), pg, p.text_faint);

                    let div_y = th + 70.0;
                    pr.line_segment(
                        [pos2(24.0, div_y), pos2(cw - 24.0, div_y)],
                        Stroke::new(1.0, p.stroke_soft),
                    );

                    // Düğmeler
                    let b1 = Rect::from_min_size(pos2(28.0, div_y + 12.0), vec2(118.0, 34.0));
                    if widgets::subtle_button(
                        ui,
                        b1,
                        i18n::tr("Dosyayı aç"),
                        "col-modal-open",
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
                        "col-modal-reveal",
                        false,
                        true,
                        12.0,
                    ) {
                        library::reveal_in_file_manager(&path);
                    }
                    let wc = i18n::count(md.split_whitespace().count(), "kelime", "word", "words");
                    pr.text(
                        pos2(cw - 28.0, div_y + 29.0),
                        Align2::RIGHT_CENTER,
                        wc,
                        font_regular(11.5),
                        p.text_muted,
                    );

                    // Kaydırılabilir transkript
                    let scroll_rect =
                        Rect::from_min_max(pos2(0.0, div_y + 58.0), pos2(cw, ch - 12.0));
                    let md_ref = &md;
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(scroll_rect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("col-tr-scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let blocks =
                                        widgets::md_blocks(ui.painter(), md_ref, cw - 56.0);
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
                }
            }
            Shown::Message { title, message } => {
                let w = 560.0_f32.min(full.width() - 80.0);
                let measure_painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    Id::unique(("col-msg", "measure")),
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
                let closed = widgets::modal(ctx, "col-modal-msg", full, card, |ui, local| {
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
                        "col-msg-close",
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

// ---------------------------------------------------------------------------
// Yerleşim yardımcıları
// ---------------------------------------------------------------------------

fn collage_metrics(card_w: f32) -> (f32, f32) {
    let inner = (card_w - 2.0 * PAD).max(200.0);
    let col_w = ((inner - 3.0 * GAP) / 4.0).max(70.0);
    let row_h = (col_w * 9.0 / 16.0).round().max(60.0);
    (col_w, row_h)
}

fn collage_rows(n: usize) -> usize {
    SLOTS
        .iter()
        .take(n.min(TOP_N))
        .map(|&(_, r, _, h)| r + h)
        .max()
        .unwrap_or(0)
        .max(1)
}

fn collage_height(card_w: f32, n: usize) -> f32 {
    let (_, row_h) = collage_metrics(card_w);
    let rows = collage_rows(n) as f32;
    rows * row_h + (rows - 1.0).max(0.0) * GAP
}

fn section_height(e: &ChanEntry, width: f32) -> f32 {
    let body_h = match &e.state {
        LoadState::Loading { .. } => collage_height(width, TOP_N),
        LoadState::Error(_) => 150.0,
        LoadState::Ready(v) if v.is_empty() => 110.0,
        LoadState::Ready(v) => collage_height(width, v.len()),
    };
    PAD + HEADER_H + 10.0 + body_h + PAD
}

fn slot_rect(
    x0: f32,
    y0: f32,
    col_w: f32,
    row_h: f32,
    c: usize,
    r: usize,
    wu: usize,
    hu: usize,
) -> Rect {
    Rect::from_min_size(
        pos2(x0 + c as f32 * (col_w + GAP), y0 + r as f32 * (row_h + GAP)),
        vec2(
            col_w * wu as f32 + GAP * (wu as f32 - 1.0),
            row_h * hu as f32 + GAP * (hu as f32 - 1.0),
        ),
    )
}

// ---------------------------------------------------------------------------
// Bölüm ve döşeme çizimi
// ---------------------------------------------------------------------------

fn paint_section(
    ui: &mut Ui,
    rect: Rect,
    e: &ChanEntry,
    entry_idx: usize,
    images: &mut ImageLoader,
    job: Option<(&str, &str, &str)>,
    actions: &mut Vec<ColAction>,
) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    widgets::card(&painter, rect, 22, p.surface, p.stroke_soft);

    // --- Başlık -----------------------------------------------------------
    let av = Rect::from_min_size(
        pos2(rect.left() + PAD, rect.top() + PAD - 2.0),
        vec2(44.0, 44.0),
    );
    let av_tex = images.avatar(&e.channel.avatar_url);
    paint_avatar(
        &painter,
        av,
        av_tex.as_ref(),
        &chan_name(&e.channel),
        with_alpha(p.accent, 0.55),
    );

    let btn_y = rect.top() + PAD + 2.0;
    let unsub_rect =
        Rect::from_min_size(pos2(rect.right() - PAD - 118.0, btn_y), vec2(118.0, 32.0));
    if widgets::subtle_button(
        ui,
        unsub_rect,
        i18n::tr("Üyelikten çık"),
        &format!("col-unsub-{}", e.key),
        false,
        true,
        11.5,
    ) {
        actions.push(ColAction::Unsubscribe(entry_idx));
    }
    let ext_rect = Rect::from_min_size(
        pos2(unsub_rect.left() - 8.0 - 32.0, btn_y),
        vec2(32.0, 32.0),
    );
    if widgets::icon_button(
        ui,
        ext_rect,
        &format!("col-chan-ext-{}", e.key),
        true,
        |pt, c, color| {
            widgets::paint_external_icon(pt, c, 13.0, color);
        },
    ) {
        actions.push(ColAction::OpenChannel(entry_idx));
    }
    let ref_rect = Rect::from_min_size(pos2(ext_rect.left() - 2.0 - 32.0, btn_y), vec2(32.0, 32.0));
    if widgets::icon_button(
        ui,
        ref_rect,
        &format!("col-chan-ref-{}", e.key),
        true,
        |pt, c, color| {
            paint_refresh_icon(pt, c, 6.5, color);
        },
    ) {
        actions.push(ColAction::RefreshChannel(entry_idx));
    }

    let tx = av.right() + 12.0;
    let title_max = (ref_rect.left() - 12.0 - tx).max(80.0);
    let tg = widgets::g_elide(
        &painter,
        &chan_name(&e.channel),
        font_semi(16.5),
        p.text_primary,
        title_max,
    );
    let tw = tg.size().x;
    painter.galley(pos2(tx, av.top() + 6.0), tg, p.text_primary);
    let handle = e.channel.display_handle();
    if !handle.is_empty() && tw + 70.0 < title_max {
        let hg = widgets::g_elide(
            &painter,
            &handle,
            font_regular(12.0),
            p.cyan_text,
            title_max - tw - 10.0,
        );
        painter.galley(pos2(tx + tw + 9.0, av.top() + 8.5), hg, p.cyan_text);
    }

    // Meta satırı
    let mut meta_parts: Vec<String> = Vec::new();
    if !e.channel.subs_text.is_empty() {
        meta_parts.push(i18n::localize_stat(&e.channel.subs_text));
    }
    if !e.channel.videos_text.is_empty() {
        meta_parts.push(i18n::localize_stat(&e.channel.videos_text));
    }
    match &e.state {
        LoadState::Ready(v) => {
            meta_parts.push(format!(
                "{} {}",
                i18n::tr("son"),
                i18n::count(v.len(), "video", "video", "videos")
            ));
            let tr_count = v
                .iter()
                .filter(|x| e.transcripts.contains_key(&x.id))
                .count();
            if tr_count > 0 {
                meta_parts.push(i18n::count(
                    tr_count,
                    "transkript",
                    "transcript",
                    "transcripts",
                ));
            }
        }
        LoadState::Loading { .. } => meta_parts.push(i18n::tr("videolar getiriliyor…").to_string()),
        LoadState::Error(_) => meta_parts.push(i18n::tr("videolar alınamadı").to_string()),
    }
    let meta = meta_parts.join("  ·  ");
    let mg = widgets::g_elide(&painter, &meta, font_regular(11.5), p.text_muted, title_max);
    painter.galley(pos2(tx, av.top() + 29.0), mg, p.text_muted);

    let body_top = rect.top() + PAD + HEADER_H + 10.0;
    let coll_x = rect.left() + PAD;
    let (col_w, row_h) = collage_metrics(rect.width());

    match &e.state {
        LoadState::Loading { stage } => {
            for &(c, r, wu, hu) in SLOTS.iter() {
                let tr = slot_rect(coll_x, body_top, col_w, row_h, c, r, wu, hu);
                let radius = if wu >= 2 && hu >= 2 {
                    HERO_RADIUS
                } else {
                    TILE_RADIUS
                };
                painter.rect_filled(tr, CornerRadius::same(radius), p.skeleton_card);
                painter.rect_stroke(
                    tr,
                    CornerRadius::same(radius),
                    Stroke::new(1.0, with_alpha(p.overlay, 0.04)),
                    StrokeKind::Inside,
                );
            }
            let hero = slot_rect(coll_x, body_top, col_w, row_h, 0, 0, 2, 2);
            let time = ctx.input(|i| i.time) as f32;
            let sg = widgets::g_elide(
                &painter,
                stage,
                font_regular(12.5),
                p.text_secondary,
                hero.width() - 80.0,
            );
            let total = 22.0 + 12.0 + sg.size().x;
            let sx = hero.center().x - total * 0.5;
            paint_spinner(
                &painter,
                pos2(sx + 11.0, hero.center().y),
                9.0,
                time,
                p.accent,
            );
            painter.galley(
                pos2(sx + 34.0, hero.center().y - sg.size().y * 0.5),
                sg,
                p.text_secondary,
            );
        }
        LoadState::Error(msg) => {
            let body = Rect::from_min_size(
                pos2(coll_x, body_top),
                vec2(rect.width() - 2.0 * PAD, 150.0),
            );
            painter.rect_filled(body, CornerRadius::same(16), p.surface_inset);
            painter.rect_stroke(
                body,
                CornerRadius::same(16),
                Stroke::new(1.0, p.stroke_soft),
                StrokeKind::Inside,
            );
            let ic = pos2(body.left() + 40.0, body.center().y);
            painter.circle_filled(ic, 20.0, with_alpha(p.accent, 0.14));
            painter.circle_stroke(ic, 20.0, Stroke::new(1.0, with_alpha(p.accent, 0.4)));
            painter.text(
                ic,
                Align2::CENTER_CENTER,
                "!",
                font_xbold(18.0),
                p.accent_text,
            );
            let ttx = ic.x + 32.0;
            painter.text(
                pos2(ttx, body.top() + 42.0),
                Align2::LEFT_CENTER,
                i18n::tr("Videolar alınamadı"),
                font_semi(14.5),
                p.text_primary,
            );
            let msg_w = (body.right() - 150.0 - ttx).max(120.0);
            let g = widgets::g_wrap(&painter, msg, font_regular(12.0), p.text_muted, msg_w, 3);
            painter.galley(pos2(ttx, body.top() + 60.0), g, p.text_muted);
            let retry = Rect::from_min_size(
                pos2(body.right() - 20.0 - 118.0, body.center().y - 18.0),
                vec2(118.0, 36.0),
            );
            if widgets::primary_button(
                ui,
                retry,
                i18n::tr("Tekrar dene"),
                &format!("col-retry-{}", e.key),
                true,
                12.0,
            ) {
                actions.push(ColAction::RefreshChannel(entry_idx));
            }
        }
        LoadState::Ready(videos) if videos.is_empty() => {
            let body = Rect::from_min_size(
                pos2(coll_x, body_top),
                vec2(rect.width() - 2.0 * PAD, 110.0),
            );
            painter.rect_filled(body, CornerRadius::same(16), p.surface_inset);
            painter.rect_stroke(
                body,
                CornerRadius::same(16),
                Stroke::new(1.0, p.stroke_soft),
                StrokeKind::Inside,
            );
            painter.text(
                body.center(),
                Align2::CENTER_CENTER,
                i18n::tr("Bu kanalda video bulunamadı"),
                font_semi(13.5),
                p.text_secondary,
            );
        }
        LoadState::Ready(videos) => {
            for (si, &(c, r, wu, hu)) in SLOTS.iter().enumerate() {
                let Some(v) = videos.get(si) else { continue };
                let tile = slot_rect(coll_x, body_top, col_w, row_h, c, r, wu, hu);
                let tr = e.transcripts.get(&v.id);
                let is_hero = si == 0;
                let is_wide = wu >= 2 && hu == 1;
                let quote = is_wide && tr.is_some();
                paint_tile(
                    ui, tile, images, v, si, entry_idx, &e.key, tr, quote, is_hero, job, actions,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_tile(
    ui: &mut Ui,
    tile: Rect,
    images: &mut ImageLoader,
    v: &VideoItem,
    slot: usize,
    entry_idx: usize,
    entry_key: &str,
    tr: Option<&TrInfo>,
    quote: bool,
    hero: bool,
    job: Option<(&str, &str, &str)>,
    actions: &mut Vec<ColAction>,
) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let id_base = format!("col-tile-{}-{}", entry_key, v.id);

    if quote {
        let Some(ti) = tr else { return };
        let cr = CornerRadius::same(TILE_RADIUS);
        let resp = ui.interact(tile, Id::unique((id_base.as_str(), "hit")), Sense::click());
        let t = ctx.animate_bool_with_time(
            Id::unique((id_base.as_str(), "anim")),
            resp.hovered(),
            0.13,
        );
        let base = lerp_color(p.surface_inset, p.accent, 0.10 + 0.05 * t);
        painter.rect_filled(tile, cr, base);
        painter.rect_stroke(
            tile,
            cr,
            Stroke::new(
                1.0 + 0.5 * t,
                lerp_color(with_alpha(p.accent, 0.34), with_alpha(p.accent, 0.75), t),
            ),
            StrokeKind::Inside,
        );
        // Dekoratif tırnak işareti
        painter.text(
            pos2(tile.left() + 12.0, tile.top() + 2.0),
            Align2::LEFT_TOP,
            "“",
            font_xbold(42.0),
            with_alpha(p.accent, 0.42 + 0.2 * t),
        );
        // Üst sağ: "TRANSKRİPT" etiketi + harici düğme
        let ext_s = 26.0;
        let ext_rect = Rect::from_min_size(
            pos2(tile.right() - 10.0 - ext_s, tile.top() + 10.0),
            vec2(ext_s, ext_s),
        );
        let bf = font_semi(9.0);
        let blabel = i18n::tr("TRANSKRİPT");
        let bw = measure_text(&painter, blabel, bf.clone()).x + 18.0;
        let badge = Rect::from_min_size(
            pos2(ext_rect.left() - 8.0 - bw, tile.top() + 13.0),
            vec2(bw, 20.0),
        );
        pill(
            &painter,
            badge,
            with_alpha(p.accent, 0.14),
            Some(with_alpha(p.accent, 0.34)),
        );
        painter.circle_filled(pos2(badge.left() + 9.0, badge.center().y), 2.0, p.accent);
        painter.text(
            pos2(badge.left() + 14.0, badge.center().y),
            Align2::LEFT_CENTER,
            blabel,
            bf,
            p.accent_text,
        );
        // Alıntı metni
        let ex_w = tile.width() - 32.0;
        let eg = widgets::g_wrap(
            &painter,
            &ti.excerpt,
            font_regular(13.0),
            p.text_primary,
            ex_w,
            3,
        );
        painter.galley(
            pos2(tile.left() + 16.0, tile.top() + 34.0),
            eg,
            p.text_primary,
        );
        // Alt bilgi: zaman damgası + video başlığı
        let fy = tile.bottom() - 22.0;
        let mut fx = tile.left() + 16.0;
        if !ti.stamp.is_empty() {
            let sf = font_semi(10.5);
            let sw = measure_text(&painter, &ti.stamp, sf.clone()).x;
            painter.rect_filled(
                Rect::from_min_size(pos2(fx, fy - 5.0), vec2(3.0, 10.0)),
                CornerRadius::same(2),
                with_alpha(p.accent, 0.85),
            );
            fx += 9.0;
            painter.text(
                pos2(fx, fy),
                Align2::LEFT_CENTER,
                &ti.stamp,
                sf,
                p.accent_text,
            );
            fx += sw + 9.0;
        }
        let mut foot_parts = vec![v.title.clone()];
        if !v.duration.is_empty() {
            foot_parts.push(v.duration.clone());
        }
        let foot = foot_parts.join("  ·  ");
        let foot_avail = (tile.right() - 16.0 - fx).max(40.0);
        let fg = widgets::g_elide(
            &painter,
            &foot,
            font_regular(11.0),
            p.text_muted,
            foot_avail,
        );
        painter.galley(pos2(fx, fy - fg.size().y * 0.5), fg, p.text_muted);

        // Harici düğme (en üstte)
        let ext_resp = ui.interact(
            ext_rect,
            Id::unique((id_base.as_str(), "ext")),
            Sense::click(),
        );
        let et = ctx.animate_bool_with_time(
            Id::unique((id_base.as_str(), "ext-anim")),
            ext_resp.hovered(),
            0.10,
        );
        let er = ext_rect.width() * 0.5;
        painter.circle_filled(
            ext_rect.center(),
            er,
            lerp_color(with_alpha(p.overlay, 0.08), with_alpha(p.overlay, 0.16), et),
        );
        painter.circle_stroke(
            ext_rect.center(),
            er,
            Stroke::new(1.0, with_alpha(p.overlay, 0.10 + 0.18 * et)),
        );
        widgets::paint_external_icon(
            &painter,
            ext_rect.center(),
            11.0,
            lerp_color(p.text_muted, p.text_primary, et),
        );
        let ext_clicked = ext_resp.on_hover_cursor(CursorIcon::PointingHand).clicked();
        if ext_clicked {
            actions.push(ColAction::OpenYoutube {
                video_id: v.id.clone(),
                title: v.title.clone(),
            });
        }
        if resp.clicked() && !ext_clicked {
            actions.push(ColAction::OpenTranscript {
                entry: entry_idx,
                slot,
            });
        }
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        return;
    }

    // --- Görsel döşeme -----------------------------------------------------
    let radius = if hero { HERO_RADIUS } else { TILE_RADIUS };
    let cr = CornerRadius::same(radius);
    let wide = tile.width() > tile.height() * 2.05;
    let resp = ui.interact(tile, Id::unique((id_base.as_str(), "hit")), Sense::click());
    let t =
        ctx.animate_bool_with_time(Id::unique((id_base.as_str(), "anim")), resp.hovered(), 0.13);

    // Zemin + görsel
    painter.rect_filled(tile, cr, p.skeleton_card);
    let hd_url = v.thumb_url.replace("mqdefault.jpg", "maxresdefault.jpg");
    let tex: Option<TextureHandle> = if hero || wide {
        images
            .thumb_big(&hd_url)
            .or_else(|| images.thumb(&v.thumb_url))
    } else {
        images.thumb(&v.thumb_url)
    };
    if let Some(tex) = tex {
        draw_cover_image(ui, tile, &tex, radius);
    }
    // Alt karartma
    let scrim_h = if hero {
        (tile.height() * 0.55).max(104.0)
    } else {
        (tile.height() * 0.62).max(66.0)
    };
    paint_bottom_scrim(&painter, tile, radius, scrim_h, 200);
    if t > 0.01 {
        painter.rect_stroke(
            tile,
            cr,
            Stroke::new(1.5, with_alpha(p.accent, 0.8 * t)),
            StrokeKind::Inside,
        );
    }

    // Ölçüler
    let row_h = if hero { 26.0 } else { 22.0 };
    let pill_font = if hero { 10.5 } else { 9.5 };
    let meta_font = if hero { 11.5 } else { 10.0 };
    let title_font = if hero {
        17.0
    } else if wide {
        14.5
    } else {
        12.5
    };
    let pad = if hero { 12.0 } else { 10.0 };
    let row_top = tile.bottom() - pad - row_h;
    let row_cy = row_top + row_h * 0.5;

    // Sağdaki harici düğme
    let ext_rect = Rect::from_min_size(
        pos2(tile.right() - pad - row_h, row_top),
        vec2(row_h, row_h),
    );

    // Transkript aksiyonu (pill) — sağdan sola
    let job_here = job
        .map(|(k, vid, _)| k == entry_key && vid == v.id)
        .unwrap_or(false);
    let job_busy = job.is_some();
    let meta_right_limit: f32;
    let mut tr_clicked = false;
    let mut extract_clicked = false;
    let max_pill_w = (ext_rect.left() - 6.0 - (tile.left() + pad)).max(40.0);

    if let Some((_, _, stage)) = job.filter(|_| job_here) {
        let sg = widgets::g_elide(
            &painter,
            stage,
            font_semi(pill_font),
            with_alpha(WHITE, 0.92),
            max_pill_w - 40.0,
        );
        let pw = (sg.size().x + 40.0).min(max_pill_w).max(54.0);
        let pr = Rect::from_min_size(pos2(ext_rect.left() - 6.0 - pw, row_top), vec2(pw, row_h));
        pill(
            &painter,
            pr,
            Color32::from_rgba_unmultiplied(6, 8, 14, 190),
            Some(with_alpha(WHITE, 0.14)),
        );
        paint_spinner(
            &painter,
            pos2(pr.left() + 13.0, pr.center().y),
            row_h * 0.24,
            ctx.input(|i| i.time) as f32,
            WHITE,
        );
        painter.galley(
            pos2(pr.left() + 25.0, pr.center().y - sg.size().y * 0.5),
            sg,
            with_alpha(WHITE, 0.92),
        );
        meta_right_limit = pr.left() - 8.0;
    } else if tr.is_some() {
        let label = i18n::tr("Transkript");
        let tw = measure_text(&painter, label, font_semi(pill_font)).x;
        let pw = (tw + 18.0).min(max_pill_w);
        let pr = Rect::from_min_size(pos2(ext_rect.left() - 6.0 - pw, row_top), vec2(pw, row_h));
        let r = ui.interact(
            pr,
            Id::unique((id_base.as_str(), "tr-pill")),
            Sense::click(),
        );
        let tt = ctx.animate_bool_with_time(
            Id::unique((id_base.as_str(), "tr-pill-anim")),
            r.hovered(),
            0.10,
        );
        let c0 = lerp_color(p.accent, Color32::WHITE, 0.12 * tt);
        let c1 = lerp_color(p.accent_2, Color32::WHITE, 0.12 * tt);
        gradient_pill(&painter, pr, row_h * 0.5, c0, c1);
        let lg = widgets::g_elide(
            &painter,
            label,
            font_semi(pill_font),
            p.on_accent,
            pr.width() - 12.0,
        );
        painter.galley(
            pos2(
                pr.center().x - lg.size().x * 0.5,
                pr.center().y - lg.size().y * 0.5,
            ),
            lg,
            p.on_accent,
        );
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            tr_clicked = true;
        }
        meta_right_limit = pr.left() - 8.0;
    } else {
        let label = i18n::tr("Transkript çıkar");
        let tw = measure_text(&painter, label, font_semi(pill_font)).x;
        let pw = (tw + 20.0).min(max_pill_w);
        let pr = Rect::from_min_size(pos2(ext_rect.left() - 6.0 - pw, row_top), vec2(pw, row_h));
        let enabled = !job_busy;
        let r = ui.interact(
            pr,
            Id::unique((id_base.as_str(), "tr-pill")),
            Sense::click(),
        );
        let tt = ctx.animate_bool_with_time(
            Id::unique((id_base.as_str(), "tr-pill-anim")),
            r.hovered() && enabled,
            0.10,
        );
        let fill = lerp_color(
            Color32::from_rgba_unmultiplied(6, 8, 14, 175),
            Color32::from_rgba_unmultiplied(6, 8, 14, 235),
            tt,
        );
        let border = if enabled {
            lerp_color(with_alpha(p.accent, 0.50), with_alpha(p.accent, 0.95), tt)
        } else {
            with_alpha(WHITE, 0.10)
        };
        pill(&painter, pr, fill, Some(border));
        let tc = if enabled {
            lerp_color(with_alpha(WHITE, 0.88), WHITE, tt)
        } else {
            with_alpha(WHITE, 0.42)
        };
        let lg = widgets::g_elide(&painter, label, font_semi(pill_font), tc, pr.width() - 14.0);
        painter.galley(
            pos2(
                pr.center().x - lg.size().x * 0.5,
                pr.center().y - lg.size().y * 0.5,
            ),
            lg,
            tc,
        );
        if enabled && r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            extract_clicked = true;
        }
        meta_right_limit = pr.left() - 8.0;
    }

    // Harici (YouTube) düğmesi
    let ext_resp = ui.interact(
        ext_rect,
        Id::unique((id_base.as_str(), "ext")),
        Sense::click(),
    );
    let et = ctx.animate_bool_with_time(
        Id::unique((id_base.as_str(), "ext-anim")),
        ext_resp.hovered(),
        0.10,
    );
    let er = ext_rect.width() * 0.5;
    painter.circle_filled(
        ext_rect.center(),
        er,
        lerp_color(
            Color32::from_rgba_unmultiplied(6, 8, 14, 165),
            Color32::from_rgba_unmultiplied(6, 8, 14, 240),
            et,
        ),
    );
    painter.circle_stroke(
        ext_rect.center(),
        er,
        Stroke::new(1.0, with_alpha(WHITE, 0.10 + 0.25 * et)),
    );
    widgets::paint_external_icon(
        &painter,
        ext_rect.center(),
        if hero { 11.5 } else { 10.0 },
        lerp_color(with_alpha(WHITE, 0.85), WHITE, et),
    );
    let ext_clicked = ext_resp.on_hover_cursor(CursorIcon::PointingHand).clicked();

    // Alt satır: meta (sol) + başlık (üstte)
    let text_x = tile.left() + pad;
    let meta = {
        let mut parts: Vec<String> = Vec::new();
        if !v.duration.is_empty() {
            parts.push(v.duration.clone());
        }
        let pl = library::published_label(v);
        if !pl.is_empty() {
            parts.push(pl);
        }
        if hero && !v.views_text.is_empty() {
            parts.push(i18n::localize_stat(&v.views_text));
        }
        parts.join("  ·  ")
    };
    let meta_avail = (meta_right_limit - text_x).max(30.0);
    let mg = widgets::g_elide(
        &painter,
        &meta,
        font_regular(meta_font),
        with_alpha(WHITE, 0.80),
        meta_avail,
    );
    painter.galley(
        pos2(text_x, row_cy - mg.size().y * 0.5),
        mg,
        with_alpha(WHITE, 0.80),
    );

    let title_avail = (tile.width() - pad * 2.0).max(40.0);
    let tg = widgets::g_wrap(
        &painter,
        &v.title,
        font_semi(title_font),
        WHITE,
        title_avail,
        2,
    );
    let title_y = (row_top - 6.0 - tg.size().y).max(tile.top() + 8.0);
    painter.galley(pos2(text_x, title_y), tg, WHITE);

    // Tıklama davranışı: düğmeler dışında kalan alan → YouTube'da aç
    if resp.clicked() && !tr_clicked && !ext_clicked && !extract_clicked {
        actions.push(ColAction::OpenYoutube {
            video_id: v.id.clone(),
            title: v.title.clone(),
        });
    }
    if tr_clicked {
        actions.push(ColAction::OpenTranscript {
            entry: entry_idx,
            slot,
        });
    }
    if extract_clicked {
        actions.push(ColAction::Extract {
            entry: entry_idx,
            slot,
        });
    }
    if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

// ---------------------------------------------------------------------------
// Görsel çizim yardımcıları
// ---------------------------------------------------------------------------

/// Dokuyu hedef dikdörtgene "cover" mantığıyla (kırparak) yuvarlatılmış olarak çizer.
fn draw_cover_image(ui: &mut Ui, rect: Rect, tex: &TextureHandle, radius: u8) {
    let ts = tex.resolution();
    let tw = ts[0].max(1) as f32;
    let th = ts[1].max(1) as f32;
    let target_aspect = rect.width() / rect.height().max(1.0);
    let tex_aspect = tw / th;
    let mut uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if target_aspect > tex_aspect {
        let frac = (tex_aspect / target_aspect).clamp(0.05, 1.0);
        let pad = (1.0 - frac) * 0.5;
        uv = Rect::from_min_max(pos2(0.0, pad), pos2(1.0, 1.0 - pad));
    } else if target_aspect < tex_aspect {
        let frac = (target_aspect / tex_aspect).clamp(0.05, 1.0);
        let pad = (1.0 - frac) * 0.5;
        uv = Rect::from_min_max(pos2(pad, 0.0), pos2(1.0 - pad, 1.0));
    }
    let img = egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size()))
        .uv(uv)
        .corner_radius(CornerRadius::same(radius));
    let _ = ui.put(rect, img);
}

/// Döşemenin altına, yazı okunabilirliği için yumuşak karartma ekler.
fn paint_bottom_scrim(painter: &egui::Painter, rect: Rect, radius: u8, height: f32, max_alpha: u8) {
    let h = height.min(rect.height() - 2.0).max(0.0);
    let top = rect.bottom() - h;
    let band = (radius as f32).min(h);
    let grad_bottom = rect.bottom() - band;
    if grad_bottom > top + 1.0 {
        vertical_gradient(
            painter,
            Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), grad_bottom)),
            Color32::from_rgba_unmultiplied(6, 8, 14, 0),
            Color32::from_rgba_unmultiplied(6, 8, 14, max_alpha),
        );
    }
    if band > 0.0 {
        let band_rect = Rect::from_min_max(
            pos2(rect.left(), grad_bottom),
            pos2(rect.right(), rect.bottom()),
        );
        let cr = CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius,
            se: radius,
        };
        painter.rect_filled(
            band_rect,
            cr,
            Color32::from_rgba_unmultiplied(6, 8, 14, max_alpha),
        );
    }
}

/// Dairesel "yenile" oku simgesi.
fn paint_refresh_icon(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let a0 = 0.9_f32;
    let a1 = a0 + 4.6_f32;
    let segs = 18;
    let mut prev: Option<egui::Pos2> = None;
    for i in 0..=segs {
        let a = a0 + (a1 - a0) * i as f32 / segs as f32;
        let pt = center + vec2(a.cos() * radius, a.sin() * radius);
        if let Some(q) = prev {
            painter.line_segment([q, pt], Stroke::new(1.8, color));
        }
        prev = Some(pt);
    }
    if let Some(tip) = prev {
        let dir = vec2(a1.cos(), a1.sin());
        let tang = vec2(-dir.y, dir.x);
        let back = tip - dir * (radius * 0.95);
        let spread = radius * 0.62;
        painter.line_segment([tip, back + tang * spread], Stroke::new(1.8, color));
        painter.line_segment([tip, back - tang * spread], Stroke::new(1.8, color));
    }
}

// ---------------------------------------------------------------------------
// Transkript / metin yardımcıları
// ---------------------------------------------------------------------------

/// Kütüphane dizinindeki bir kanalın transkript kayıtlarını (video kimliği →
/// alıntı bilgisi) yükler.
fn load_transcripts(root: &Path, channel_title: &str) -> HashMap<String, TrInfo> {
    let mut map = HashMap::new();
    let Some(idx) = library::load_index(root, channel_title) else {
        return map;
    };
    let cdir = library::channel_dir(root, channel_title);
    for rec in idx.videos {
        if let Some(rel) = rec.transcript {
            let path = cdir.join(rel);
            if path.is_file()
                && let Some(info) = build_tr_info(&path)
            {
                map.insert(rec.id, info);
            }
        }
    }
    map
}

fn build_tr_info(path: &Path) -> Option<TrInfo> {
    let md = std::fs::read_to_string(path).ok()?;
    let (excerpt, stamp) = excerpt_from_md(&md);
    if excerpt.trim().is_empty() {
        return None;
    }
    Some(TrInfo {
        path: path.to_path_buf(),
        excerpt,
        stamp,
    })
}

/// Markdown transkriptten kolaj alıntısı ve ilk zaman damgasını çıkarır.
fn excerpt_from_md(md: &str) -> (String, String) {
    const MAX_CHARS: usize = 300;
    let mut in_body = false;
    let mut stamp = String::new();
    let mut collected = String::new();
    for line in md.lines() {
        let l = line.trim();
        if !in_body {
            if l.starts_with("## Transkript") {
                in_body = true;
            }
            continue;
        }
        if l.is_empty() {
            continue;
        }
        if l.starts_with('#') {
            continue;
        }
        let mut rest = l;
        if rest.starts_with("**")
            && let Some(end) = rest[2..].find("**")
        {
            let inner = rest[2..2 + end].trim();
            if stamp.is_empty() {
                stamp = inner.to_string();
            }
            rest = &rest[2 + end + 2..];
            rest = rest.trim_start_matches(|c: char| {
                c == '—' || c == '–' || c == '-' || c.is_whitespace()
            });
        }
        let piece = clean_text(rest);
        if piece.is_empty() {
            continue;
        }
        if !collected.is_empty() {
            collected.push(' ');
        }
        collected.push_str(&piece);
        if collected.chars().count() >= MAX_CHARS {
            break;
        }
    }
    (truncate_chars(&collected, MAX_CHARS), stamp)
}

fn clean_text(s: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim()
        .trim_start_matches(['-', '–', '—', ' '])
        .trim()
        .to_string()
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    if let Some(pos) = out.rfind(' ')
        && pos > max / 2
    {
        out.truncate(pos);
    }
    format!("{}…", out.trim_end())
}

fn chan_name(ch: &ChannelInfo) -> String {
    let t = ch.title.trim();
    if !t.is_empty() {
        return t.to_string();
    }
    let h = ch.display_handle();
    if !h.is_empty() {
        return h;
    }
    if !ch.id.is_empty() {
        return ch.id.clone();
    }
    "Kanal".to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpt_extracts_quote_and_stamp() {
        let md = "# Başlık\n\n- **Kanal:** Örnek\n\n---\n\n## Transkript\n\n**00:12** — - Merhaba dünya, bu bir deneme metnidir.\n\n**00:30** — İkinci paragraf.\n";
        let (ex, stamp) = excerpt_from_md(md);
        assert_eq!(stamp, "00:12");
        assert!(ex.starts_with("Merhaba dünya"));
        assert!(ex.contains("İkinci paragraf"));
    }

    #[test]
    fn excerpt_without_timestamps() {
        let md = "## Transkript\n\nSade bir metin parçası burada.\n";
        let (ex, stamp) = excerpt_from_md(md);
        assert_eq!(ex, "Sade bir metin parçası burada.");
        assert!(stamp.is_empty());
    }

    #[test]
    fn truncation_respects_word_boundary() {
        let long = "kelime ".repeat(80);
        let t = truncate_chars(long.trim(), 30);
        assert!(t.ends_with('…'));
        assert!(t.chars().count() <= 31);
    }

    #[test]
    fn collage_rows_follow_slots() {
        assert_eq!(collage_rows(10), 4);
        assert_eq!(collage_rows(5), 2);
        assert_eq!(collage_rows(1), 2);
        assert_eq!(collage_rows(0), 1);
    }
}
