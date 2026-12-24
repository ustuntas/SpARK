//! SpARK uygulaması: durum makinesi, arka plan araması ve tüm arayüz çizimi.
//!
//! Arayüz egui'nin varsayılan widget görünümünü kullanmaz; her şey `Painter`
//! üzerinden elle çizilir (yuvarlatılmış kartlar, degrade düğmeler, ışımalar,
//! yumuşak geçişli hover animasyonları, iskelet yükleme ekranı).

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Key, Layout, Margin,
    Modifiers, Rect, ResizeDirection, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;

use crate::images::ImageLoader;
use crate::page_collage::CollagePage;
use crate::page_library::LibraryPage;
use crate::page_settings::SettingsPage;
use crate::page_videos::VideosPage;
use crate::settings::{Settings, ThemeMode};
use crate::subscriptions::{self, Subscription};
use crate::text;
use crate::theme::*;
use crate::widgets::*;
use crate::youtube::{self, Alternative, SearchOutcome};

// ---------------------------------------------------------------------------
// Sabitler
// ---------------------------------------------------------------------------

const TITLEBAR_H: f32 = 46.0;
const TABBAR_H: f32 = 44.0;
const PAD_X: f32 = 28.0;
const CARD_H: f32 = 168.0;
const CARD_AVATAR: f32 = 56.0;
const TOAST_SECS: f32 = 2.6;

// ---------------------------------------------------------------------------
// Durumlar
// ---------------------------------------------------------------------------

enum Phase {
    Idle,
    Loading { stage: String, started: Instant },
    Error { message: String },
    Ready,
}

enum View {
    Idle,
    Loading { stage: String, started: Instant },
    Error(String),
    Ready,
}

enum WorkerMsg {
    Stage(String),
    Done(Result<SearchOutcome, String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortMode {
    Similarity,
    Subs,
}

/// Alternatiften alternatife gezinirken "Geri" için saklanan önceki sonuç.
struct NavEntry {
    input: String,
    outcome: SearchOutcome,
    filter: String,
    sort_mode: SortMode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Alternatives,
    Videos,
    Collage,
    Library,
    Settings,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Alternatives,
        Tab::Videos,
        Tab::Collage,
        Tab::Library,
        Tab::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Alternatives => "Alternatifler",
            Tab::Videos => "Videolar",
            Tab::Collage => "Kolaj",
            Tab::Library => "Kütüphane",
            Tab::Settings => "Ayarlar",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Tab::Alternatives => "Kanal Alternatifleri",
            Tab::Videos => "Video Listesi ve Transkript",
            Tab::Collage => "Abonelikler · Son 10 video kolajı",
            Tab::Library => "Kitaplık",
            Tab::Settings => "Ayarlar",
        }
    }
}

pub struct SpARKApp {
    phase: Phase,
    input: String,
    last_query: Option<String>,
    outcome: Option<SearchOutcome>,
    rx: Option<Receiver<WorkerMsg>>,
    images: ImageLoader,
    filter: String,
    sort_mode: SortMode,
    toast: Option<(String, Instant)>,
    focus_search: bool,
    scroll_to_top: bool,
    settings: Settings,
    tab: Tab,
    videos: VideosPage,
    collage: CollagePage,
    library: LibraryPage,
    settings_page: SettingsPage,
    subs: Vec<Subscription>,
    /// Bir alternatif karta tıklanarak kanal değiştirildiğinde önceki sonuçlar.
    history: Vec<NavEntry>,
}

impl SpARKApp {
    pub fn new(ctx: &egui::Context) -> Self {
        let settings = Settings::load();
        set_theme(ctx, settings.theme == ThemeMode::Light, &settings.palette);
        Self {
            phase: Phase::Idle,
            input: String::new(),
            last_query: None,
            outcome: None,
            rx: None,
            images: ImageLoader::new(ctx),
            filter: String::new(),
            sort_mode: SortMode::Similarity,
            toast: None,
            focus_search: false,
            scroll_to_top: false,
            settings,
            tab: Tab::Alternatives,
            videos: VideosPage::new(),
            collage: CollagePage::new(),
            library: LibraryPage::new(),
            settings_page: SettingsPage::new(),
            subs: subscriptions::load(),
            history: Vec::new(),
        }
    }

    // -----------------------------------------------------------------------
    // Durum yönetimi
    // -----------------------------------------------------------------------

    fn set_toast(&mut self, msg: &str) {
        self.toast = Some((
            msg.to_string(),
            Instant::now() + Duration::from_secs_f32(TOAST_SECS),
        ));
    }

