//! "Ayarlar" sekmesi: kütüphane ana dizini (uygulama içi klasör seçici),
//! tema modu (koyu/açık), vurgu paleti, transkript dili, zaman damgası,
//! indirme kalitesi, araç durumu, yalnızca eğitim amaçlı kullanım bildirimi
//! ve üyeliklerin (abone olunan kanallar) yönetimi.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, Id, Layout, Rect, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, pos2, vec2,
};

use crate::i18n::{self, Lang};
use crate::library;
use crate::settings::{self, DownloadQuality, MAX_SAMPLES, Settings, ThemeMode, TranscriptPref};
use crate::subscriptions::{self, Subscription};
use crate::tf;
use crate::theme::*;
use crate::videos;
use crate::widgets::{self, AppMsg, ButtonIcon, PillIcon, PillOpts};
use crate::youtube;

// ---------------------------------------------------------------------------
// Klasör tarayıcı durumu
// ---------------------------------------------------------------------------

struct DirBrowser {
    current: PathBuf,
    typed: String,
    dirs: Vec<PathBuf>,
    error: Option<String>,
    focus: bool,
    scroll_top: bool,
    guard: bool,
}

impl DirBrowser {
    fn open(start: &Path) -> Self {
        let mut cur = if start.is_dir() {
            start.to_path_buf()
        } else {
            settings::home_dir()
        };
        // Var olmayan bir yol girildiyse en yakın var olan üst dizine çık.
        while !cur.is_dir() {
            match cur.parent() {
                Some(p) if !p.as_os_str().is_empty() => cur = p.to_path_buf(),
                _ => {
                    cur = settings::home_dir();
                    break;
                }
            }
        }
        let mut b = Self {
            typed: cur.display().to_string(),
            current: cur,
            dirs: Vec::new(),
            error: None,
            focus: false,
            scroll_top: true,
            guard: true,
        };
        b.load();
        b
    }

    fn load(&mut self) {
        self.dirs.clear();
        self.error = None;
        match std::fs::read_dir(&self.current) {
            Ok(rd) => {
                let mut dirs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| !n.starts_with('.'))
                            .unwrap_or(false)
                    })
                    .collect();
                dirs.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
                self.dirs = dirs;
            }
            Err(e) => {
                self.error = Some(tf!("Klasör okunamadı: {}", e));
            }
        }
        self.typed = self.current.display().to_string();
    }

    fn navigate(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.current = path;
            self.scroll_top = true;
            self.load();
        } else {
            self.error = Some(tf!("Klasör bulunamadı: {}", path.display()));
        }
    }

    fn go_typed(&mut self) {
        let raw = settings::expand_tilde(self.typed.trim());
        if raw.is_empty() {
            return;
        }
        let p = PathBuf::from(&raw);
        if p.is_dir() {
            self.navigate(p);
        } else if p.parent().map(|par| par.is_dir()).unwrap_or(false) {
            // Henüz var olmayan bir hedef: ebeveynine gidip adı koru.
            let parent = p.parent().unwrap().to_path_buf();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.navigate(parent);
            self.typed = p.display().to_string();
            self.error = None;
            let _ = name;
        } else {
            self.error = Some(tf!("Klasör bulunamadı: {}", p.display()));
        }
    }
}

struct Tools {
    ytdlp: Option<String>,
    ffmpeg: bool,
}

fn probe_tools() -> Tools {
    let ytdlp = videos::yt_dlp_version();
    let ffmpeg = std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    Tools { ytdlp, ffmpeg }
}

// ---------------------------------------------------------------------------

/// "Üyelikler" kartında satır içi düzenleme durumu.
struct SubEdit {
    key: String,
    title: String,
    handle: String,
    focus: bool,
}

pub struct SettingsPage {
    browser: Option<DirBrowser>,
    tools: Option<Tools>,
    scroll_top: bool,
    subs_search: String,
    subs_add: String,
    subs_resolving: Option<Receiver<Result<youtube::ChannelInfo, String>>>,
    subs_edit: Option<SubEdit>,
}

impl SettingsPage {
    pub fn new() -> Self {
        Self {
            browser: None,
            tools: None,
            scroll_top: true,
            subs_search: String::new(),
            subs_add: String::new(),
            subs_resolving: None,
            subs_edit: None,
        }
    }

    pub fn focus_input(&mut self) {
        if let Some(b) = &mut self.browser {
            b.focus = true;
        }
    }