    fn tick_toast(&mut self, ctx: &egui::Context) {
        if let Some((_, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        let mut done: Option<Result<SearchOutcome, String>> = None;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(WorkerMsg::Stage(s)) => {
                        if let Phase::Loading { stage, .. } = &mut self.phase {
                            *stage = s;
                        }
                    }
                    Ok(WorkerMsg::Done(res)) => {
                        done = Some(res);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        done = Some(Err(
                            "Arama arka plan görevi beklenmedik şekilde kapandı.".into()
                        ));
                        break;
                    }
                }
            }
        }
        if let Some(res) = done {
            self.rx = None;
            match res {
                Ok(out) => {
                    let n = out.alternatives.len();
                    self.outcome = Some(out);
                    self.phase = Phase::Ready;
                    if n == 0 {
                        self.set_toast("Bu kanala yakın bir alternatif bulunamadı");
                    }
                }
                Err(e) => {
                    self.outcome = None;
                    self.phase = Phase::Error { message: e };
                }
            }
            ctx.request_repaint();
        }
    }

    /// Elle başlatılan yeni arama: gezinme geçmişini sıfırlar.
    fn start_search(&mut self, ctx: &egui::Context) {
        let query = self.input.trim().to_string();
        if query.is_empty() {
            self.set_toast("Bir kanal adı, @handle ya da bağlantı yazın");
            self.focus_search = true;
            return;
        }
        self.history.clear();
        self.run_query(ctx, query);
    }

    /// Bir alternatif kanalın kartına tıklandığında: o kanal yeni kaynak olur ve
    /// kendi alternatifleri aranır. Mevcut sonuç "Geri" için geçmişe itilir.
    fn drill_into(&mut self, ctx: &egui::Context, ch: &crate::youtube::ChannelInfo) {
        let Some(query) = youtube::followup_query(ch) else {
            self.set_toast("Bu kanalın alternatiflerini aramak için yeterli bilgi yok");
            return;
        };
        if let Some(out) = self.outcome.take() {
            self.history.push(NavEntry {
                input: self.input.clone(),
                outcome: out,
                filter: self.filter.clone(),
                sort_mode: self.sort_mode,
            });
        }
        self.input = query.clone();
        self.run_query(ctx, query);
    }

    /// Alternatiften alternatife gezinirken bir önceki sonuca döner.
    fn go_back(&mut self, ctx: &egui::Context) {
        let Some(entry) = self.history.pop() else {
            return;
        };
        self.rx = None; // süren bir arama varsa sonucu artık dinlenmez
        self.input = entry.input;
        self.outcome = Some(entry.outcome);
        self.filter = entry.filter;
        self.sort_mode = entry.sort_mode;
        self.phase = Phase::Ready;
        self.scroll_to_top = true;
        ctx.request_repaint();
    }

    /// Verilen sorgu için arka plan aramasını başlatır (geçmişe dokunmaz).
    fn run_query(&mut self, ctx: &egui::Context, query: String) {
        self.last_query = Some(query.clone());
        self.phase = Phase::Loading {
            stage: "Kanal bilgileri alınıyor…".to_string(),
            started: Instant::now(),
        };
        self.outcome = None;
        self.filter.clear();
        self.sort_mode = SortMode::Similarity;
        self.scroll_to_top = true;

        let (tx, rx) = mpsc::channel::<WorkerMsg>();
        self.rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let progress = |s: &str| {
                let _ = tx.send(WorkerMsg::Stage(s.to_string()));
                ctx2.request_repaint();
            };
            let res = youtube::find_alternatives(&query, &progress);
            let _ = tx.send(WorkerMsg::Done(res));
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn open_url(&mut self, url: &str, toast: &str) {
        if url.is_empty() {
            return;
        }
        let _ = std::process::Command::new("xdg-open")
            .arg(url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        self.set_toast(toast);
    }

    fn add_subscription(&mut self, ch: &crate::youtube::ChannelInfo) {
        if subscriptions::add(&mut self.subs, ch) {
            if let Err(e) = subscriptions::save(&self.subs) {
                self.set_toast(&e);
                return;
            }
            self.collage.on_enter();
            self.set_toast(&format!("Üye olundu: {} · Kolaj sekmesinde", ch.title));
        } else {
            self.set_toast(&format!("Zaten üyesiniz: {}", ch.title));
        }
    }

    fn toggle_subscription(&mut self, ch: &crate::youtube::ChannelInfo) {
        if subscriptions::contains(&self.subs, ch) {
            if subscriptions::remove(&mut self.subs, ch) {
                if let Err(e) = subscriptions::save(&self.subs) {
                    self.set_toast(&e);
                    return;
                }
                self.set_toast(&format!("Üyelikten çıkıldı: {}", ch.title));
            }
        } else {
            self.add_subscription(ch);
        }
    }

    // -----------------------------------------------------------------------
    // Pencere çerçevesi
    // -----------------------------------------------------------------------

    fn title_bar(&mut self, ui: &mut Ui, bar: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let cy = bar.center().y;

        painter.line_segment(
            [bar.left_bottom(), bar.right_bottom()],
            Stroke::new(1.0, with_alpha(pal().overlay, 0.08)),
        );

        // Logo işareti
        let logo = Rect::from_center_size(pos2(bar.left() + 36.0, cy), vec2(28.0, 28.0));
        gradient_pill(&painter, logo, 9.0, pal().accent, pal().accent_2);
        paint_spark(&painter, logo.center(), 8.2, WHITE);

        // Uygulama adı + etiket
        let name_g =
            painter.layout_no_wrap("SpARK".to_string(), font_xbold(15.5), pal().text_primary);
        let nx = logo.right() + 10.0;
        let nw = name_g.size().x;
        let nh = name_g.size().y;
        painter.galley(pos2(nx, cy - nh * 0.5), name_g, pal().text_primary);
        // "v2" rozeti
        let badge = Rect::from_min_size(pos2(nx + nw + 8.0, cy - 9.0), vec2(26.0, 18.0));
        painter.rect_filled(badge, CornerRadius::same(9), with_alpha(pal().accent, 0.14));
        painter.rect_stroke(
            badge,
            CornerRadius::same(9),
            Stroke::new(1.0, with_alpha(pal().accent, 0.38)),
            StrokeKind::Inside,
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "v2",
            font_xbold(9.5),
            pal().accent_text,
        );
        painter.circle_filled(pos2(badge.right() + 9.0, cy), 1.7, pal().text_faint);
        painter.text(
            pos2(badge.right() + 17.0, cy),
            Align2::LEFT_CENTER,
            self.tab.subtitle(),
            font_regular(11.5),
            pal().text_muted,
        );

        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        // Pencere düğmeleri (sağdan sola: kapat, büyüt, küçült)
        let btn_w = 40.0;
        let btn_h = 30.0;
        let close_rect = Rect::from_min_size(
            pos2(bar.right() - 8.0 - btn_w, cy - btn_h * 0.5),
            vec2(btn_w, btn_h),
        );
        let max_rect = close_rect.translate(vec2(-btn_w, 0.0));
        let min_rect = max_rect.translate(vec2(-btn_w, 0.0));

        // Sürükleme alanı (başlık çubuğunun orta kısmı)
        let drag_rect = Rect::from_min_max(
            pos2(bar.left() + 190.0, bar.top()),
            pos2(min_rect.left() - 8.0, bar.bottom()),
        );
        let drag = ui.interact(
            drag_rect,
            Id::unique("spark-titlebar-drag"),
            Sense::click_and_drag(),
        );
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if drag.hovered() && ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        for (i, (rect, kind)) in [(min_rect, 0u8), (max_rect, 1), (close_rect, 2)]
            .into_iter()
            .enumerate()
        {
            let resp = ui.interact(rect, Id::unique(("spark-winbtn", i)), Sense::click());
            let t = ctx.animate_bool_with_time(
                Id::unique(("spark-winbtn-anim", i)),
                resp.hovered(),
                0.1,
            );
            let base = if kind == 2 {
                Color32::from_rgb(0xE0, 0x32, 0x46)
            } else {
                pal().elevated
            };
            if t > 0.01 {
                painter.rect_filled(rect, CornerRadius::same(8), with_alpha(base, t));
            }
            let ic = lerp_color(pal().text_muted, WHITE, t);
            let c = rect.center();
            match kind {
                0 => {
                    painter.line_segment(
                        [pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)],
                        Stroke::new(1.6, ic),
                    );
                }
                1 => {
                    if maximized {
                        // geri yükle ikonu (iki iç içe kare)
                        let r1 = Rect::from_center_size(c + vec2(1.5, 1.5), vec2(9.0, 9.0));
                        painter.rect_stroke(
                            r1,
                            CornerRadius::same(2),
                            Stroke::new(1.3, ic),
                            StrokeKind::Inside,
                        );
                        let top = r1.top() - 2.5;
                        painter.line_segment(
                            [pos2(r1.left(), top), pos2(r1.right() - 2.5, top)],
                            Stroke::new(1.3, ic),
                        );
                        painter.line_segment(
                            [
                                pos2(r1.right() - 2.5, top),
                                pos2(r1.right() - 2.5, r1.bottom()),
                            ],
                            Stroke::new(1.3, ic),
                        );
                    } else {
                        let r1 = Rect::from_center_size(c, vec2(10.0, 10.0));
                        painter.rect_stroke(
                            r1,
                            CornerRadius::same(2),
                            Stroke::new(1.4, ic),
                            StrokeKind::Inside,
                        );
                    }
                }
                _ => {
                    painter.line_segment(
                        [pos2(c.x - 5.0, c.y - 5.0), pos2(c.x + 5.0, c.y + 5.0)],
                        Stroke::new(1.6, ic),
                    );
                    painter.line_segment(
                        [pos2(c.x + 5.0, c.y - 5.0), pos2(c.x - 5.0, c.y + 5.0)],
                        Stroke::new(1.6, ic),
                    );
                }
            }
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                match kind {
                    0 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                    _ => ctx.send_viewport_cmd(ViewportCommand::Close),
                }
            }
        }
    }

    /// Sekme çubuğu: Alternatifler · Videolar · Kütüphane · Ayarlar
    fn tab_bar(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let bar = Rect::from_min_size(
            pos2(full.left(), full.top() + TITLEBAR_H),
            vec2(full.width(), TABBAR_H),
        );
        painter.line_segment(
            [bar.left_bottom(), bar.right_bottom()],
            Stroke::new(1.0, p.stroke_soft),
        );

        let mut x = bar.left() + PAD_X - 12.0;
        let font = font_semi(13.0);
        for tab in Tab::ALL {
            let label = tab.label();
            let tw = measure_text(&painter, label, font.clone()).x;
            let w = tw + 44.0;
            let r = Rect::from_min_size(pos2(x, bar.top() + 5.0), vec2(w, TABBAR_H - 10.0));
            let resp = ui.interact(r, Id::unique(("spark-tab", label)), Sense::click());
            let active = self.tab == tab;
            let t = ctx.animate_bool_with_time(
                Id::unique(("spark-tab-anim", label)),
                resp.hovered(),
                0.10,
            );

            if active {
                painter.rect_filled(r, CornerRadius::same(11), with_alpha(p.accent, 0.12));
                painter.rect_stroke(
                    r,
                    CornerRadius::same(11),
                    Stroke::new(1.0, with_alpha(p.accent, 0.30)),
                    StrokeKind::Inside,
                );
            } else if t > 0.01 {
                painter.rect_filled(r, CornerRadius::same(11), with_alpha(p.overlay, 0.06 * t));
            }

            let ic_color = if active {
                p.accent_text
            } else {
                lerp_color(p.text_muted, p.text_secondary, t)
            };
            let ic_center = pos2(r.left() + 20.0, r.center().y);
            match tab {
                Tab::Alternatives => paint_spark(&painter, ic_center, 6.8, ic_color),
                Tab::Videos => paint_video_icon(&painter, ic_center, 16.0, ic_color),
                Tab::Collage => paint_collage_icon(&painter, ic_center, 15.0, ic_color),
                Tab::Library => paint_book_icon(&painter, ic_center, 16.0, ic_color),
                Tab::Settings => paint_gear_icon(&painter, ic_center, 7.5, ic_color),
            }
            let text_color = if active {
                p.text_primary
            } else {
                lerp_color(p.text_muted, p.text_secondary, t)
            };
            painter.text(
                pos2(r.left() + 36.0, r.center().y),
                Align2::LEFT_CENTER,
                label,
                font.clone(),
                text_color,
            );
            if active {
                let uy = bar.bottom() - 1.2;
                painter.line_segment(
                    [pos2(r.left() + 14.0, uy), pos2(r.right() - 14.0, uy)],
                    Stroke::new(2.6, p.accent),
                );
            }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && self.tab != tab {
                self.tab = tab;
                if tab == Tab::Library {
                    self.library.mark_dirty();
                }
                if tab == Tab::Collage {
                    self.collage.on_enter();
                }
                ctx.request_repaint();
            }
            x += w + 6.0;
        }
    }

    /// Çerçevesiz pencere için kenar/köşe boyutlandırma tutamaçları.
    fn resize_handles(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let t = 5.0;
        let c = 12.0;
        let (l, r, tp, b) = (full.left(), full.right(), full.top(), full.bottom());
        let handles: [(ResizeDirection, Rect, CursorIcon); 8] = [
            (
                ResizeDirection::North,
                Rect::from_min_max(pos2(l + c, tp), pos2(r - c, tp + t)),
                CursorIcon::ResizeNorth,
            ),
            (
                ResizeDirection::South,
                Rect::from_min_max(pos2(l + c, b - t), pos2(r - c, b)),
                CursorIcon::ResizeSouth,
            ),
            (
                ResizeDirection::West,
                Rect::from_min_max(pos2(l, tp + c), pos2(l + t, b - c)),
                CursorIcon::ResizeWest,
            ),
            (
                ResizeDirection::East,
                Rect::from_min_max(pos2(r - t, tp + c), pos2(r, b - c)),
                CursorIcon::ResizeEast,
            ),
            (
                ResizeDirection::NorthWest,
                Rect::from_min_max(pos2(l, tp), pos2(l + c, tp + c)),
                CursorIcon::ResizeNorthWest,
            ),
            (
                ResizeDirection::NorthEast,
                Rect::from_min_max(pos2(r - c, tp), pos2(r, tp + c)),
                CursorIcon::ResizeNorthEast,
            ),
            (
                ResizeDirection::SouthWest,
                Rect::from_min_max(pos2(l, b - c), pos2(l + c, b)),
                CursorIcon::ResizeSouthWest,
            ),
            (
                ResizeDirection::SouthEast,
                Rect::from_min_max(pos2(r - c, b - c), pos2(r, b)),
                CursorIcon::ResizeSouthEast,
            ),
        ];
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        for (i, (dir, rect, cursor)) in handles.into_iter().enumerate() {
            let resp = ui.interact(
                rect,
                Id::unique(("spark-resize", i)),
                Sense::click_and_drag(),
            );
            if resp.hovered() || resp.is_pointer_button_down_on() {
                ctx.set_cursor_icon(cursor);
                if pressed && resp.hovered() {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Arama çubuğu (hem büyük hero hem kompakt üst bar)
    // -----------------------------------------------------------------------

    fn search_bar(&mut self, ui: &mut Ui, rect: Rect, big: bool) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let id = Id::unique("spark-search-input");
        let radius = rect.height() * 0.5;
        let cr = CornerRadius::same(radius.round().min(255.0) as u8);

        let (btn_w, btn_h) = if big { (110.0, 44.0) } else { (86.0, 34.0) };
        let btn_rect = Rect::from_min_size(
            pos2(rect.right() - 9.0 - btn_w, rect.center().y - btn_h * 0.5),
            vec2(btn_w, btn_h),
        );
        let input_left = rect.left() + if big { 50.0 } else { 42.0 };
        let t_rect = Rect::from_min_max(
            pos2(input_left, rect.top() + 5.0),
            pos2(btn_rect.left() - 10.0, rect.bottom() - 5.0),
        );

        let is_loading = matches!(self.phase, Phase::Loading { .. });
        let hovered_pill = ui.rect_contains_pointer(rect);
        let focused = ctx.memory(|m| m.has_focus(id));

        let left_rect = Rect::from_min_max(rect.min, pos2(btn_rect.left() - 2.0, rect.bottom()));
        let left_resp = ui.interact(left_rect, Id::unique("spark-search-pill"), Sense::click());
        let btn_resp = ui.interact(btn_rect, Id::unique("spark-search-btn"), Sense::click());
        let hover_btn = btn_resp.hovered() && !is_loading;

        let t_focus = ctx.animate_bool_with_time(
            Id::unique("spark-search-focus-anim"),
            focused || hovered_pill,
            0.16,
        );
        let t_btn =
            ctx.animate_bool_with_time(Id::unique("spark-search-btn-anim"), hover_btn, 0.12);

        // Dış ışıma + kapsül zemini
        if t_focus > 0.01 {
            painter.rect_stroke(
                rect.expand(3.0),
                CornerRadius::same((radius + 3.0).round() as u8),
                Stroke::new(4.0, with_alpha(pal().accent, 0.10 * t_focus)),
                StrokeKind::Outside,
            );
        }
        painter.rect_filled(
            rect,
            cr,
            lerp_color(pal().surface_inset, pal().surface, t_focus),
        );
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(
                1.0,
                lerp_color(pal().stroke_mid, with_alpha(pal().accent, 0.85), t_focus),
            ),
            StrokeKind::Inside,
        );

        // Büyüteç ikonu
        let ic_c = pos2(
            rect.left() + if big { 28.0 } else { 24.0 },
            rect.center().y - 1.0,
        );
        let ic = lerp_color(pal().text_muted, pal().accent, t_focus);
        let ir = if big { 6.5 } else { 5.2 };
        painter.circle_stroke(ic_c, ir, Stroke::new(1.8, ic));
        painter.line_segment(
            [
                ic_c + vec2(ir * 0.72, ir * 0.72),
                ic_c + vec2(ir * 0.72 + 4.5, ir * 0.72 + 4.5),
            ],
            Stroke::new(1.8, ic),
        );

        // Metin girişi
        if self.focus_search {
            self.focus_search = false;
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        }
        let font_size = if big { 15.5 } else { 14.0 };
        let hint = if big {
            "Kanal adı, @handle ya da YouTube bağlantısı…"
        } else {
            "Başka bir kanal ara…"
        };
        let edit = TextEdit::singleline(&mut self.input)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .font(font_regular(font_size))
            .text_color(pal().text_primary)
            .hint_text(
                RichText::new(hint)
                    .color(pal().text_muted)
                    .font(font_regular(font_size - 0.5)),
            )
            .align(Align2::LEFT_CENTER)
            .desired_width(t_rect.width());
        let resp = ui.put(t_rect, edit);

        if left_resp.clicked() {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        }

        // "Ara" düğmesi (veya yükleme göstergesi)
        if is_loading {
            gradient_pill(
                &painter,
                btn_rect,
                btn_h * 0.5,
                with_alpha(pal().accent, 0.40),
                with_alpha(pal().accent_2, 0.40),
            );
            paint_spinner(
                &painter,
                btn_rect.center(),
                btn_h * 0.28,
                ctx.input(|i| i.time) as f32,
                WHITE,
            );
        } else {
            if t_btn > 0.01 {
                paint_glow(
                    &painter,
                    btn_rect.center(),
                    btn_w,
                    pal().accent,
                    0.20 * t_btn,
                );
            }
            let press = if btn_resp.is_pointer_button_down_on() {
                0.07
            } else {
                0.0
            };
            let c0 = lerp_color(
                lerp_color(pal().accent, WHITE, 0.14 * t_btn),
                lerp_color(pal().accent, Color32::BLACK, 0.22),
                press,
            );
            let c1 = lerp_color(
                lerp_color(pal().accent_2, WHITE, 0.14 * t_btn),
                lerp_color(pal().accent_2, Color32::BLACK, 0.22),
                press,
            );
            gradient_pill(&painter, btn_rect, btn_h * 0.5, c0, c1);
            painter.text(
                btn_rect.center(),
                Align2::CENTER_CENTER,
                "Ara",
                font_xbold(if big { 14.5 } else { 13.0 }),
                WHITE,
            );
        }

        if btn_resp.hovered() && !is_loading {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        } else if hovered_pill {
            ctx.set_cursor_icon(CursorIcon::Text);
        }

        let submitted = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let clicked = btn_resp.clicked() && !is_loading;
        if submitted || clicked {
            self.start_search(&ctx);
            self.focus_search = true;
        }
    }

    fn compact_header(&mut self, ui: &mut Ui, area: Rect, right_text: Option<&str>) -> Rect {
        let ctx = ui.ctx().clone();
        let h = 46.0;
        let bar_w = (area.width() * 0.52).clamp(380.0, 580.0);
        let bar_rect = Rect::from_min_size(pos2(area.left(), area.top()), vec2(bar_w, h));
        self.search_bar(ui, bar_rect, false);
        let painter = ui.painter().clone();
        let cy = area.top() + h * 0.5;
        let mut edge = area.right();
        if let Some(t) = right_text {
            let f = font_regular(12.5);
            let tw = measure_text(&painter, t, f.clone()).x;
            painter.text(pos2(edge, cy), Align2::RIGHT_CENTER, t, f, pal().text_muted);
            edge -= tw + 14.0;
        }
        // Alternatiften alternatife geçildiyse: önceki kanalın sonuçlarına dön
        if !self.history.is_empty() && !matches!(self.phase, Phase::Idle) {
            let label = "← Geri";
            let lf = font_semi(12.0);
            let lw = measure_text(&painter, label, lf.clone()).x;
            let w = lw + 30.0;
            let r = Rect::from_min_size(pos2(edge - w, cy - 15.0), vec2(w, 30.0));
            if r.left() > bar_rect.right() + 12.0 {
                let resp = ui.interact(r, Id::unique("spark-alt-back"), Sense::click());
                let t = ctx.animate_bool_with_time(
                    Id::unique("spark-alt-back-anim"),
                    resp.hovered(),
                    0.12,
                );
                let fill = lerp_color(pal().surface_inset, with_alpha(pal().accent, 0.16), t);
                let border = lerp_color(pal().stroke_soft, with_alpha(pal().accent, 0.60), t);
                pill(&painter, r, fill, Some(border));
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    lf,
                    lerp_color(pal().text_secondary, pal().accent_text, t),
                );
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.go_back(&ctx);
                }
            }
        }
        Rect::from_min_max(
            pos2(area.left(), area.top() + h + 16.0),
            pos2(area.right(), area.bottom()),
        )
    }

    // -----------------------------------------------------------------------
    // Boş durum (karşılama)
    // -----------------------------------------------------------------------

    fn ui_idle(&mut self, ui: &mut Ui, area: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let cx = area.center().x;
        let content_w = area.width().min(780.0);
        let x0 = cx - content_w * 0.5;
        let mut y = area.top() + ((area.height() - 560.0) * 0.42).max(4.0);

        // 1) Logo
        let logo_center = pos2(cx, y + 28.0);
        paint_glow(&painter, logo_center, 120.0, pal().accent, 0.22);
        let logo_rect = Rect::from_center_size(logo_center, vec2(56.0, 56.0));
        gradient_pill(&painter, logo_rect, 18.0, pal().accent, pal().accent_2);
        paint_spark(&painter, logo_center, 14.0, WHITE);
        y += 56.0 + 22.0;

        // 2) Başlık (vurgulu kelime renkli)
        let hfont = font_xbold(31.0);
        let mut job = egui::text::LayoutJob::default();
        let tf = |f: &FontId, color: Color32| egui::TextFormat {
            font_id: f.clone(),
            color,
            ..Default::default()
        };
        job.append("Kanala ", 0.0, tf(&hfont, pal().text_primary));
        job.append("alternatif", 0.0, tf(&hfont, pal().accent_hi));
        job.append(" keşfet", 0.0, tf(&hfont, pal().text_primary));
        job.wrap.max_width = f32::INFINITY;
        let hg = painter.layout_job(job);
        let hw = hg.size().x;
        let hh = hg.size().y;
        painter.galley(pos2(cx - hw * 0.5, y), hg, pal().text_primary);
        y += hh + 4.0;
        gradient_pill(
            &painter,
            Rect::from_min_size(pos2(cx - 34.0, y), vec2(68.0, 4.0)),
            2.0,
            pal().accent,
            pal().accent_2,
        );
        y += 4.0 + 20.0;

        // 3) Alt başlık
        let sub = "Bir YouTube kanalı adı, @handle ya da bağlantı ver; o kanalın içeriğine en yakın alternatif kanalları puanlayıp sıralayalım.";
        let sg = g_wrap_centered(
            &painter,
            sub,
            font_regular(14.0),
            pal().text_secondary,
            content_w.min(620.0),
            2,
        );
        let sh = sg.size().y;
        painter.galley(pos2(cx, y), sg, pal().text_secondary);
        y += sh + 26.0;

        // 4) Arama çubuğu
        let bar_rect = Rect::from_min_size(pos2(x0, y), vec2(content_w, 62.0));
        paint_glow(
            &painter,
            bar_rect.center(),
            content_w * 0.6,
            pal().accent_purple,
            0.10,
        );
        self.search_bar(ui, bar_rect, true);
        y += 62.0 + 14.0;

        // 5) Örnek kanallar (Ayarlar → Dene kanalları)
        let examples: Vec<String> = self
            .settings
            .samples
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !examples.is_empty() {
            let ex_font = font_semi(12.0);
            let label = "Dene:";
            let label_w = measure_text(&painter, label, ex_font.clone()).x;
            let chip_h = 30.0;
            let pad_x = 14.0;
            let gap = 8.0;
            let widths: Vec<f32> = examples
                .iter()
                .map(|e| measure_text(&painter, e, ex_font.clone()).x + pad_x * 2.0)
                .collect();
            let total: f32 =
                label_w + 10.0 + widths.iter().sum::<f32>() + gap * (examples.len() as f32 - 1.0);
            let mut ex = cx - total * 0.5;
            painter.text(
                pos2(ex, y + chip_h * 0.5),
                Align2::LEFT_CENTER,
                label,
                ex_font.clone(),
                pal().text_muted,
            );
            ex += label_w + 10.0;
            for (i, e) in examples.iter().enumerate() {
                let r = Rect::from_min_size(pos2(ex, y), vec2(widths[i], chip_h));
                let resp = ui.interact(r, Id::unique(("spark-example", i)), Sense::click());
                let t = ctx.animate_bool_with_time(
                    Id::unique(("spark-example-anim", i)),
                    resp.hovered(),
                    0.12,
                );
                pill(
                    &painter,
                    r,
                    lerp_color(pal().chip_hover, pal().surface_hover, t),
                    Some(lerp_color(pal().stroke_soft, pal().stroke_mid, t)),
                );
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    e.as_str(),
                    ex_font.clone(),
                    lerp_color(pal().text_secondary, pal().text_primary, t),
                );
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.input = e.clone();
                    self.start_search(&ctx);
                }
                ex += widths[i] + gap;
            }
            y += chip_h + 46.0;
        } else {
            y += 46.0;
        }

        // 6) Nasıl çalışır? adım kartları
        let steps: [(&str, &str, &str, Color32); 3] = [
            (
                "01",
                "Kanalı tanı",
                "Son videolar, anahtar kelimeler ve açıklamadan içerik konuları çıkarılır.",
                pal().accent,
            ),
            (
                "02",
                "İlgili videoları tara",
                "Popüler videoların öneri listelerinde görünen benzer kanallar toplanır.",
                pal().accent_2,
            ),
            (
                "03",
                "Alternatifleri puanla",
                "Konu uyumu ve ilgili videolardaki sıklığa göre en yakın kanallar sıralanır.",
                pal().accent_purple,
            ),
        ];
        let gap_c = 16.0;
        let card_w = ((content_w - gap_c * 2.0) / 3.0).floor();
        let card_h = 148.0;
        for (i, (num, title, desc, accent)) in steps.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(x0 + i as f32 * (card_w + gap_c), y),
                vec2(card_w, card_h),
            );
            painter.rect_filled(r, CornerRadius::same(16), pal().surface);
            painter.rect_stroke(
                r,
                CornerRadius::same(16),
                Stroke::new(1.0, pal().stroke_soft),
                StrokeKind::Inside,
            );
            // dekoratif büyük numara
            painter.text(
                pos2(r.right() - 16.0, r.top() + 12.0),
                Align2::RIGHT_TOP,
                *num,
                font_xbold(36.0),
                with_alpha(*accent, 0.16),
            );
            // numara kapsülü
            let pr = Rect::from_min_size(pos2(r.left() + 18.0, r.top() + 18.0), vec2(40.0, 26.0));
            pill(
                &painter,
                pr,
                with_alpha(*accent, 0.14),
                Some(with_alpha(*accent, 0.36)),
            );
            painter.text(
                pr.center(),
                Align2::CENTER_CENTER,
                *num,
                font_xbold(12.0),
                lerp_color(*accent, WHITE, 0.38),
            );
            // başlık
            painter.text(
                pos2(r.left() + 18.0, r.top() + 64.0),
                Align2::LEFT_CENTER,
                *title,
                font_semi(14.5),
                pal().text_primary,
            );
            // açıklama
            let dg = g_wrap(
                &painter,
                desc,
                font_regular(12.0),
                pal().desc,
                card_w - 36.0,
                3,
            );
            painter.galley(pos2(r.left() + 18.0, r.top() + 82.0), dg, pal().desc);
        }

        // 7) Alt bilgi
        painter.text(
            pos2(cx, area.bottom() - 4.0),
            Align2::CENTER_BOTTOM,
            "Enter ile ara  ·  Ctrl+L aramaya odaklan  ·  veriler YouTube'dan canlı alınır",
            font_regular(11.0),
            pal().text_faint,
        );
    }

    // -----------------------------------------------------------------------
    // Yükleniyor (iskelet ekran)
    // -----------------------------------------------------------------------

    fn ui_loading(&mut self, ui: &mut Ui, area: Rect, stage: &str, started: Instant) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let time = ctx.input(|i| i.time) as f32;
        let cx = area.center().x;
        let top = area.top() + 26.0;

        // Üstte: dönen halka + aşama metni + geçen süre
        paint_glow(&painter, pos2(cx, top + 16.0), 120.0, pal().accent, 0.15);
        paint_spinner(&painter, pos2(cx, top + 16.0), 15.0, time, pal().accent);
        painter.text(
            pos2(cx, top + 48.0),
            Align2::CENTER_CENTER,
            stage,
            font_semi(15.0),
            pal().text_primary,
        );
        let elapsed = started.elapsed().as_secs_f32();
        let sub = format!(
            "Kanal sayfaları ve ilgili videolar taranıyor · {:.1} sn",
            elapsed
        );
        painter.text(
            pos2(cx, top + 70.0),
            Align2::CENTER_CENTER,
            sub,
            font_regular(12.0),
            pal().text_muted,
        );

        // Alt kısım: sonuç ekranının iskeleti (solda kaynak paneli, sağda kart ızgarası)
        let grid_top = top + 96.0;
        let gap = 20.0;
        let left_w = 304.0_f32.min(area.width() * 0.4);
        let left = Rect::from_min_max(
            pos2(area.left(), grid_top),
            pos2(area.left() + left_w, area.bottom()),
        );
        let right = Rect::from_min_max(
            pos2(left.right() + gap, grid_top),
            pos2(area.right(), area.bottom()),
        );

        let pulse = 0.5 + 0.5 * (time * 2.2).sin();
        let card_fill = pal().skeleton_card;
        let bar = lerp_color(pal().skeleton_a, pal().skeleton_b, pulse * 0.85);
        let bar2 = lerp_color(card_fill, bar, 0.55);

        // --- Sol: kaynak kanal paneli iskeleti ---
        let panel = Rect::from_min_size(left.min, vec2(left_w, 420.0_f32.min(left.height())));
        painter.rect_filled(panel, CornerRadius::same(20), card_fill);
        painter.rect_stroke(
            panel,
            CornerRadius::same(20),
            Stroke::new(1.0, with_alpha(pal().overlay, 0.04)),
            StrokeKind::Inside,
        );
        let px0 = panel.left() + 22.0;
        let py0 = panel.top() + 22.0;
        painter.circle_filled(pos2(px0 + 35.0, py0 + 35.0), 35.0, bar);
        painter.rect_filled(
            Rect::from_min_size(pos2(px0 + 84.0, py0 + 12.0), vec2(128.0, 15.0)),
            CornerRadius::same(7),
            bar,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(px0 + 84.0, py0 + 38.0), vec2(84.0, 11.0)),
            CornerRadius::same(5),
            bar2,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(px0, py0 + 84.0), vec2(108.0, 24.0)),
            CornerRadius::same(12),
            bar2,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(px0 + 118.0, py0 + 84.0), vec2(92.0, 24.0)),
            CornerRadius::same(12),
            bar2,
        );
        for k in 0..3 {
            let w = [left_w - 44.0, left_w - 44.0, (left_w - 44.0) * 0.7][k];
            painter.rect_filled(
                Rect::from_min_size(pos2(px0, py0 + 128.0 + k as f32 * 19.0), vec2(w, 10.0)),
                CornerRadius::same(5),
                bar2,
            );
        }
        painter.rect_filled(
            Rect::from_min_size(pos2(px0, py0 + 204.0), vec2(96.0, 10.0)),
            CornerRadius::same(5),
            bar2,
        );
        let mut chip_x = px0;
        for w in [72.0_f32, 94.0, 64.0] {
            painter.rect_filled(
                Rect::from_min_size(pos2(chip_x, py0 + 226.0), vec2(w, 26.0)),
                CornerRadius::same(13),
                bar2,
            );
            chip_x += w + 7.0;
        }
        painter.rect_filled(
            Rect::from_min_size(pos2(px0, py0 + 274.0), vec2(112.0, 10.0)),
            CornerRadius::same(5),
            bar2,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(px0, py0 + 296.0), vec2(168.0, 24.0)),
            CornerRadius::same(12),
            bar2,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(px0, panel.bottom() - 64.0), vec2(left_w - 44.0, 42.0)),
            CornerRadius::same(12),
            bar2,
        );

        // --- Sağ: başlık + 2 sütunlu iskelet kartlar ---
        painter.rect_filled(
            Rect::from_min_size(pos2(right.left(), right.top() + 8.0), vec2(196.0, 20.0)),
            CornerRadius::same(9),
            bar,
        );
        painter.rect_filled(
            Rect::from_min_size(
                pos2(right.left() + 208.0, right.top() + 9.0),
                vec2(72.0, 18.0),
            ),
            CornerRadius::same(9),
            bar2,
        );
        painter.rect_filled(
            Rect::from_min_size(
                pos2(right.right() - 178.0, right.top() + 2.0),
                vec2(178.0, 34.0),
            ),
            CornerRadius::same(17),
            bar2,
        );

        let cards_top = right.top() + 56.0;
        let cols: usize = if right.width() >= 600.0 { 2 } else { 1 };
        let card_gap = 14.0;
        let card_w = ((right.width() - card_gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for i in 0..6usize {
            let col = i % cols;
            let row = i / cols;
            let r = Rect::from_min_size(
                pos2(
                    right.left() + col as f32 * (card_w + card_gap),
                    cards_top + row as f32 * (CARD_H + card_gap),
                ),
                vec2(card_w, CARD_H),
            );
            if r.bottom() > area.bottom() - 4.0 {
                break;
            }
            painter.rect_filled(r, CornerRadius::same(16), card_fill);
            painter.rect_stroke(
                r,
                CornerRadius::same(16),
                Stroke::new(1.0, with_alpha(pal().overlay, 0.04)),
                StrokeKind::Inside,
            );
            // avatar
            painter.circle_filled(pos2(r.left() + 44.0, r.top() + 44.0), 28.0, bar);
            let text_left = r.left() + 86.0;
            let pill_w = 84.0;
            let tw = (r.right() - 16.0 - pill_w - 10.0 - text_left).max(60.0);
            // başlık / alt satır
            painter.rect_filled(
                Rect::from_min_size(pos2(text_left, r.top() + 20.0), vec2(tw * 0.72, 14.0)),
                CornerRadius::same(7),
                bar,
            );
            painter.rect_filled(
                Rect::from_min_size(pos2(text_left, r.top() + 44.0), vec2(tw * 0.45, 10.0)),
                CornerRadius::same(5),
                bar2,
            );
            // eşleşme kapsülü
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(r.right() - 16.0 - pill_w, r.top() + 16.0),
                    vec2(pill_w, 24.0),
                ),
                CornerRadius::same(12),
                bar2,
            );
            // açıklama satırları
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(r.left() + 16.0, r.top() + 68.0),
                    vec2(card_w - 32.0, 10.0),
                ),
                CornerRadius::same(5),
                bar2,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(r.left() + 16.0, r.top() + 86.0),
                    vec2((card_w - 32.0) * 0.66, 10.0),
                ),
                CornerRadius::same(5),
                bar2,
            );
            // alt rozet
            painter.rect_filled(
                Rect::from_min_size(pos2(r.left() + 16.0, r.top() + 110.0), vec2(132.0, 18.0)),
                CornerRadius::same(9),
                bar2,
            );
        }
    }

    // -----------------------------------------------------------------------
    // Hata durumu
    // -----------------------------------------------------------------------

    fn ui_error(&mut self, ui: &mut Ui, area: Rect, message: &str) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let w = area.width().min(640.0);
        let mw = w - 80.0;
        let mg = g_wrap_centered(
            &painter,
            message,
            font_regular(13.0),
            pal().text_secondary,
            mw,
            4,
        );
        let mh = mg.size().y;
        let card_h = 136.0 + mh + 30.0 + 42.0 + 26.0;
        let top = area.top() + ((area.height() - card_h) * 0.30).max(0.0);
        let card = Rect::from_min_size(pos2(area.center().x - w * 0.5, top), vec2(w, card_h));
        let cx = card.center().x;

        painter.rect_filled(card, CornerRadius::same(24), pal().surface);
        painter.rect_stroke(
            card,
            CornerRadius::same(24),
            Stroke::new(1.0, pal().stroke_soft),
            StrokeKind::Inside,
        );

        // İkon
        let ic = pos2(cx, card.top() + 54.0);
        let ir = Rect::from_center_size(ic, vec2(58.0, 58.0));
        painter.rect_filled(ir, CornerRadius::same(29), with_alpha(pal().accent, 0.14));
        painter.rect_stroke(
            ir,
            CornerRadius::same(29),
            Stroke::new(1.0, with_alpha(pal().accent, 0.40)),
            StrokeKind::Inside,
        );
        painter.text(
            ic,
            Align2::CENTER_CENTER,
            "!",
            font_xbold(26.0),
            pal().accent_text,
        );

        // Başlık
        painter.text(
            pos2(cx, card.top() + 112.0),
            Align2::CENTER_CENTER,
            "Bir şeyler ters gitti",
            font_xbold(21.0),
            pal().text_primary,
        );

        // Mesaj
        painter.galley(pos2(cx, card.top() + 136.0), mg, pal().text_secondary);
        painter.text(
            pos2(cx, card.top() + 136.0 + mh + 14.0),
            Align2::CENTER_CENTER,
            "Kanal adını veya tam kanal bağlantısını kontrol edip yeniden deneyin.",
            font_regular(11.5),
            pal().text_muted,
        );

        // "Tekrar dene" düğmesi
        let bw = 172.0;
        let bh = 42.0;
        let btn = Rect::from_min_size(
            pos2(cx - bw * 0.5, card.top() + 136.0 + mh + 30.0),
            vec2(bw, bh),
        );
        let resp = ui.interact(btn, Id::unique("spark-retry"), Sense::click());
        let t = ctx.animate_bool_with_time(Id::unique("spark-retry-anim"), resp.hovered(), 0.12);
        if t > 0.01 {
            paint_glow(&painter, btn.center(), bw * 0.9, pal().accent, 0.20 * t);
        }
        gradient_pill(
            &painter,
            btn,
            bh * 0.5,
            lerp_color(pal().accent, WHITE, 0.14 * t),
            lerp_color(pal().accent_2, WHITE, 0.14 * t),
        );
        painter.text(
            btn.center(),
            Align2::CENTER_CENTER,
            "Tekrar dene",
            font_xbold(13.5),
            WHITE,
        );
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
            && let Some(q) = self.last_query.clone()
        {
            self.input = q;
            self.start_search(&ctx);
        }
    }

    // -----------------------------------------------------------------------
    // Sonuçlar
    // -----------------------------------------------------------------------

    fn ui_ready(&mut self, ui: &mut Ui, area: Rect) {
        let Some(out) = self.outcome.clone() else {
            return;
        };
        let gap = 20.0;
        let left_w = 304.0_f32.min(area.width() * 0.4);
        let left = Rect::from_min_max(
            pos2(area.left(), area.top()),
            pos2(area.left() + left_w, area.bottom()),
        );
        let right = Rect::from_min_max(
            pos2(left.right() + gap, area.top()),
            pos2(area.right(), area.bottom()),
        );
        self.ui_source_panel(ui, left, &out);
        self.ui_alternatives(ui, right, &out);
    }

    fn ui_source_panel(&mut self, ui: &mut Ui, rect: Rect, out: &SearchOutcome) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let src = &out.source;
        let pad = 22.0;
        let w = rect.width();
        let inner_w = w - pad * 2.0;
        let x0 = rect.left() + pad;

        // --- Ölçümler ------------------------------------------------------
        let col_w = (inner_w - 70.0 - 14.0).max(60.0);
        let title_g = g_wrap(
            &painter,
            &src.title,
            font_semi(16.0),
            pal().text_primary,
            col_w,
            2,
        );
        let title_h = title_g.size().y;
        let handle_str = src.display_handle();
        let handle_g = g_elide(
            &painter,
            &handle_str,
            font_regular(12.5),
            pal().cyan_text,
            col_w,
        );
        let handle_h = handle_g.size().y;
        let head_h = 70.0_f32.max(title_h + 3.0 + handle_h);

        let mut stat_chips: Vec<String> = Vec::new();
        if !src.subs_text.is_empty() {
            stat_chips.push(src.subs_text.clone());
        }
        if !src.videos_text.is_empty() {
            stat_chips.push(src.videos_text.clone());
        }
        let stat_font = font_semi(11.5);
        let stat_widths: Vec<f32> = stat_chips
            .iter()
            .map(|c| measure_text(&painter, c, stat_font.clone()).x + 22.0)
            .collect();

        let desc_opt = {
            let d = src.description.trim();
            if d.is_empty() {
                None
            } else {
                Some(g_wrap(
                    &painter,
                    d,
                    font_regular(12.5),
                    pal().desc,
                    inner_w,
                    3,
                ))
            }
        };

        let topics: Vec<String> = out.topic_chips.iter().take(10).cloned().collect();
        let topics_place = flow_place(
            &painter,
            &topics,
            &font_semi(11.5),
            10.0,
            7.0,
            inner_w,
            26.0,
        );
        let queries: Vec<String> = out.queries.iter().take(8).cloned().collect();
        let q_place = flow_place(
            &painter,
            &queries,
            &font_semi(11.0),
            9.0,
            6.0,
            inner_w,
            24.0,
        );

        // Toplam yükseklik
        let mut total = pad;
        total += head_h + 14.0;
        if !stat_chips.is_empty() {
            total += 26.0 + 14.0;
        }
        if let Some(d) = &desc_opt {
            total += d.size().y + 14.0;
        }
        if !topics.is_empty() {
            total += 10.0 + 8.0 + topics_place.1 + 14.0;
        }
        if !queries.is_empty() {
            total += 10.0 + 8.0 + q_place.1 + 14.0;
        }
        if out.scanned_video.is_some() {
            total += 20.0 + 14.0;
        }
        total += 42.0 + pad;

        // --- Panel zemini ---------------------------------------------------
        let panel = Rect::from_min_size(rect.min, vec2(w, total));
        painter.rect_filled(panel, CornerRadius::same(20), pal().surface);
        painter.rect_stroke(
            panel,
            CornerRadius::same(20),
            Stroke::new(1.0, pal().stroke_soft),
            StrokeKind::Inside,
        );

        // --- İçerik ---------------------------------------------------------
        let mut y = rect.top() + pad;

        // Avatar + başlık + handle
        let av = Rect::from_min_size(pos2(x0, y), vec2(70.0, 70.0));
        let tex = self.images.avatar(&src.avatar_url);
        paint_avatar(
            &painter,
            av,
            tex.as_ref(),
            &src.title,
            with_alpha(pal().accent, 0.55),
        );
        let tx = x0 + 70.0 + 14.0;
        let block_h = title_h + 3.0 + handle_h;
        let mut ty = y + ((70.0 - block_h).max(0.0)) * 0.5;
        painter.galley(pos2(tx, ty), title_g, pal().text_primary);
        ty += title_h + 3.0;
        if !handle_str.is_empty() {
            painter.galley(pos2(tx, ty), handle_g, pal().cyan_text);
        }
        y += head_h + 14.0;

        // İstatistik kapsülleri
        if !stat_chips.is_empty() {
            let mut sx = x0;
            for (i, c) in stat_chips.iter().enumerate() {
                let r = Rect::from_min_size(pos2(sx, y), vec2(stat_widths[i], 26.0));
                pill(&painter, r, pal().surface_inset, Some(pal().stroke_soft));
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    c,
                    stat_font.clone(),
                    pal().text_secondary,
                );
                sx += stat_widths[i] + 8.0;
            }
            y += 26.0 + 14.0;
        }

        // Açıklama
        if let Some(d) = desc_opt {
            let dh = d.size().y;
            painter.galley(pos2(x0, y), d, pal().desc);
            y += dh + 14.0;
        }

        // Konu etiketleri
        if !topics.is_empty() {
            painter.text(
                pos2(x0, y + 5.0),
                Align2::LEFT_CENTER,
                "İÇERİK KONULARI",
                font_semi(10.0),
                pal().text_muted,
            );
            y += 10.0 + 8.0;
            draw_flow_chips(
                &painter,
                x0,
                y,
                &topics,
                &topics_place.0,
                &font_semi(11.5),
                26.0,
                with_alpha(pal().accent, 0.13),
                with_alpha(pal().accent, 0.34),
                pal().accent_text,
            );
            y += topics_place.1 + 14.0;
        }

        // Arama sorguları
        if !queries.is_empty() {
            painter.text(
                pos2(x0, y + 5.0),
                Align2::LEFT_CENTER,
                "ARAMA SORGULARI",
                font_semi(10.0),
                pal().text_muted,
            );
            y += 10.0 + 8.0;
            draw_flow_chips(
                &painter,
                x0,
                y,
                &queries,
                &q_place.0,
                &font_semi(11.0),
                24.0,
                pal().surface_inset,
                with_alpha(pal().overlay, 0.07),
                pal().text_secondary,
            );
            y += q_place.1 + 14.0;
        }

        // Taranan video
        if let Some(v) = &out.scanned_video {
            let label = "Taranan video";
            let lf = font_semi(10.0);
            painter.text(
                pos2(x0, y + 10.0),
                Align2::LEFT_CENTER,
                label,
                lf.clone(),
                pal().text_muted,
            );
            let lw = measure_text(&painter, label, lf).x;
            let g = g_elide(
                &painter,
                v,
                font_regular(11.5),
                pal().text_secondary,
                inner_w - lw - 10.0,
            );
            painter.galley(pos2(x0 + lw + 10.0, y), g, pal().text_secondary);
            y += 20.0 + 14.0;
        }

        // "Kanalı YouTube'da aç" + "Üye ol" düğmeleri
        let sub_w = 104.0;
        let sub_gap = 8.0;
        let btn_w = (inner_w - sub_w - sub_gap).max(60.0);
        let btn = Rect::from_min_size(pos2(x0, y), vec2(btn_w, 42.0));
        let resp = ui.interact(btn, Id::unique("spark-open-source"), Sense::click());
        let t =
            ctx.animate_bool_with_time(Id::unique("spark-open-source-anim"), resp.hovered(), 0.14);
        let fill = lerp_color(
            with_alpha(pal().accent, 0.14),
            with_alpha(pal().accent, 0.26),
            t,
        );
        let border = lerp_color(
            with_alpha(pal().accent, 0.42),
            with_alpha(pal().accent, 0.78),
            t,
        );
        painter.rect_filled(btn, CornerRadius::same(12), fill);
        painter.rect_stroke(
            btn,
            CornerRadius::same(12),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        let label = "Kanalı YouTube'da aç";
        let lf = font_semi(13.0);
        let tw = measure_text(&painter, label, lf.clone()).x;
        let icon_w = 16.0;
        let sx = btn.center().x - (icon_w + 8.0 + tw) * 0.5;
        let cy = btn.center().y;
        let ic = lerp_color(pal().accent_text, WHITE, t);
        // dışa açılan bağlantı ikonu
        let box_r = Rect::from_min_size(pos2(sx, cy - 5.0), vec2(9.5, 9.5));
        painter.rect_stroke(
            box_r,
            CornerRadius::same(2),
            Stroke::new(1.4, ic),
            StrokeKind::Inside,
        );
        painter.line_segment(
            [pos2(sx + 3.0, cy + 2.0), pos2(sx + 12.0, cy - 7.0)],
            Stroke::new(1.4, ic),
        );
        painter.line_segment(
            [pos2(sx + 7.0, cy - 7.0), pos2(sx + 12.0, cy - 7.0)],
            Stroke::new(1.4, ic),
        );
        painter.line_segment(
            [pos2(sx + 12.0, cy - 7.0), pos2(sx + 12.0, cy - 2.0)],
            Stroke::new(1.4, ic),
        );
        painter.text(
            pos2(sx + icon_w + 8.0, cy),
            Align2::LEFT_CENTER,
            label,
            lf,
            lerp_color(pal().accent_text, WHITE, t),
        );
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            let toast = format!("{} · YouTube'da açılıyor", src.title);
            self.open_url(&src.url, &toast);
        }
        let sub_rect = Rect::from_min_size(pos2(x0 + btn_w + sub_gap, y), vec2(sub_w, 42.0));
        let subscribed = subscriptions::contains(&self.subs, src);
        if sub_button(ui, sub_rect, "spark-source-sub", subscribed, 12.5) {
            let ch = src.clone();
            self.toggle_subscription(&ch);
        }
    }

    fn ui_alternatives(&mut self, ui: &mut Ui, area: Rect, out: &SearchOutcome) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();

        // Filtre + sıralama
        let filter_folded = text::fold_tr(self.filter.trim());
        let filter_tokens: Vec<&str> = filter_folded.split_whitespace().collect();
        let mut list: Vec<&Alternative> = if filter_tokens.is_empty() {
            out.alternatives.iter().collect()
        } else {
            // Önce birebir (katlanmış) alt dizgi eşleşmesi: öngörülebilir sonuç verir.
            let strict: Vec<&Alternative> = out
                .alternatives
                .iter()
                .filter(|a| {
                    let hay = text::fold_tr(&format!(
                        "{} {} {} {}",
                        a.channel.title,
                        a.channel.handle,
                        a.channel.subs_text,
                        a.channel.description
                    ));
                    filter_tokens.iter().all(|t| hay.contains(t))
                })
                .collect();
            if strict.is_empty() {
                // Yazım hatasına toleranslı yedek: başlık + handle üzerinde bulanık arama.
                let matcher = SkimMatcherV2::default();
                let mut scored: Vec<(i64, &Alternative)> = out
                    .alternatives
                    .iter()
                    .filter_map(|a| {
                        let hay =
                            text::fold_tr(&format!("{} {}", a.channel.title, a.channel.handle));
                        matcher.fuzzy_match(&hay, &filter_folded).map(|s| (s, a))
                    })
                    .collect();
                scored.sort_by_key(|a| std::cmp::Reverse(a.0));
                scored.into_iter().map(|(_, a)| a).collect()
            } else {
                strict
            }
        };
        match self.sort_mode {
            SortMode::Similarity => list.sort_by(|a, b| {
                b.match_pct
                    .cmp(&a.match_pct)
                    .then_with(|| b.score.total_cmp(&a.score))
            }),
            SortMode::Subs => list.sort_by(|a, b| {
                b.channel
                    .subs
                    .unwrap_or(0)
                    .cmp(&a.channel.subs.unwrap_or(0))
                    .then_with(|| b.match_pct.cmp(&a.match_pct))
            }),
        }

        // --- Başlık satırı --------------------------------------------------
        let header_h = 38.0;
        let title_g = painter.layout_no_wrap(
            "Alternatif Kanallar".to_string(),
            font_bold(18.5),
            pal().text_primary,
        );
        let tw = title_g.size().x;
        let th = title_g.size().y;
        painter.galley(
            pos2(area.left(), area.top() + (header_h - th) * 0.5),
            title_g,
            pal().text_primary,
        );

        let count_text = format!("{} kanal", list.len());
        let cf = font_semi(11.5);
        let cw = measure_text(&painter, &count_text, cf.clone()).x + 20.0;
        let chip_r = Rect::from_min_size(
            pos2(
                area.left() + tw + 12.0,
                area.top() + (header_h - 24.0) * 0.5,
            ),
            vec2(cw, 24.0),
        );
        pill(
            &painter,
            chip_r,
            with_alpha(pal().accent, 0.14),
            Some(with_alpha(pal().accent, 0.36)),
        );
        painter.text(
            chip_r.center(),
            Align2::CENTER_CENTER,
            &count_text,
            cf,
            pal().accent_text,
        );

        // Segment kontrolü: [Benzerlik | Abone]
        let seg_w = 178.0;
        let seg_h = 36.0;
        let seg = Rect::from_min_size(
            pos2(area.right() - seg_w, area.top() + (header_h - seg_h) * 0.5),
            vec2(seg_w, seg_h),
        );
        painter.rect_filled(seg, CornerRadius::same(18), pal().surface_inset);
        painter.rect_stroke(
            seg,
            CornerRadius::same(18),
            Stroke::new(1.0, pal().stroke_soft),
            StrokeKind::Inside,
        );
        let half = seg_w * 0.5;
        for (i, (label, mode)) in [
            ("Benzerlik", SortMode::Similarity),
            ("Abone", SortMode::Subs),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(seg.left() + i as f32 * half, seg.top()),
                vec2(half, seg_h),
            );
            let selected = self.sort_mode == mode;
            let resp = ui.interact(r, Id::unique(("spark-sort", i)), Sense::click());
            let t = ctx.animate_bool_with_time(
                Id::unique(("spark-sort-anim", i)),
                resp.hovered() && !selected,
                0.12,
            );
            if selected {
                painter.rect_filled(r.shrink(3.0), CornerRadius::same(15), pal().segment_active);
                painter.rect_stroke(
                    r.shrink(3.0),
                    CornerRadius::same(15),
                    Stroke::new(1.0, pal().stroke_mid),
                    StrokeKind::Inside,
                );
            }
            let color = if selected {
                pal().text_primary
            } else {
                lerp_color(pal().text_muted, pal().text_secondary, t)
            };
            let font = if selected {
                font_semi(12.5)
            } else {
                font_regular(12.5)
            };
            painter.text(r.center(), Align2::CENTER_CENTER, label, font, color);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected {
                self.sort_mode = mode;
            }
        }

        // Filtre kutusu
        let controls_left_min = chip_r.right() + 16.0;
        let fw = (seg.left() - 10.0 - controls_left_min).clamp(140.0, 240.0);
        let f_rect = Rect::from_min_size(
            pos2(seg.left() - 10.0 - fw, seg.center().y - 18.0),
            vec2(fw, 36.0),
        );
        self.filter_box(ui, f_rect);

        // --- Alt bilgi ------------------------------------------------------
        let foot_y = area.bottom() - 6.0;
        paint_spark(
            &painter,
            pos2(area.left() + 5.0, foot_y - 5.0),
            4.5,
            with_alpha(pal().accent, 0.85),
        );
        painter.text(
            pos2(area.left() + 14.0, foot_y),
            Align2::LEFT_BOTTOM,
            "SpARK",
            font_semi(10.5),
            pal().text_faint,
        );
        painter.text(
            pos2(area.right(), foot_y),
            Align2::RIGHT_BOTTOM,
            "Bir karta tıklayın: o kanalın alternatifleri aranır · veriler YouTube'dan canlı alınır",
            font_regular(10.5),
            pal().text_faint,
        );

        let grid_top = area.top() + header_h + 14.0;
        let grid_bottom = area.bottom() - 24.0;
        let grid_area =
            Rect::from_min_max(pos2(area.left(), grid_top), pos2(area.right(), grid_bottom));

        // Boş durum
        if list.is_empty() {
            let (title, hint) = if filter_folded.is_empty() {
                (
                    "Bu kanala yakın bir alternatif bulunamadı",
                    "Farklı bir kanal adı deneyin ya da kanalın tam bağlantısını yapıştırın.",
                )
            } else {
                (
                    "Filtreyle eşleşen kanal yok",
                    "Filtreyi temizleyip tüm alternatiflere göz atabilirsiniz.",
                )
            };
            let cw2 = grid_area.width().min(540.0);
            let card = Rect::from_min_size(
                pos2(grid_area.center().x - cw2 * 0.5, grid_area.top() + 36.0),
                vec2(cw2, 132.0),
            );
            painter.rect_filled(card, CornerRadius::same(18), pal().surface);
            painter.rect_stroke(
                card,
                CornerRadius::same(18),
                Stroke::new(1.0, pal().stroke_soft),
                StrokeKind::Inside,
            );
            painter.text(
                pos2(card.center().x, card.top() + 50.0),
                Align2::CENTER_CENTER,
                title,
                font_semi(15.0),
                pal().text_primary,
            );
            let g = g_wrap_centered(
                &painter,
                hint,
                font_regular(12.5),
                pal().text_muted,
                cw2 - 48.0,
                2,
            );
            painter.galley(
                pos2(card.center().x, card.top() + 74.0),
                g,
                pal().text_muted,
            );
            return;
        }

        // --- Kart ızgarası --------------------------------------------------
        let gap = 14.0;
        let mut scroll_to_top = self.scroll_to_top;
        self.scroll_to_top = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(grid_area)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let mut sa = egui::ScrollArea::vertical()
                    .id_salt("spark-alts")
                    .auto_shrink([false, false]);
                if scroll_to_top {
                    sa = sa.vertical_scroll_offset(0.0);
                    scroll_to_top = false;
                }
                sa.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    let avail_w = ui.available_width();
                    let cols: usize = if avail_w >= 600.0 { 2 } else { 1 };
                    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                    let mut idx = 0usize;
                    while idx < list.len() {
                        ui.horizontal(|ui| {
                            for j in 0..cols {
                                let Some(alt) = list.get(idx + j).copied() else {
                                    break;
                                };
                                let (rect, resp) =
                                    ui.allocate_exact_size(vec2(card_w, CARD_H), Sense::click());
                                let id = Id::unique(("spark-alt", alt.channel.id.as_str()));
                                let t = ui.ctx().animate_bool_with_time(
                                    id.with("hover"),
                                    resp.hovered(),
                                    0.13,
                                );
                                let sub_clicked = self.paint_alt_card(ui, rect, alt, t);
                                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                if resp.clicked() && !sub_clicked {
                                    // Tarayıcı açılmaz: bu kanal kaynak olur, kendi alternatifleri aranır.
                                    let ch = alt.channel.clone();
                                    self.drill_into(&ctx, &ch);
                                }
                            }
                        });
                        idx += cols;
                    }
                });
            },
        );
    }

    fn filter_box(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let id = Id::unique("spark-filter-input");
        let focused = ctx.memory(|m| m.has_focus(id));
        let hovered = ui.rect_contains_pointer(rect);
        let radius = rect.height() * 0.5;
        let cr = CornerRadius::same(radius.round() as u8);

        let resp_bg = ui.interact(rect, Id::unique("spark-filter-pill"), Sense::click());
        let t =
            ctx.animate_bool_with_time(Id::unique("spark-filter-anim"), focused || hovered, 0.14);
        painter.rect_filled(rect, cr, lerp_color(pal().surface_inset, pal().surface, t));
        let border = if focused {
            with_alpha(pal().accent, 0.80)
        } else {
            lerp_color(pal().stroke_soft, pal().stroke_mid, t)
        };
        painter.rect_stroke(rect, cr, Stroke::new(1.0, border), StrokeKind::Inside);

        // Küçük büyüteç
        let ic_c = pos2(rect.left() + 18.0, rect.center().y - 0.5);
        let ic = lerp_color(pal().text_muted, pal().text_secondary, t);
        painter.circle_stroke(ic_c, 4.2, Stroke::new(1.5, ic));
        painter.line_segment(
            [ic_c + vec2(3.0, 3.0), ic_c + vec2(5.8, 5.8)],
            Stroke::new(1.5, ic),
        );

        // Temizle düğmesi (metin varsa)
        let clear_w = if self.filter.is_empty() { 0.0 } else { 28.0 };
        let t_rect = Rect::from_min_max(
            pos2(rect.left() + 30.0, rect.top() + 4.0),
            pos2(rect.right() - 6.0 - clear_w, rect.bottom() - 4.0),
        );
        let edit = TextEdit::singleline(&mut self.filter)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .font(font_regular(12.5))
            .text_color(pal().text_primary)
            .hint_text(
                RichText::new("Listede filtrele…")
                    .color(pal().text_muted)
                    .font(font_regular(12.0)),
            )
            .align(Align2::LEFT_CENTER)
            .desired_width(t_rect.width());
        let _ = ui.put(t_rect, edit);

        if resp_bg.clicked() {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        }
        if !self.filter.is_empty() {
            let cr_r = Rect::from_center_size(
                pos2(rect.right() - 18.0, rect.center().y),
                vec2(22.0, 22.0),
            );
            let cresp = ui.interact(cr_r, Id::unique("spark-filter-clear"), Sense::click());
            let ct = ctx.animate_bool_with_time(
                Id::unique("spark-filter-clear-anim"),
                cresp.hovered(),
                0.1,
            );
            if ct > 0.01 {
                painter.rect_filled(
                    cr_r,
                    CornerRadius::same(11),
                    with_alpha(pal().overlay, 0.07 * ct),
                );
            }
            let xc = lerp_color(pal().text_muted, pal().text_primary, ct);
            let c = cr_r.center();
            painter.line_segment(
                [pos2(c.x - 4.0, c.y - 4.0), pos2(c.x + 4.0, c.y + 4.0)],
                Stroke::new(1.4, xc),
            );
            painter.line_segment(
                [pos2(c.x + 4.0, c.y - 4.0), pos2(c.x - 4.0, c.y + 4.0)],
                Stroke::new(1.4, xc),
            );
            if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.filter.clear();
                ctx.memory_mut(|m| m.request_focus(id));
                ctx.request_repaint();
            }
        }
        if hovered {
            ctx.set_cursor_icon(CursorIcon::Text);
        }
    }

    fn paint_alt_card(&mut self, ui: &mut Ui, rect: Rect, alt: &Alternative, t: f32) -> bool {
        let painter = ui.painter().clone();
        let bg = lerp_color(pal().surface, pal().card_hover, t);
        let border = lerp_color(pal().stroke_soft, with_alpha(pal().accent, 0.55), t);
        painter.rect_filled(rect, CornerRadius::same(16), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(16),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        // Avatar
        let av = Rect::from_min_size(
            pos2(rect.left() + 16.0, rect.top() + 16.0),
            vec2(CARD_AVATAR, CARD_AVATAR),
        );
        let tex = self.images.avatar(&alt.channel.avatar_url);
        paint_avatar(
            &painter,
            av,
            tex.as_ref(),
            &alt.channel.title,
            with_alpha(pal().accent, 0.35 + 0.35 * t),
        );

        // Eşleşme kapsülü
        let mtext = format!("%{} eşleşme", alt.match_pct);
        let mf = font_semi(11.0);
        let mw = measure_text(&painter, &mtext, mf.clone()).x + 20.0;
        let mrect = Rect::from_min_size(
            pos2(rect.right() - 16.0 - mw, rect.top() + 16.0),
            vec2(mw, 24.0),
        );
        let (pf, pb, pt) = if alt.match_pct >= 85 {
            (
                with_alpha(pal().accent, 0.20),
                with_alpha(pal().accent_2, 0.48),
                pal().accent_warm,
            )
        } else {
            (
                with_alpha(pal().accent, 0.12),
                with_alpha(pal().accent, 0.32),
                pal().accent_text,
            )
        };
        pill(&painter, mrect, pf, Some(pb));
        painter.text(mrect.center(), Align2::CENTER_CENTER, &mtext, mf, pt);

        // Başlık
        let tx = rect.left() + 86.0;
        let title_w = (mrect.left() - 10.0 - tx).max(60.0);
        let tg = g_elide(
            &painter,
            &alt.channel.title,
            font_semi(15.0),
            pal().text_primary,
            title_w,
        );
        painter.galley(pos2(tx, rect.top() + 15.0), tg, pal().text_primary);

        // Handle + istatistikler
        let line_y = rect.top() + 41.0;
        let handle = alt.channel.display_handle();
        let avail_end = rect.right() - 16.0;
        let mut sx = tx;
        if !handle.is_empty() {
            let hg = g_elide(
                &painter,
                &handle,
                font_regular(12.0),
                pal().cyan_text,
                (avail_end - sx).max(20.0),
            );
            let hw = hg.size().x.min(avail_end - sx);
            painter.galley(pos2(sx, line_y), hg, pal().cyan_text);
            sx += hw + 8.0;
            if sx < avail_end - 6.0 {
                painter.circle_filled(pos2(sx, line_y + 8.0), 1.6, pal().text_faint);
                sx += 10.0;
            }
        }
        let mut stat = String::new();
        if !alt.channel.subs_text.is_empty() {
            stat.push_str(&alt.channel.subs_text);
        }
        if !alt.channel.videos_text.is_empty() {
            if !stat.is_empty() {
                stat.push_str(" · ");
            }
            stat.push_str(&alt.channel.videos_text);
        }
        if !stat.is_empty() && avail_end - sx > 24.0 {
            let sg = g_elide(
                &painter,
                &stat,
                font_regular(12.0),
                pal().text_secondary,
                avail_end - sx,
            );
            painter.galley(pos2(sx, line_y), sg, pal().text_secondary);
        }

        // Açıklama (2 satır) — avatarın altından başlar, logoyla çakışmaz.
        let desc = alt.channel.description.trim();
        if !desc.is_empty() {
            let dg = g_wrap(
                &painter,
                desc,
                font_regular(12.0),
                pal().desc,
                rect.width() - 32.0,
                2,
            );
            painter.galley(pos2(rect.left() + 16.0, av.bottom() + 8.0), dg, pal().desc);
        }

        // Alt satır: solda rozetler, sağda üyelik düğmesi.
        let by = rect.bottom() - 16.0 - 22.0;
        let sub_rect =
            Rect::from_min_size(pos2(rect.right() - 16.0 - 92.0, by - 1.0), vec2(92.0, 24.0));
        // Üyelik düğmesinin üzerindeyken kart ipucu gizlenir (rozetler geri gelir).
        let pointer_on_sub = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| sub_rect.contains(p));
        let hide = ui.ctx().animate_bool_with_time(
            Id::unique(("spark-alt-hint-hide", alt.channel.id.as_str())),
            pointer_on_sub,
            0.12,
        );
        let hint_t = t * (1.0 - hide);
        // Hover'da rozetler tamamen çekilir, yerini tıklama ipucu alır (üst üste binme olmaz).
        let ba = (1.0 - hint_t).clamp(0.0, 1.0);

        let mut bx = rect.left() + 16.0;
        let bf = font_semi(10.5);
        if alt.related_count > 0 {
            let label = format!("İlgili videolarda ×{}", alt.related_count);
            let lw = measure_text(&painter, &label, bf.clone()).x;
            let r = Rect::from_min_size(pos2(bx, by), vec2(lw + 28.0, 22.0));
            pill(
                &painter,
                r,
                with_alpha(pal().surface_inset, ba),
                Some(with_alpha(pal().overlay, 0.07 * ba)),
            );
            painter.circle_filled(
                pos2(r.left() + 11.0, r.center().y),
                2.6,
                with_alpha(pal().accent, ba),
            );
            painter.text(
                pos2(r.left() + 18.0, r.center().y),
                Align2::LEFT_CENTER,
                label,
                bf.clone(),
                with_alpha(pal().text_secondary, ba),
            );
            bx = r.right() + 6.0;
        }
        if alt.from_topic {
            let label = if alt.related_count > 0 {
                "Konu"
            } else {
                "Konu eşleşmesi"
            };
            let lw = measure_text(&painter, label, bf.clone()).x;
            let r = Rect::from_min_size(pos2(bx, by), vec2(lw + 20.0, 22.0));
            if r.right() < rect.right() - 108.0 {
                pill(
                    &painter,
                    r,
                    with_alpha(pal().accent, 0.12 * ba),
                    Some(with_alpha(pal().accent, 0.32 * ba)),
                );
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    bf.clone(),
                    with_alpha(pal().accent_text, ba),
                );
            }
        }
        let subscribed = subscriptions::contains(&self.subs, &alt.channel);
        let id = format!("spark-sub-{}", alt.channel.id);
        let sub_clicked = sub_button(ui, sub_rect, &id, subscribed, 10.5);

        // Hover'da üyelik düğmesinin solunda ipucu: tıklayınca ne olacağı
        if hint_t > 0.03 {
            painter.text(
                pos2(sub_rect.left() - 10.0, by + 11.0),
                Align2::RIGHT_CENTER,
                "Alternatiflerini bul →",
                font_semi(10.5),
                with_alpha(pal().accent_text, hint_t),
            );
        }
        if sub_clicked {
            let ch = alt.channel.clone();
            self.toggle_subscription(&ch);
        }
        sub_clicked
    }

    // -----------------------------------------------------------------------
    // Bildirim (toast)
    // -----------------------------------------------------------------------

    fn ui_toast_layer(&self, ctx: &egui::Context, full: Rect) {
        let Some((msg, until)) = &self.toast else {
            return;
        };
        let rem = until
            .saturating_duration_since(Instant::now())
            .as_secs_f32();
        let passed = TOAST_SECS - rem;
        let alpha = (passed * 8.0).clamp(0.0, 1.0) * (rem * 5.0).clamp(0.0, 1.0);
        if alpha <= 0.02 {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::unique("spark-toast"),
        ));
        let font = font_semi(12.5);
        let tw = measure_text(&painter, msg, font.clone()).x;
        let w = tw + 44.0;
        let r = Rect::from_min_size(
            pos2(full.center().x - w * 0.5, full.bottom() - 26.0 - 46.0),
            vec2(w, 46.0),
        );
        painter.rect_filled(
            r.translate(vec2(0.0, 4.0)),
            CornerRadius::same(23),
            with_alpha(pal().shadow, 0.43 * alpha),
        );
        painter.rect_filled(
            r,
            CornerRadius::same(23),
            with_alpha(pal().toast_bg, 0.957 * alpha),
        );
        painter.rect_stroke(
            r,
            CornerRadius::same(23),
            Stroke::new(1.0, with_alpha(pal().overlay, 0.12 * alpha)),
            StrokeKind::Inside,
        );
        painter.circle_filled(
            pos2(r.left() + 20.0, r.center().y),
            3.6,
            with_alpha(pal().accent_2, alpha),
        );
        painter.text(
            pos2(r.left() + 32.0, r.center().y),
            Align2::LEFT_CENTER,
            msg,
            font,
            with_alpha(WHITE, alpha),
        );
    }
}