    fn changed(&self, outbox: &mut Vec<AppMsg>, toast: &str) {
        outbox.push(AppMsg::ApplyTheme);
        outbox.push(AppMsg::Toast(toast.to_string()));
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        full: Rect,
        settings: &mut Settings,
        subs: &[Subscription],
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        if self.tools.is_none() {
            self.tools = Some(probe_tools());
        }
        self.poll_sub_resolve(outbox);
        let painter = ui.painter().clone();
        let p = pal();

        // --- Başlık ----------------------------------------------------------
        painter.text(
            pos2(area.left() + 2.0, area.top() + 20.0),
            Align2::LEFT_CENTER,
            i18n::tr("Ayarlar"),
            font_xbold(19.0),
            p.text_primary,
        );
        let sub = i18n::tr("Görünüm, kütüphane dizini, transkript ve indirme tercihleri");
        painter.text(
            pos2(
                area.left()
                    + 2.0
                    + measure_text(&painter, i18n::tr("Ayarlar"), font_xbold(19.0)).x
                    + 14.0,
                area.top() + 22.0,
            ),
            Align2::LEFT_CENTER,
            sub,
            font_regular(12.0),
            p.text_muted,
        );
        // Kaydedildi bilgisi
        let sp = tf!("Ayarlar kaydedildi · {}", settings.root_path().display());
        let sg = widgets::g_elide(
            &painter,
            &sp,
            font_regular(11.0),
            p.text_faint,
            area.width() * 0.45,
        );
        let sw = sg.size().x;
        painter.galley(
            pos2(area.right() - sw, area.top() + 22.0 - sg.size().y * 0.5),
            sg,
            p.text_faint,
        );

        let content = Rect::from_min_max(pos2(area.left(), area.top() + 46.0 + 8.0), area.max);
        let gap = 16.0;
        let col_w = ((content.width() - gap) / 2.0).floor();
        let left = Rect::from_min_size(content.min, vec2(col_w, content.height()));
        let right = Rect::from_min_size(
            pos2(content.left() + col_w + gap, content.top()),
            vec2(content.width() - col_w - gap, content.height()),
        );

        let scroll_to_top = self.scroll_top;
        self.scroll_top = false;
        let mut new_root: Option<PathBuf> = None;

        // Sol sütun: Görünüm + Kütüphane
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(left)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let mut sa = egui::ScrollArea::vertical()
                    .id_salt("set-col-left")
                    .auto_shrink([false, false]);
                if scroll_to_top {
                    sa = sa.vertical_scroll_offset(0.0);
                }
                sa.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, gap);
                    let width = ui.available_width();
                    self.ui_language(ui, width, settings, outbox);
                    self.ui_appearance(ui, width, settings, outbox);
                    self.ui_library(ui, width, settings, outbox, &mut new_root);
                    self.ui_samples(ui, width, settings, outbox);
                    ui.add_space(4.0);
                });
            },
        );

        // Sağ sütun: Transkript + Araçlar
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(right)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let mut sa = egui::ScrollArea::vertical()
                    .id_salt("set-col-right")
                    .auto_shrink([false, false]);
                if scroll_to_top {
                    sa = sa.vertical_scroll_offset(0.0);
                }
                sa.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, gap);
                    let width = ui.available_width();
                    self.ui_notice(ui, width);
                    self.ui_transcript(ui, width, settings, outbox);
                    self.ui_subscriptions(ui, width, subs, outbox);
                    self.ui_tools(ui, width, settings, outbox);
                    ui.add_space(4.0);
                });
            },
        );

        if let Some(root) = new_root {
            match settings::ensure_dir(&root) {
                Ok(()) => {
                    settings.root_dir = root.display().to_string();
                    self.changed(outbox, i18n::tr("Kütüphane dizini güncellendi"));
                }
                Err(e) => outbox.push(AppMsg::Toast(e)),
            }
        }

        self.ui_browser(&ctx, full, settings, outbox);
    }

    // -----------------------------------------------------------------------
    // Kart kabuğu yardımcıları
    // -----------------------------------------------------------------------

    fn section_header(painter: &egui::Painter, rect: Rect, title: &str, subtitle: &str) -> f32 {
        let p = pal();
        painter.text(
            pos2(rect.left() + 22.0, rect.top() + 28.0),
            Align2::LEFT_CENTER,
            title,
            font_semi(15.0),
            p.text_primary,
        );
        if !subtitle.is_empty() {
            let tw = measure_text(painter, title, font_semi(15.0)).x;
            painter.text(
                pos2(rect.left() + 22.0 + tw + 10.0, rect.top() + 29.0),
                Align2::LEFT_CENTER,
                subtitle,
                font_regular(11.5),
                p.text_muted,
            );
        }
        54.0
    }

    fn label(painter: &egui::Painter, x: f32, y: f32, text: &str) {
        let p = pal();
        painter.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            text,
            font_regular(12.5),
            p.text_secondary,
        );
    }

    // -----------------------------------------------------------------------
    // Görünüm kartı: tema modu + palet seçimi
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Dil kartı: Türkçe / English
    // -----------------------------------------------------------------------

    fn ui_language(
        &mut self,
        ui: &mut Ui,
        width: f32,
        settings: &mut Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let p = pal();
        let card_h = 54.0 + 52.0 + 14.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        let y = rect.top()
            + Self::section_header(&painter, rect, i18n::tr("Dil"), i18n::tr("arayüz dili"));
        let x0 = rect.left() + 22.0;
        let inner_w = width - 44.0;
        let seg = Rect::from_min_size(pos2(x0, y + 6.0), vec2(inner_w, 38.0));
        let cur = usize::from(settings.lang == Lang::En);
        // Dil adları her zaman kendi dillerinde gösterilir.
        if let Some(i) = widgets::segmented(
            ui,
            seg,
            &[Lang::Tr.label(), Lang::En.label()],
            cur,
            "set-ui-lang",
            12.5,
        ) {
            let new = if i == 1 { Lang::En } else { Lang::Tr };
            if new != settings.lang {
                settings.lang = new;
                i18n::set_lang(new);
                let toast = if new == Lang::En {
                    i18n::tr("Dil İngilizce olarak ayarlandı")
                } else {
                    i18n::tr("Dil Türkçe olarak ayarlandı")
                };
                self.changed(outbox, toast);
                ctx.request_repaint();
            }
        }
    }

    fn ui_appearance(
        &mut self,
        ui: &mut Ui,
        width: f32,
        settings: &mut Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let p = pal();
        let cols = 4usize;
        let pal_gap = 10.0;
        let inner_w = width - 44.0;
        let cell_w = ((inner_w - pal_gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let cell_h = 74.0;
        let rows = PALETTES.len().div_ceil(cols);
        let card_h = 54.0 + 30.0 + 44.0 + 16.0 + rows as f32 * (cell_h + pal_gap) + 14.0;

        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        let mut y = rect.top()
            + Self::section_header(
                &painter,
                rect,
                i18n::tr("Görünüm"),
                i18n::tr("tema ve vurgu rengi"),
            );

        // Tema modu
        let x0 = rect.left() + 22.0;
        Self::label(&painter, x0, y + 14.0, i18n::tr("Tema"));
        let seg = Rect::from_min_size(pos2(x0 + 70.0, y + 14.0 - 17.0), vec2(188.0, 34.0));
        let cur_theme = if settings.theme == ThemeMode::Light {
            1
        } else {
            0
        };
        if let Some(i) = widgets::segmented(
            ui,
            seg,
            &[i18n::tr("Koyu"), i18n::tr("Açık")],
            cur_theme,
            "set-theme",
            12.5,
        ) {
            let mode = if i == 1 {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            if mode != settings.theme {
                settings.theme = mode;
                self.changed(
                    outbox,
                    if i == 1 {
                        i18n::tr("Açık tema uygulandı")
                    } else {
                        i18n::tr("Koyu tema uygulandı")
                    },
                );
            }
        }
        // Küçük ipucu: seçili paletin adı
        let cur_pal = palette_def(&settings.palette);
        painter.text(
            pos2(seg.right() + 12.0, seg.center().y),
            Align2::LEFT_CENTER,
            tf!("Palet: {}", i18n::tr(cur_pal.name)),
            font_regular(11.5),
            p.text_muted,
        );
        y += 44.0;

        // Palet kartları
        let mut clicked_pal: Option<&'static str> = None;
        for (i, def) in PALETTES.iter().enumerate() {
            let r = i / cols;
            let c = i % cols;
            let cr = Rect::from_min_size(
                pos2(
                    x0 + c as f32 * (cell_w + pal_gap),
                    y + r as f32 * (cell_h + pal_gap),
                ),
                vec2(cell_w, cell_h),
            );
            let selected = settings.palette == def.id;
            let resp = ui.interact(cr, Id::unique(("set-pal", def.id)), Sense::click());
            let t = ctx.animate_bool_with_time(
                Id::unique(("set-pal-anim", def.id)),
                resp.hovered(),
                0.10,
            );
            let bg = if selected {
                p.segment_active
            } else {
                lerp_color(p.surface_inset, p.surface_hover, t)
            };
            painter.rect_filled(cr, CornerRadius::same(12), bg);
            let border = if selected {
                with_alpha(def.accent, 0.75)
            } else if t > 0.01 {
                with_alpha(p.overlay, 0.12 * t)
            } else {
                p.stroke_soft
            };
            painter.rect_stroke(
                cr,
                CornerRadius::same(12),
                Stroke::new(if selected { 1.6 } else { 1.0 }, border),
                StrokeKind::Inside,
            );

            // Renk noktaları: degrade şerit + 3 renk
            let sw_w = cell_w - 24.0;
            let sw = Rect::from_min_size(pos2(cr.left() + 12.0, cr.top() + 12.0), vec2(sw_w, 8.0));
            gradient_pill(&painter, sw, 4.0, def.accent, def.accent_2);
            // mini renk noktaları
            for (j, col) in [def.purple, def.cyan, def.accent].iter().enumerate() {
                let cpt = pos2(cr.left() + 18.0 + j as f32 * 14.0, cr.top() + 34.0);
                painter.circle_filled(cpt, 4.5, *col);
            }
            // isim
            painter.text(
                pos2(cr.left() + 12.0, cr.top() + 54.0),
                Align2::LEFT_CENTER,
                i18n::tr(def.name),
                font_semi(12.0),
                if selected {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            );
            if selected {
                let chk = pos2(cr.right() - 16.0, cr.top() + 54.0);
                widgets::paint_check(&painter, chk, 10.0, def.accent);
            } else {
                let hint = i18n::tr(def.hint);
                let hg = widgets::g_elide(
                    &painter,
                    hint,
                    font_regular(10.0),
                    p.text_faint,
                    cell_w - 24.0,
                );
                painter.galley(pos2(cr.left() + 12.0, cr.top() + 61.0), hg, p.text_faint);
            }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                clicked_pal = Some(def.id);
            }
        }
        if let Some(id) = clicked_pal
            && settings.palette != id
        {
            settings.palette = id.to_string();
            let name = i18n::tr(palette_def(id).name);
            self.changed(outbox, &tf!("{} paleti uygulandı", name));
        }
    }

    // -----------------------------------------------------------------------
    // Kütüphane dizini kartı
    // -----------------------------------------------------------------------

    fn ui_library(
        &mut self,
        ui: &mut Ui,
        width: f32,
        settings: &mut Settings,
        _outbox: &mut Vec<AppMsg>,
        new_root: &mut Option<PathBuf>,
    ) {
        let p = pal();
        let card_h = 218.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        Self::section_header(
            &painter,
            rect,
            i18n::tr("Kütüphane"),
            i18n::tr("ana dizin ve istatistikler"),
        );
        let x0 = rect.left() + 22.0;
        let inner_w = width - 44.0;

        // Dizin kutusu
        let path_box = Rect::from_min_size(pos2(x0, rect.top() + 62.0), vec2(inner_w, 48.0));
        painter.rect_filled(path_box, CornerRadius::same(12), p.surface_inset);
        painter.rect_stroke(
            path_box,
            CornerRadius::same(12),
            Stroke::new(1.0, p.stroke_soft),
            StrokeKind::Inside,
        );
        widgets::paint_folder_icon(
            &painter,
            pos2(path_box.left() + 22.0, path_box.center().y),
            16.0,
            p.accent_text,
        );
        let root = settings.root_path();
        let pg = widgets::g_elide(
            &painter,
            &root.display().to_string(),
            font_regular(12.5),
            p.text_primary,
            path_box.width() - 52.0,
        );
        painter.galley(
            pos2(
                path_box.left() + 40.0,
                path_box.center().y - pg.size().y * 0.5,
            ),
            pg,
            p.text_primary,
        );

        // Düğmeler: Klasör seç… / Dizini aç
        let by = path_box.bottom() + 12.0;
        let pick_rect = Rect::from_min_size(pos2(x0, by), vec2(136.0, 36.0));
        if widgets::primary_button(
            ui,
            pick_rect,
            i18n::tr("Klasör seç…"),
            "set-pick-root",
            true,
            12.5,
        ) {
            self.browser = Some(DirBrowser::open(&root));
        }
        let open_rect = Rect::from_min_size(pos2(pick_rect.right() + 8.0, by), vec2(116.0, 36.0));
        if widgets::subtle_button(
            ui,
            open_rect,
            i18n::tr("Dizini aç"),
            "set-open-root",
            false,
            true,
            12.5,
        ) {
            let _ = settings::ensure_dir(&root);
            library::reveal_in_file_manager(&root);
        }
        // İstatistikler (sağda)
        if let Some(b) = &self.browser {
            let _ = b;
        }
        let stats = library::library_stats(&root);
        let st_txt = format!(
            "{} · {} · {} · {}",
            i18n::count(stats.channels, "kanal", "channel", "channels"),
            i18n::count(stats.transcripts, "transkript", "transcript", "transcripts"),
            i18n::count(stats.videos, "video", "video", "videos"),
            library::human_bytes(stats.bytes)
        );
        let sg = widgets::g_elide(
            &painter,
            &st_txt,
            font_regular(11.0),
            p.text_muted,
            inner_w - 280.0,
        );
        let sw = sg.size().x;
        painter.galley(
            pos2(rect.right() - 22.0 - sw, by + 18.0 - sg.size().y * 0.5),
            sg,
            p.text_muted,
        );

        // Açıklama
        let hint = i18n::tr(
            "Transkriptler ve indirilen videolar bu dizin altında kanal adıyla açılan klasörlerde saklanır: <Kanal Adı>/transkriptler ve <Kanal Adı>/videolar.",
        );
        let hg = widgets::g_wrap(&painter, hint, font_regular(11.5), p.text_muted, inner_w, 2);
        painter.galley(pos2(x0, by + 48.0), hg, p.text_muted);
        let _ = new_root;
    }

    // -----------------------------------------------------------------------
    // "Dene kanalları" kartı: hazır örnek çiplerin düzenlenmesi
    // -----------------------------------------------------------------------

    fn ui_samples(
        &mut self,
        ui: &mut Ui,
        width: f32,
        settings: &mut Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let p = pal();
        let x0 = 22.0;
        let inner_w = width - x0 * 2.0;
        let row_h = 40.0;
        let row_gap = 6.0;

        // Yerel satırlar: en az 3, en çok MAX_SAMPLES (boş satırlar korunur).
        let mut rows: Vec<String> = settings
            .samples
            .iter()
            .map(|s| s.trim().to_string())
            .collect();
        rows.truncate(MAX_SAMPLES);
        while rows.len() < 3 {
            rows.push(String::new());
        }

        let hint = i18n::tr(
            "Alternatifler ve Videolar sekmelerindeki \"Dene:\" çiplerinde görünür; boş bırakılanlar gizlenir. En fazla 6 kanal.",
        );
        let hint_g = widgets::g_wrap(
            ui.painter(),
            hint,
            font_regular(11.0),
            p.text_faint,
            inner_w.max(100.0),
            2,
        );
        let hint_h = hint_g.size().y;
        let rows_h = rows.len() as f32 * (row_h + row_gap) - row_gap;
        let card_h = 54.0 + 8.0 + rows_h + 12.0 + hint_h + 18.0;

        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        Self::section_header(
            &painter,
            rect,
            i18n::tr("Dene kanalları"),
            i18n::tr("hazır çipler"),
        );

        // Başlık sağında: "+ Kanal ekle"
        let mut add_clicked = false;
        if rows.len() < MAX_SAMPLES {
            let add_rect = Rect::from_min_size(
                pos2(rect.right() - 22.0 - 104.0, rect.top() + 14.0),
                vec2(104.0, 28.0),
            );
            add_clicked = widgets::subtle_button(
                ui,
                add_rect,
                i18n::tr("+ Kanal ekle"),
                "set-sample-add",
                true,
                true,
                11.5,
            );
        }

        let can_delete = rows.len() > 3;
        let del_w = if can_delete { 36.0 } else { 0.0 };
        let field_w = inner_w - del_w;

        let mut y = rect.top() + 54.0 + 8.0;
        let mut submitted: Option<usize> = None;
        let mut delete_idx: Option<usize> = None;
        for (i, row) in rows.iter_mut().enumerate() {
            let r = Rect::from_min_size(pos2(rect.left() + x0, y), vec2(field_w, row_h));
            let field = widgets::pill_input(
                ui,
                r,
                row,
                PillOpts {
                    id: &format!("set-sample-{i}"),
                    hint: i18n::tr("Kanal adı, @handle ya da bağlantı…"),
                    button: None,
                    icon: PillIcon::None,
                    loading: false,
                    font_size: 12.5,
                },
                false,
            );
            if field {
                submitted = Some(i);
            }
            if can_delete {
                let dr = Rect::from_center_size(
                    pos2(r.right() + 8.0 + 14.0, r.center().y),
                    vec2(28.0, 28.0),
                );
                if widgets::icon_button(
                    ui,
                    dr,
                    &format!("set-sample-del-{i}"),
                    true,
                    |pt, c, color| {
                        pt.line_segment(
                            [pos2(c.x - 4.5, c.y - 4.5), pos2(c.x + 4.5, c.y + 4.5)],
                            Stroke::new(1.5, color),
                        );
                        pt.line_segment(
                            [pos2(c.x + 4.5, c.y - 4.5), pos2(c.x - 4.5, c.y + 4.5)],
                            Stroke::new(1.5, color),
                        );
                    },
                ) {
                    delete_idx = Some(i);
                }
            }
            y += row_h + row_gap;
        }

        // Değişiklik tespiti → ayarları kaydet
        let mut changed = false;
        if let Some(i) = delete_idx {
            rows.remove(i);
            changed = true;
        } else if add_clicked {
            rows.push(String::new());
            changed = true;
        } else {
            // Düzenleme için eklenen boş satırlar ayarlara yazılmaz; yalnızca
            // kullanıcı bir satırı doldurduğunda/boşalttığında değişiklik sayılır.
            let mut next: Vec<String> = rows.iter().map(|s| s.trim().to_string()).collect();
            while next.last().map(|s| s.is_empty()).unwrap_or(false) {
                next.pop();
            }
            if next != settings.samples {
                settings.samples = next;
                changed = true;
            }
        }
        if delete_idx.is_some() || add_clicked {
            settings.samples = rows.iter().map(|s| s.trim().to_string()).collect();
        }
        if changed {
            outbox.push(AppMsg::SaveSettings);
            if let Some(i) = submitted {
                let name = settings.samples.get(i).cloned().unwrap_or_default();
                let t = if name.is_empty() {
                    i18n::tr("Dene kanalları kaydedildi").to_string()
                } else {
                    tf!("Dene kanalı kaydedildi: {}", name)
                };
                outbox.push(AppMsg::Toast(t));
            }
        }

        // Alt ipucu
        painter.galley(
            pos2(rect.left() + x0, rect.top() + 54.0 + 8.0 + rows_h + 12.0),
            hint_g,
            p.text_faint,
        );
    }

    // -----------------------------------------------------------------------
    // Transkript + indirme tercihleri kartı
    // -----------------------------------------------------------------------

    fn ui_transcript(
        &mut self,
        ui: &mut Ui,
        width: f32,
        settings: &mut Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let p = pal();
        let card_h = 276.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        Self::section_header(
            &painter,
            rect,
            i18n::tr("Transkript ve indirme"),
            i18n::tr("dil, zaman damgası, kalite"),
        );
        let x0 = rect.left() + 22.0;
        let inner_w = width - 44.0;

        // Dil tercihi
        Self::label(&painter, x0, rect.top() + 78.0, i18n::tr("Altyazı dili"));
        let seg = Rect::from_min_size(pos2(x0, rect.top() + 94.0), vec2(inner_w, 38.0));
        let cur = match settings.transcript_pref {
            TranscriptPref::Auto => 0,
            TranscriptPref::Turkish => 1,
            TranscriptPref::English => 2,
        };
        if let Some(i) = widgets::segmented(
            ui,
            seg,
            &[
                i18n::tr("Otomatik"),
                i18n::tr("Türkçe"),
                i18n::tr("İngilizce"),
            ],
            cur,
            "set-lang",
            12.5,
        ) {
            let v = match i {
                1 => TranscriptPref::Turkish,
                2 => TranscriptPref::English,
                _ => TranscriptPref::Auto,
            };
            if v != settings.transcript_pref {
                settings.transcript_pref = v;
                self.changed(outbox, i18n::tr("Altyazı dili tercihi güncellendi"));
            }
        }
        let lang_hint = match settings.transcript_pref {
            TranscriptPref::Auto => {
                i18n::tr("Önce Türkçe, yoksa İngilizce, yoksa ilk bulunan altyazı.")
            }
            TranscriptPref::Turkish => i18n::tr("Türkçe altyazı; yoksa İngilizceye düşülür."),
            TranscriptPref::English => i18n::tr("İngilizce altyazı; yoksa Türkçeye düşülür."),
        };
        let hg = widgets::g_elide(
            &painter,
            lang_hint,
            font_regular(11.0),
            p.text_faint,
            inner_w,
        );
        painter.galley(pos2(x0, seg.bottom() + 6.0), hg, p.text_faint);

        // Zaman damgası anahtarı
        let ty = seg.bottom() + 34.0;
        Self::label(&painter, x0, ty + 4.0, i18n::tr("Zaman damgalarını ekle"));
        let sub = i18n::tr("Markdown dosyasında her paragrafın başında [mm:ss] damgası olsun.");
        let sg = widgets::g_elide(
            &painter,
            sub,
            font_regular(11.0),
            p.text_faint,
            inner_w - 70.0,
        );
        painter.galley(pos2(x0, ty + 22.0), sg, p.text_faint);
        let tog_rect =
            Rect::from_min_size(pos2(rect.right() - 22.0 - 46.0, ty - 8.0), vec2(46.0, 26.0));
        if toggle(ui, &ctx, tog_rect, settings.timestamps, "set-ts") {
            settings.timestamps = !settings.timestamps;
            self.changed(
                outbox,
                if settings.timestamps {
                    i18n::tr("Zaman damgaları açıldı")
                } else {
                    i18n::tr("Zaman damgaları kapatıldı")
                },
            );
        }

        // Kalite
        let qy = ty + 58.0;
        Self::label(&painter, x0, qy, i18n::tr("Video indirme kalitesi"));
        let qseg = Rect::from_min_size(pos2(x0, qy + 16.0), vec2(inner_w, 38.0));
        let qcur = match settings.download_quality {
            DownloadQuality::Q1080 => 0,
            DownloadQuality::Q720 => 1,
            DownloadQuality::Best => 2,
        };
        if let Some(i) = widgets::segmented(
            ui,
            qseg,
            &["1080p", "720p", i18n::tr("En iyi")],
            qcur,
            "set-quality",
            12.5,
        ) {
            let v = match i {
                1 => DownloadQuality::Q720,
                2 => DownloadQuality::Best,
                _ => DownloadQuality::Q1080,
            };
            if v != settings.download_quality {
                settings.download_quality = v;
                self.changed(outbox, &tf!("İndirme kalitesi: {}", v.label()));
            }
        }
    }

    // -----------------------------------------------------------------------
    // Araçlar / durum kartı
    // -----------------------------------------------------------------------

    fn ui_tools(
        &mut self,
        ui: &mut Ui,
        width: f32,
        settings: &mut Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        let _ = outbox;
        let p = pal();
        let card_h = 206.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        Self::section_header(
            &painter,
            rect,
            i18n::tr("Araçlar"),
            i18n::tr("yt-dlp ve ffmpeg durumu"),
        );
        let x0 = rect.left() + 22.0;
        let tools = self.tools.as_ref();

        let row = |y: f32, name: &str, ok: bool, detail: &str| {
            let p = pal();
            painter.text(
                pos2(x0, y),
                Align2::LEFT_CENTER,
                name,
                font_semi(12.5),
                p.text_primary,
            );
            let pill_r = Rect::from_min_size(
                pos2(x0 + 96.0, y - 11.0),
                vec2(if ok { 78.0 } else { 92.0 }, 22.0),
            );
            if ok {
                pill(
                    &painter,
                    pill_r,
                    with_alpha(p.accent, 0.13),
                    Some(with_alpha(p.accent, 0.34)),
                );
                painter.circle_filled(pos2(pill_r.left() + 12.0, y), 2.5, p.accent);
                painter.text(
                    pos2(pill_r.left() + 20.0, y),
                    Align2::LEFT_CENTER,
                    i18n::tr("hazır"),
                    font_semi(10.5),
                    p.accent_text,
                );
            } else {
                pill(
                    &painter,
                    pill_r,
                    with_alpha(p.accent_text, 0.10),
                    Some(with_alpha(p.accent_text, 0.32)),
                );
                painter.text(
                    pill_r.center(),
                    Align2::CENTER_CENTER,
                    i18n::tr("bulunamadı"),
                    font_semi(10.5),
                    p.accent_text,
                );
            }
            let dg = widgets::g_elide(
                &painter,
                detail,
                font_regular(11.0),
                p.text_muted,
                width - 220.0,
            );
            painter.galley(
                pos2(pill_r.right() + 10.0, y - dg.size().y * 0.5),
                dg,
                p.text_muted,
            );
        };

        let ytdlp_ver = tools.and_then(|t| t.ytdlp.clone());
        let ytdlp_ok = ytdlp_ver.is_some();
        row(
            rect.top() + 76.0,
            "yt-dlp",
            ytdlp_ok,
            ytdlp_ver.as_deref().unwrap_or(i18n::tr(
                "Kurulu değil — transkript ve indirme için gerekli",
            )),
        );
        let ff_ok = tools.map(|t| t.ffmpeg).unwrap_or(false);
        row(
            rect.top() + 106.0,
            "ffmpeg",
            ff_ok,
            if ff_ok {
                i18n::tr("Video birleştirme için hazır")
            } else {
                i18n::tr("Kurulu değil — video birleştirme için gerekli")
            },
        );

        // Sınırlama notu
        let note = i18n::tr(
            "Not: Transkriptler özgün altyazıdan (otomatik ya da elle eklenmiş) alınır; otomatik çeviri altyazıları YouTube tarafından engellendiğinden kullanılmaz.",
        );
        let ng = widgets::g_wrap(
            &painter,
            note,
            font_regular(11.0),
            p.text_faint,
            width - 44.0,
            3,
        );
        painter.galley(pos2(x0, rect.top() + 128.0), ng, p.text_faint);

        // Ayar dosyası yolu
        let sp = settings::settings_path();
        let path_txt = tf!("Ayar dosyası: {}", sp.display());
        let pg = widgets::g_elide(
            &painter,
            &path_txt,
            font_regular(10.5),
            p.text_faint,
            width - 44.0,
        );
        painter.galley(pos2(x0, rect.bottom() - 30.0), pg, p.text_faint);

        // Varsayılana sıfırla
        let reset = Rect::from_min_size(
            pos2(rect.right() - 22.0 - 138.0, rect.bottom() - 46.0),
            vec2(138.0, 30.0),
        );
        if widgets::subtle_button(
            ui,
            reset,
            i18n::tr("Varsayılana dön"),
            "set-reset",
            false,
            true,
            11.5,
        ) {
            let def = Settings::default();
            let keep_root = settings.root_dir.clone();
            *settings = def;
            settings.root_dir = keep_root;
            self.changed(outbox, i18n::tr("Ayarlar varsayılana döndürüldü"));
        }
    }

    // -----------------------------------------------------------------------
    // Yalnızca eğitim amaçlıdır bildirimi
    // -----------------------------------------------------------------------

    fn ui_notice(&self, ui: &mut Ui, width: f32) {
        let p = pal();
        let x0 = 22.0;
        let inner_w = width - x0 * 2.0;
        let body = i18n::tr(
            "SpARK yalnızca eğitim, araştırma ve kişisel öğrenme amacıyla geliştirilmiştir. Hiçbir medya içeriği barındırmaz veya dağıtmaz; telif korumasını, DRM'yi ya da erişim kısıtlarını aşmaz. İndirdiğiniz içeriklerin telif haklarına ve YouTube Hizmet Şartları'na uymak sizin sorumluluğunuzdadır. Ayrıntılar için DISCLAIMER.md.",
        );
        let g = widgets::g_wrap(
            ui.painter(),
            body,
            font_regular(11.5),
            p.text_muted,
            inner_w,
            8,
        );
        let card_h = 54.0 + 6.0 + g.size().y + 16.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        Self::section_header(
            &painter,
            rect,
            i18n::tr("Yalnızca eğitim amaçlıdır"),
            i18n::tr("telif hakları ve sorumluluk"),
        );
        painter.galley(
            pos2(rect.left() + x0, rect.top() + 54.0 + 2.0),
            g,
            p.text_muted,
        );
    }

    // -----------------------------------------------------------------------
    // Üyelikler: listeleme, arama, ekleme, düzenleme, çıkarma
    // -----------------------------------------------------------------------

    fn poll_sub_resolve(&mut self, outbox: &mut Vec<AppMsg>) {
        let msg = match &self.subs_resolving {
            Some(rx) => rx.try_recv(),
            None => return,
        };
        match msg {
            Ok(Ok(ch)) => {
                self.subs_resolving = None;
                self.subs_add.clear();
                outbox.push(AppMsg::AddSubscription(Box::new(ch)));
            }
            Ok(Err(e)) => {
                self.subs_resolving = None;
                outbox.push(AppMsg::Toast(tf!("Kanal bulunamadı: {}", e)));
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.subs_resolving = None;
                outbox.push(AppMsg::Toast(
                    i18n::tr("Kanal araması beklenmedik şekilde kapandı").into(),
                ));
            }
        }
    }

    fn start_sub_resolve(&mut self, ctx: &egui::Context, outbox: &mut Vec<AppMsg>) {
        if self.subs_resolving.is_some() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Kanal aranıyor, lütfen bekleyin").into(),
            ));
            return;
        }
        let q = self.subs_add.trim().to_string();
        if q.is_empty() {
            outbox.push(AppMsg::Toast(
                i18n::tr("Bir kanal adı, @handle ya da bağlantı yazın").into(),
            ));
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.subs_resolving = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let res = youtube::resolve_channel(&q);
            let _ = tx.send(res);
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn ui_subscriptions(
        &mut self,
        ui: &mut Ui,
        width: f32,
        subs: &[Subscription],
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let p = pal();
        let x0 = 22.0;
        let inner_w = width - x0 * 2.0;

        // Arama: başlık, handle, açıklama ve anahtar kelimelerde Türkçe duyarsız.
        let filtered: Vec<&Subscription> = subscriptions::filter(subs, &self.subs_search);

        let row_h = 56.0;
        let row_gap = 6.0;
        let edit_h = 136.0;
        let empty_h = 54.0;
        let list_max_h = 324.0;
        let list_top = 54.0 + 8.0 + 40.0 + 8.0 + 38.0 + 12.0;

        let edit_key = self.subs_edit.as_ref().map(|e| e.key.clone());
        let mut content_h = 0.0f32;
        if filtered.is_empty() {
            content_h = empty_h;
        } else {
            for (i, s) in filtered.iter().enumerate() {
                if i > 0 {
                    content_h += row_gap;
                }
                let is_edit = edit_key
                    .as_deref()
                    .is_some_and(|k| k == subscriptions::channel_key(&s.channel));
                content_h += if is_edit { edit_h } else { row_h };
            }
        }
        let list_h = content_h.min(list_max_h).max(empty_h);
        let card_h = list_top + list_h + 16.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        let painter = ui.painter().clone();
        widgets::card(&painter, rect, 18, p.surface, p.stroke_soft);
        Self::section_header(
            &painter,
            rect,
            i18n::tr("Üyelikler"),
            i18n::tr("abone olunan kanallar"),
        );
        // Sağ üstte (süzülmüş) kanal sayısı
        let cnt = i18n::count(filtered.len(), "kanal", "channel", "channels");
        let cg = widgets::g_elide(&painter, &cnt, font_regular(11.0), p.text_muted, inner_w);
        let cw = cg.size().x;
        painter.galley(
            pos2(
                rect.right() - x0 - cw,
                rect.top() + 29.0 - cg.size().y * 0.5,
            ),
            cg,
            p.text_muted,
        );

        // Ekleme kutusu: kanal adı / @handle / bağlantı + Ekle düğmesi.
        let add_rect = Rect::from_min_size(
            pos2(rect.left() + x0, rect.top() + 62.0),
            vec2(inner_w, 40.0),
        );
        let loading = self.subs_resolving.is_some();
        let submitted = widgets::pill_input(
            ui,
            add_rect,
            &mut self.subs_add,
            PillOpts {
                id: "set-sub-add",
                hint: i18n::tr("Kanal adı, @handle ya da bağlantı…"),
                button: Some(i18n::tr("Ekle")),
                icon: PillIcon::Search,
                loading,
                font_size: 12.5,
            },
            false,
        );
        if submitted && !loading {
            self.start_sub_resolve(&ctx, outbox);
        }

        // Arama kutusu.
        let search_rect = Rect::from_min_size(
            pos2(rect.left() + x0, rect.top() + 110.0),
            vec2(inner_w, 38.0),
        );
        widgets::pill_input(
            ui,
            search_rect,
            &mut self.subs_search,
            PillOpts::search("set-sub-search", i18n::tr("Üyeliklerde ara…"), None),
            false,
        );

        // Liste (kendi kaydırma alanında; kart yüksekliği görünür alanla sınırlı).
        let list_rect = Rect::from_min_size(
            pos2(rect.left() + x0, rect.top() + list_top),
            vec2(inner_w, list_h),
        );
        let mut edit_start: Option<(String, String, String)> = None;
        let mut edit_save: Option<(String, String, String)> = None;
        let mut edit_cancel = false;
        let mut remove_key: Option<String> = None;

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(list_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let sa = egui::ScrollArea::vertical()
                    .id_salt("set-sub-list")
                    .max_height(list_h)
                    .auto_shrink([false, false]);
                sa.show(ui, |ui| {
                    // Liste çizimleri görünüm alanına kırpılan iç painter ile yapılır.
                    let pr = ui.painter().clone();
                    ui.spacing_mut().item_spacing = vec2(0.0, row_gap);
                    let row_w = ui.available_width();

                    if filtered.is_empty() {
                        let msg = if subs.is_empty() {
                            i18n::tr(
                                "Henüz üyelik yok. Yukarıdan kanal ekleyin ya da kartlardaki Üye ol düğmesini kullanın.",
                            )
                        } else {
                            i18n::tr("Üyeliklerde eşleşen kanal yok")
                        };
                        let g = widgets::g_wrap_centered(
                            &pr,
                            msg,
                            font_regular(12.0),
                            p.text_muted,
                            row_w - 20.0,
                            2,
                        );
                        let (r, _) = ui.allocate_exact_size(vec2(row_w, empty_h), Sense::hover());
                        pr.galley(
                            pos2(r.center().x, r.center().y - g.size().y * 0.5),
                            g,
                            p.text_muted,
                        );
                        return;
                    }

                    for s in &filtered {
                        let key = subscriptions::channel_key(&s.channel);
                        let editing = self
                            .subs_edit
                            .as_ref()
                            .is_some_and(|e| e.key == key);
                        if editing {
                            let e = self.subs_edit.as_mut().unwrap();
                            let (r, _) =
                                ui.allocate_exact_size(vec2(row_w, edit_h), Sense::hover());
                            pr.rect_filled(r, CornerRadius::same(12), p.surface_inset);
                            pr.rect_stroke(
                                r,
                                CornerRadius::same(12),
                                Stroke::new(1.0, p.stroke_mid),
                                StrokeKind::Inside,
                            );
                            let pad = 12.0;
                            let field_w = r.width() - pad * 2.0;

                            let title_rect = Rect::from_min_size(
                                pos2(r.left() + pad, r.top() + 12.0),
                                vec2(field_w, 38.0),
                            );
                            let focus = e.focus;
                            e.focus = false;
                            // `pill_input` metin kutusunu `ui.put` ile yerleştirirken
                            // üst düzeni de ilerletir; alanlar ayrı bir çocuk UI'da
                            // çizilir ki düzenleme satırından sonraki satırlar kaymasın.
                            let mut t_ui = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(title_rect)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            widgets::pill_input(
                                &mut t_ui,
                                title_rect,
                                &mut e.title,
                                PillOpts {
                                    id: "set-sub-edit-title",
                                    hint: i18n::tr("Kanal adı"),
                                    button: None,
                                    icon: PillIcon::None,
                                    loading: false,
                                    font_size: 12.5,
                                },
                                focus,
                            );
                            let handle_rect = Rect::from_min_size(
                                pos2(r.left() + pad, r.top() + 56.0),
                                vec2(field_w, 38.0),
                            );
                            let mut h_ui = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(handle_rect)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            widgets::pill_input(
                                &mut h_ui,
                                handle_rect,
                                &mut e.handle,
                                PillOpts {
                                    id: "set-sub-edit-handle",
                                    hint: "@handle",
                                    button: None,
                                    icon: PillIcon::None,
                                    loading: false,
                                    font_size: 12.5,
                                },
                                false,
                            );

                            let cancel_rect = Rect::from_min_size(
                                pos2(r.left() + pad, r.top() + 98.0),
                                vec2(74.0, 30.0),
                            );
                            let save_rect = Rect::from_min_size(
                                pos2(r.right() - pad - 86.0, r.top() + 98.0),
                                vec2(86.0, 30.0),
                            );
                            if widgets::subtle_button(
                                ui,
                                cancel_rect,
                                i18n::tr("İptal"),
                                "set-sub-edit-cancel",
                                false,
                                true,
                                11.5,
                            ) {
                                edit_cancel = true;
                            }
                            if widgets::subtle_button(
                                ui,
                                save_rect,
                                i18n::tr("Kaydet"),
                                "set-sub-edit-save",
                                true,
                                true,
                                11.5,
                            ) {
                                edit_save =
                                    Some((e.key.clone(), e.title.clone(), e.handle.clone()));
                            }
                        } else {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(row_w, row_h), Sense::hover());
                            let t = ctx.animate_bool_with_time(
                                Id::unique(("set-sub-row-anim", key.as_str())),
                                resp.hovered(),
                                0.10,
                            );
                            pr.rect_filled(
                                r,
                                CornerRadius::same(12),
                                lerp_color(p.surface_inset, p.surface_hover, t),
                            );
                            pr.rect_stroke(
                                r,
                                CornerRadius::same(12),
                                Stroke::new(1.0, p.stroke_soft),
                                StrokeKind::Inside,
                            );

                            // Avatar
                            let av = Rect::from_center_size(
                                pos2(r.left() + 34.0, r.center().y),
                                vec2(30.0, 30.0),
                            );
                            paint_avatar(&pr, av, None, &s.channel.title, p.stroke_soft);

                            // Sağdaki düğmeler
                            let del_rect = Rect::from_min_size(
                                pos2(r.right() - 10.0 - 68.0, r.center().y - 14.0),
                                vec2(68.0, 28.0),
                            );
                            let ed_rect = Rect::from_min_size(
                                pos2(del_rect.left() - 6.0 - 78.0, r.center().y - 14.0),
                                vec2(78.0, 28.0),
                            );
                            let txt_w = (ed_rect.left() - 10.0 - (r.left() + 56.0)).max(40.0);

                            // Başlık + alt bilgi (handle · abone · video)
                            let tg = widgets::g_elide(
                                &pr,
                                &s.channel.title,
                                font_semi(12.5),
                                p.text_primary,
                                txt_w,
                            );
                            pr.galley(
                                pos2(r.left() + 56.0, r.center().y - 16.0),
                                tg,
                                p.text_primary,
                            );
                            let mut parts: Vec<String> = Vec::new();
                            let dh = s.channel.display_handle();
                            if !dh.is_empty() {
                                parts.push(dh);
                            }
                            if !s.channel.subs_text.is_empty() {
                                parts.push(i18n::localize_stat(&s.channel.subs_text));
                            }
                            if !s.channel.videos_text.is_empty() {
                                parts.push(i18n::localize_stat(&s.channel.videos_text));
                            }
                            let meta = parts.join(" · ");
                            let mg = widgets::g_elide(
                                &pr,
                                &meta,
                                font_regular(11.0),
                                p.text_muted,
                                txt_w,
                            );
                            pr.galley(
                                pos2(r.left() + 56.0, r.center().y + 2.0),
                                mg,
                                p.text_muted,
                            );

                            if widgets::subtle_button(
                                ui,
                                ed_rect,
                                i18n::tr("Düzenle"),
                                &format!("set-sub-edit-{key}"),
                                false,
                                true,
                                11.0,
                            ) {
                                edit_start = Some((
                                    key.clone(),
                                    s.channel.title.clone(),
                                    s.channel.display_handle(),
                                ));
                            }
                            if widgets::subtle_button(
                                ui,
                                del_rect,
                                i18n::tr("Çıkar"),
                                &format!("set-sub-remove-{key}"),
                                false,
                                true,
                                11.0,
                            ) {
                                remove_key = Some(key.clone());
                            }
                        }
                    }
                });
            },
        );

        if edit_cancel {
            self.subs_edit = None;
        }
        if let Some((key, title, handle)) = edit_save {
            if title.trim().is_empty() && handle.trim().is_empty() {
                outbox.push(AppMsg::Toast(
                    i18n::tr("Kanal adı veya @handle boş olamaz").into(),
                ));
            } else {
                self.subs_edit = None;
                outbox.push(AppMsg::UpdateSubscription {
                    key,
                    title: title.trim().to_string(),
                    handle: handle.trim().to_string(),
                });
            }
        }
        if let Some((key, title, handle)) = edit_start {
            self.subs_edit = Some(SubEdit {
                key,
                title,
                handle,
                focus: true,
            });
        }
        if let Some(key) = remove_key
            && let Some(s) = subs
                .iter()
                .find(|s| subscriptions::channel_key(&s.channel) == key)
        {
            if self.subs_edit.as_ref().is_some_and(|e| e.key == key) {
                self.subs_edit = None;
            }
            outbox.push(AppMsg::ToggleSubscription(Box::new(s.channel.clone())));
        }
    }

    // -----------------------------------------------------------------------
    // Klasör seçici modalı
    // -----------------------------------------------------------------------

    fn ui_browser(
        &mut self,
        ctx: &egui::Context,
        full: Rect,
        settings: &mut Settings,
        outbox: &mut Vec<AppMsg>,
    ) {
        if self.browser.is_none() {
            return;
        }
        let w = (full.width() - 180.0).clamp(620.0, 820.0);
        let h = (full.height() - 120.0).clamp(420.0, 620.0);
        let card = Rect::from_center_size(full.center(), vec2(w, h));
        let mut close = false;
        let mut picked: Option<PathBuf> = None;
        let mut nav_to: Option<PathBuf> = None;
        let mut typed_go = false;
        let mut refresh = false;

        {
            let b = self.browser.as_mut().unwrap();
            let want_focus = b.focus;
            b.focus = false;
            let guard = std::mem::take(&mut b.guard);
            let closed = widgets::modal(ctx, "set-dir-modal", full, card, |ui, local| {
                let p = pal();
                let pr = ui.painter().clone();
                let cw = local.width();
                let ch = local.height();

                // Başlık
                pr.text(
                    pos2(24.0, 30.0),
                    Align2::LEFT_CENTER,
                    i18n::tr("Kütüphane klasörünü seç"),
                    font_semi(16.5),
                    p.text_primary,
                );
                let sub = i18n::tr(
                    "Transkript ve videolar bu klasör altındaki kanal dizinlerine kaydedilir.",
                );
                let sg = widgets::g_elide(&pr, sub, font_regular(11.5), p.text_muted, cw - 48.0);
                pr.galley(pos2(24.0, 42.0), sg, p.text_muted);

                // Yol girdisi + giriş düğmesi
                let path_rect = Rect::from_min_size(pos2(24.0, 68.0), vec2(cw - 24.0 - 24.0, 40.0));
                let go_rect = Rect::from_min_size(
                    pos2(path_rect.right() - 78.0, path_rect.top() + 5.0),
                    vec2(74.0, 30.0),
                );
                // Kapsül girdi: düğme yok; Git düğmesi ayrı çiziliyor
                let inner_rect = Rect::from_min_max(
                    path_rect.min,
                    pos2(go_rect.left() - 2.0, path_rect.bottom()),
                );
                let typed = &mut b.typed;
                let submitted = widgets::pill_input(
                    ui,
                    inner_rect,
                    typed,
                    PillOpts {
                        id: "set-dir-path",
                        hint: i18n::tr("Klasör yolu yaz…"),
                        button: None,
                        icon: PillIcon::Folder,
                        loading: false,
                        font_size: 13.0,
                    },
                    want_focus,
                );
                if submitted {
                    typed_go = true;
                }
                let go_clicked = widgets::subtle_button(
                    ui,
                    go_rect,
                    i18n::tr("Git"),
                    "set-dir-go",
                    true,
                    true,
                    12.0,
                );
                if go_clicked {
                    typed_go = true;
                }

                // Üst dizin + kısayollar satırı
                let sy = 124.0;
                let up_label = i18n::tr("Üst dizin");
                let up_w = measure_text(&pr, up_label, font_semi(11.5)).x + 46.0;
                let up_rect = Rect::from_min_size(pos2(24.0, sy), vec2(up_w, 30.0));
                let up_enabled = b.current.parent().is_some();
                if widgets::icon_text_button(
                    ui,
                    up_rect,
                    up_label,
                    "set-dir-up",
                    ButtonIcon::ArrowUp,
                    false,
                    up_enabled,
                    11.5,
                ) && let Some(par) = b.current.parent()
                {
                    nav_to = Some(par.to_path_buf());
                }
                let mut sx = up_rect.right() + 8.0;
                let shortcuts: [(&str, &str, PathBuf); 4] = [
                    ("home", i18n::tr("Ev"), settings::home_dir()),
                    (
                        "desktop",
                        i18n::tr("Masaüstü"),
                        settings::home_dir().join("Masaüstü"),
                    ),
                    (
                        "documents",
                        i18n::tr("Belgeler"),
                        settings::home_dir().join("Belgeler"),
                    ),
                    (
                        "downloads",
                        i18n::tr("İndirilenler"),
                        settings::home_dir().join("İndirilenler"),
                    ),
                ];
                for (key, label, path) in shortcuts.iter() {
                    if !path.is_dir() {
                        continue;
                    }
                    let bw = measure_text(&pr, label, font_semi(11.5)).x + 26.0;
                    let r = Rect::from_min_size(pos2(sx, sy), vec2(bw, 30.0));
                    if widgets::subtle_button(
                        ui,
                        r,
                        label,
                        &format!("set-dir-sc-{key}"),
                        false,
                        true,
                        11.5,
                    ) {
                        nav_to = Some(path.clone());
                    }
                    sx = r.right() + 6.0;
                }

                // Hata ya da geçerli dizin bilgisi
                let info_y = 162.0;
                if let Some(err) = &b.error {
                    pr.text(
                        pos2(24.0, info_y),
                        Align2::LEFT_CENTER,
                        err,
                        font_regular(11.5),
                        p.accent_text,
                    );
                }

                // Klasör listesi
                let list_rect = Rect::from_min_max(pos2(24.0, 178.0), pos2(cw - 24.0, ch - 72.0));
                pr.rect_filled(list_rect, CornerRadius::same(12), p.surface_inset);
                pr.rect_stroke(
                    list_rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0, p.stroke_soft),
                    StrokeKind::Inside,
                );
                let dirs: Vec<PathBuf> = b.dirs.clone();
                let cur_name = b
                    .current
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());
                // Kaydırmayı başa alma isteği yalnızca bir kez uygulanır; her karede
                // 0.0 zorlanırsa fare tekerleğiyle kaydırma kalıcı olmaz.
                let scroll_to_top = std::mem::take(&mut b.scroll_top);
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(list_rect.shrink(6.0))
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        let mut sa = egui::ScrollArea::vertical()
                            .id_salt("set-dir-list")
                            .auto_shrink([false, false]);
                        if scroll_to_top {
                            sa = sa.vertical_scroll_offset(0.0);
                        }
                        sa.show(ui, |ui| {
                            // Liste çizimleri görünüm alanına kırpılan iç painter ile yapılır;
                            // dış painter kullanılırsa satırlar listenin dışına taşar.
                            let pr = ui.painter().clone();
                            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                            let row_w = ui.available_width();
                            if dirs.is_empty() {
                                let g = widgets::g_wrap_centered(
                                    &pr,
                                    i18n::tr("Bu klasörde alt klasör yok"),
                                    font_regular(12.0),
                                    p.text_muted,
                                    row_w - 20.0,
                                    1,
                                );
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(row_w, 54.0), Sense::hover());
                                pr.galley(
                                    pos2(r.center().x, r.center().y - g.size().y * 0.5),
                                    g,
                                    p.text_muted,
                                );
                            }
                            for (i, d) in dirs.iter().enumerate() {
                                let name = d
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                let row_h = 34.0;
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
                                let is_cur = cur_name.as_deref() == Some(name.as_str());
                                let t = ctx.animate_bool_with_time(
                                    Id::unique(("set-dir-row-anim", i)),
                                    resp.hovered(),
                                    0.08,
                                );
                                if t > 0.01 {
                                    pr.rect_filled(
                                        r,
                                        CornerRadius::same(8),
                                        lerp_color(p.surface_inset, p.surface_hover, t),
                                    );
                                }
                                let ic_c = pos2(r.left() + 18.0, r.center().y);
                                widgets::paint_folder_icon(
                                    &pr,
                                    ic_c,
                                    14.0,
                                    if is_cur { p.accent_text } else { p.text_muted },
                                );
                                let ng = widgets::g_elide(
                                    &pr,
                                    &name,
                                    font_regular(12.5),
                                    p.text_primary,
                                    row_w - 52.0,
                                );
                                pr.galley(
                                    pos2(r.left() + 34.0, r.center().y - ng.size().y * 0.5),
                                    ng,
                                    p.text_primary,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    nav_to = Some(d.clone());
                                }
                            }
                        });
                    },
                );

                // Alt düğmeler
                let fy = ch - 52.0;
                let cancel = Rect::from_min_size(
                    pos2(cw - 24.0 - 104.0 - 12.0 - 152.0, fy),
                    vec2(104.0, 38.0),
                );
                let choose = Rect::from_min_size(pos2(cw - 24.0 - 152.0, fy), vec2(152.0, 38.0));
                if widgets::subtle_button(
                    ui,
                    cancel,
                    i18n::tr("İptal"),
                    "set-dir-cancel",
                    false,
                    true,
                    12.5,
                ) {
                    close = true;
                }
                if widgets::primary_button(
                    ui,
                    choose,
                    i18n::tr("Bu klasörü seç"),
                    "set-dir-choose",
                    true,
                    12.5,
                ) {
                    // Yazılan yol geçerliyse (ya da henüz oluşturulmamış yeni bir klasörse) onu seç.
                    let raw = settings::expand_tilde(b.typed.trim());
                    let candidate = PathBuf::from(&raw);
                    let chosen = if !raw.is_empty()
                        && candidate != b.current
                        && (candidate.is_dir()
                            || candidate.parent().map(|x| x.is_dir()).unwrap_or(false))
                    {
                        candidate
                    } else {
                        b.current.clone()
                    };
                    picked = Some(chosen);
                }
                // Seçili dizin vurgusu
                let sel_txt = tf!("Seçilecek dizin: {}", b.current.display());
                let selg = widgets::g_elide(
                    &pr,
                    &sel_txt,
                    font_regular(11.0),
                    p.text_muted,
                    cancel.left() - 24.0 - 12.0,
                );
                pr.galley(
                    pos2(24.0, fy + 19.0 - selg.size().y * 0.5),
                    selg,
                    p.text_muted,
                );
            });
            if closed && !guard {
                close = true;
            }
            if typed_go {
                refresh = true;
            }
            if refresh {
                b.go_typed();
            }
        }

        if let Some(dest) = nav_to
            && let Some(b) = self.browser.as_mut()
        {
            b.navigate(dest);
        }
        if let Some(dest) = picked {
            self.browser = None;
            match settings::ensure_dir(&dest) {
                Ok(()) => {
                    settings.root_dir = dest.display().to_string();
                    self.changed(outbox, &tf!("Kütüphane dizini: {}", dest.display()));
                    outbox.push(AppMsg::Toast(
                        i18n::tr("Kütüphane dizini güncellendi").to_string(),
                    ));
                }
                Err(e) => outbox.push(AppMsg::Toast(e)),
            }
        } else if close {
            self.browser = None;
        }
    }
}

// ---------------------------------------------------------------------------
// Yardımcılar
// ---------------------------------------------------------------------------

/// Yuvarlatılmış açma/kapama anahtarı; tıklanınca `true` döner.
fn toggle(ui: &mut Ui, ctx: &egui::Context, rect: Rect, on: bool, id: &str) -> bool {
    let p = pal();
    let resp = ui.interact(rect, Id::unique(id), Sense::click());
    let t = ctx.animate_bool_with_time(Id::unique((id, "anim")), on, 0.14);
    let painter = ui.painter().clone();
    let track = lerp_color(p.surface_inset, p.accent, t);
    let border = if on {
        with_alpha(p.accent, 0.0)
    } else {
        p.stroke_mid
    };
    let _ = &border;
    painter.rect_filled(rect, CornerRadius::same(13), track);
    painter.rect_stroke(
        rect,
        CornerRadius::same(13),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let r = rect.height() * 0.5 - 3.0;
    let x0 = rect.left() + r + 3.0;
    let x1 = rect.right() - r - 3.0;
    let c = pos2(x0 + (x1 - x0) * t, rect.center().y);
    painter.circle_filled(c, r, if on { p.on_accent } else { p.text_muted });
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