// ---------------------------------------------------------------------------
// eframe::App
// ---------------------------------------------------------------------------

impl eframe::App for SpARKApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = pal().bg_deep.to_srgba_unmultiplied();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.images.poll(&ctx);
        self.poll_worker(&ctx);
        self.tick_toast(&ctx);

        // Ctrl+L / Ctrl+K → aktif sekmenin arama alanına odaklan
        if ctx.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND, Key::L) || i.consume_key(Modifiers::COMMAND, Key::K)
        }) {
            match self.tab {
                Tab::Alternatives => self.focus_search = true,
                Tab::Videos => self.videos.focus_input(),
                Tab::Collage => self.collage.focus_input(),
                Tab::Library => self.library.focus_input(),
                Tab::Settings => self.settings_page.focus_input(),
            }
            ctx.request_repaint();
        }

        let full = ui.max_rect();
        let painter = ui.painter().clone();
        paint_background(&painter, full);

        let bar = Rect::from_min_size(full.min, vec2(full.width(), TITLEBAR_H));
        self.title_bar(ui, bar);
        self.tab_bar(ui, full);
        self.resize_handles(ui, full);

        let top = TITLEBAR_H + TABBAR_H;
        let body = Rect::from_min_max(pos2(full.left(), full.top() + top), full.max);
        let inner = Rect::from_min_max(
            pos2(body.left() + PAD_X, body.top() + 10.0),
            pos2(body.right() - PAD_X, body.bottom() - 10.0),
        );

        let mut outbox: Vec<AppMsg> = Vec::new();
        match self.tab {
            Tab::Alternatives => {
                let view = match &self.phase {
                    Phase::Idle => View::Idle,
                    Phase::Loading { stage, started } => View::Loading {
                        stage: stage.clone(),
                        started: *started,
                    },
                    Phase::Error { message } => View::Error(message.clone()),
                    Phase::Ready => View::Ready,
                };
                match view {
                    View::Idle => self.ui_idle(ui, inner),
                    View::Loading { stage, started } => {
                        let right = format!("{:.1} sn", started.elapsed().as_secs_f32());
                        let content = self.compact_header(ui, inner, Some(&right));
                        if matches!(self.phase, Phase::Loading { .. }) {
                            self.ui_loading(ui, content, &stage, started);
                        }
                        ctx.request_repaint_after(Duration::from_millis(40));
                    }
                    View::Error(message) => {
                        let content = self.compact_header(ui, inner, None);
                        if matches!(self.phase, Phase::Error { .. }) {
                            self.ui_error(ui, content, &message);
                        }
                    }
                    View::Ready => {
                        let right = self.outcome.as_ref().map(|o| {
                            format!(
                                "{} alternatif · {:.1} sn",
                                o.alternatives.len(),
                                o.elapsed_ms as f32 / 1000.0
                            )
                        });
                        let content = self.compact_header(ui, inner, right.as_deref());
                        if matches!(self.phase, Phase::Ready) {
                            self.ui_ready(ui, content);
                        }
                    }
                }
            }
            Tab::Videos => {
                self.videos.show(
                    ui,
                    inner,
                    full,
                    &mut self.images,
                    &self.settings,
                    &self.subs,
                    &mut outbox,
                );
            }
            Tab::Collage => {
                self.collage.show(
                    ui,
                    inner,
                    full,
                    &mut self.images,
                    &self.settings,
                    &self.subs,
                    &mut outbox,
                );
            }
            Tab::Library => {
                self.library.show(
                    ui,
                    inner,
                    full,
                    &mut self.images,
                    &self.settings,
                    &mut outbox,
                );
            }
            Tab::Settings => {
                self.settings_page
                    .show(ui, inner, full, &mut self.settings, &mut outbox);
            }
        }

        // Sayfalardan gelen olaylar
        let mut apply_theme = false;
        for msg in outbox.drain(..) {
            match msg {
                AppMsg::OpenUrl(url, toast) => self.open_url(&url, &toast),
                AppMsg::Toast(t) => self.set_toast(&t),
                AppMsg::ApplyTheme => apply_theme = true,
                AppMsg::SaveSettings => {
                    if let Err(e) = self.settings.save() {
                        self.set_toast(&e);
                    }
                }
                AppMsg::ToggleSubscription(ch) => self.toggle_subscription(&ch),
                AppMsg::AddSubscription(ch) => self.add_subscription(&ch),
            }
        }
        if apply_theme {
            set_theme(
                &ctx,
                self.settings.theme == ThemeMode::Light,
                &self.settings.palette,
            );
            if let Err(e) = self.settings.save() {
                self.set_toast(&e);
            }
            ctx.request_repaint();
        }

        self.ui_toast_layer(&ctx, full);
    }
}
