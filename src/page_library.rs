//! "Kütüphane" sekmesi: ana dizindeki kanal klasörlerini tarar, kayıtlı
//! transkript ve videoları listeler; başlık / konu / tarihe göre arar ve
//! transkriptleri uygulama içinde görüntüler.

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, Id, Layout, Rect, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, pos2, vec2,
};

use crate::date;
use crate::i18n;
use crate::images::ImageLoader;
use crate::library::{self, LibraryEntry};
use crate::settings::Settings;
use crate::text;
use crate::tf;
use crate::theme::*;
use crate::widgets::{self, AppMsg, PillIcon, PillOpts};

const CARD_H: f32 = 100.0;
const DAYS: [(&str, Option<i64>); 5] = [
    ("1 Gün", Some(1)),
    ("7 Gün", Some(7)),
    ("30 Gün", Some(30)),
    ("90 Gün", Some(90)),
    ("Tümü", None),
];
const SORTS: [&str; 2] = ["Yeni", "Eski"];

enum LibModal {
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
enum LibAction {
    Open(usize),
    Reveal(usize),
    OpenYoutube(usize),
}

pub struct LibraryPage {
    entries: Vec<LibraryEntry>,
    scanned_root: Option<PathBuf>,
    dirty: bool,
    search: String,
    day: usize,
    sort: usize,
    focus_input: bool,
    scroll_top: bool,
    modal: Option<LibModal>,
    modal_guard: bool,
}

impl LibraryPage {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            scanned_root: None,
            dirty: true,
            search: String::new(),
            day: 4,
            sort: 0,
            focus_input: false,
            scroll_top: false,
            modal: None,
            modal_guard: false,
        }
    }

    pub fn focus_input(&mut self) {
        self.focus_input = true;
    }

    /// Bir sonraki açılışta kütüphaneyi yeniden tarar.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn refresh(&mut self, settings: &Settings) {
        let root = settings.root_path();
        self.entries = library::scan_library(&root);
        self.scanned_root = Some(root);
        self.dirty = false;
    }

    fn poll(&mut self, settings: &Settings) {
        let root = settings.root_path();
        if self.dirty || self.scanned_root.as_ref() != Some(&root) {
            let changed = self.scanned_root.as_ref() != Some(&root);
            self.refresh(settings);
            if changed {
                self.scroll_top = true;
            }
        }
    }

    /// Gün + arama filtresi + sıralama uygulanmış giriş indeksleri.
    fn filtered(&self) -> Vec<usize> {
        let now = date::unix_now();
        let range = DAYS.get(self.day).and_then(|d| d.1);
        let min_ts = range.map(|d| now - d * 86_400);
        let q = text::fold_tr(self.search.trim());
        let tokens: Vec<String> = text::tokenize(&q);
        let mut out: Vec<usize> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if let Some(min) = min_ts {
                match e.published {
                    Some(ts) if ts >= min => {}
                    _ => continue,
                }
            }
            if !tokens.is_empty() {
                let hay = text::fold_tr(&format!(
                    "{} {} {} {} {}",
                    e.title,
                    e.channel_title,
                    e.channel_handle,
                    e.published_label,
                    e.topics.join(" ")
                ));
                let mut ok = true;
                for t in &tokens {
                    if !hay.contains(t.as_str()) {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
            }
            out.push(i);
        }
        let asc = self.sort == 1;
        out.sort_by(|&a, &b| {
            let ea = &self.entries[a];
            let eb = &self.entries[b];
            let pa = ea.published.unwrap_or(i64::MIN);
            let pb = eb.published.unwrap_or(i64::MIN);
            let ord = if asc { pa.cmp(&pb) } else { pb.cmp(&pa) };
            ord.then_with(|| {
                let sa = ea.saved_at.unwrap_or(i64::MIN);
                let sb = eb.saved_at.unwrap_or(i64::MIN);
                if asc { sa.cmp(&sb) } else { sb.cmp(&sa) }
            })
        });
        out
    }

    fn open_entry(&mut self, idx: usize) {
        let Some(e) = self.entries.get(idx) else {
            return;
        };
        if let Some(tp) = e.transcript.clone() {
            match library::read_transcript(&tp) {
                Ok(md) => {
                    let title = md_meta(&md, "Başlık").unwrap_or_else(|| e.title.clone());
                    let mut meta: Vec<String> = Vec::new();
                    if !e.channel_title.is_empty() {
                        meta.push(e.channel_title.clone());
                    }
                    let pl = md_meta(&md, "Yayın")
                        .map(|p| i18n::localize_meta(&p))
                        .unwrap_or_else(|| e.published_label.clone());
                    if !pl.is_empty() {
                        meta.push(pl);
                    }
                    if !e.duration.is_empty() {
                        meta.push(e.duration.clone());
                    }
                    if !e.views_text.is_empty() {
                        meta.push(i18n::localize_stat(&e.views_text));
                    }
                    self.modal_guard = true;
                    self.modal = Some(LibModal::Transcript {
                        title,
                        meta: meta.join("  ·  "),
                        path: tp,
                        md,
                    });
                }
                Err(err) => {
                    self.modal_guard = true;
                    self.modal = Some(LibModal::Message {
                        title: i18n::tr("Transkript açılamadı").to_string(),
                        message: err,
                    });
                }
            }
        } else if let Some(vp) = e.video.clone() {
            library::open_path(&vp);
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
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        self.poll(settings);
        let painter = ui.painter().clone();
        let p = pal();

        // --- Üst satır: arama kapsülü + istatistik + yenile ------------------
        let bar_w = (area.width() * 0.42).clamp(360.0, 560.0);
        let bar_rect = Rect::from_min_size(pos2(area.left(), area.top()), vec2(bar_w, 46.0));
        widgets::pill_input(
            ui,
            bar_rect,
            &mut self.search,
            PillOpts {
                id: "lib-search",
                hint: i18n::tr("Başlık, konu, kanal ya da tarih ara…"),
                button: None,
                icon: PillIcon::Search,
                loading: false,
                font_size: 14.0,
            },
            self.focus_input,
        );
        self.focus_input = false;

        // Sağ taraf: yenile düğmesi + istatistik satırı
        let refresh_btn = Rect::from_min_size(
            pos2(area.right() - 96.0, area.top() + 4.0),
            vec2(96.0, 38.0),
        );
        let refresh_clicked = widgets::subtle_button(
            ui,
            refresh_btn,
            i18n::tr("Yenile"),
            "lib-refresh",
            false,
            true,
            12.0,
        );
        let stats = library::library_stats(&settings.root_path());
        let stats_txt = format!(
            "{} · {} · {} · {}",
            i18n::count(stats.channels, "kanal", "channel", "channels"),
            i18n::count(stats.transcripts, "transkript", "transcript", "transcripts"),
            i18n::count(stats.videos, "video", "video", "videos"),
            library::human_bytes(stats.bytes)
        );
        let sg = widgets::g_elide(
            &painter,
            &stats_txt,
            font_regular(11.5),
            p.text_muted,
            area.width() - bar_w - 130.0,
        );
        let gw = sg.size().x;
        painter.galley(
            pos2(
                area.right() - 106.0 - gw,
                area.top() + 23.0 - sg.size().y * 0.5,
            ),
            sg,
            p.text_muted,
        );

        let content = Rect::from_min_max(pos2(area.left(), area.top() + 46.0 + 8.0), area.max);

        if refresh_clicked {
            self.dirty = true;
            self.poll(settings);
            outbox.push(AppMsg::Toast(tf!(
                "Kütüphane tarandı: {} kayıt",
                self.entries.len()
            )));
            ctx.request_repaint();
        }

        if self.entries.is_empty() && self.search.trim().is_empty() {
            self.ui_empty(ui, content, settings);
        } else {
            self.ui_list(ui, content, images, outbox);
        }

        self.ui_modal(&ctx, full);
    }

    fn ui_empty(&mut self, ui: &mut Ui, area: Rect, settings: &Settings) {
        let painter = ui.painter().clone();
        let p = pal();
        let cw = area.width().min(600.0);
        let ch = 240.0;
        let card = Rect::from_min_size(
            pos2(
                area.center().x - cw * 0.5,
                area.top() + ((area.height() - ch) * 0.5).max(24.0) - 20.0,
            ),
            vec2(cw, ch),
        );
        widgets::card(&painter, card, 18, p.surface, p.stroke_soft);
        let cx = card.center().x;

        let ic = pos2(cx, card.top() + 52.0);
        let ir = Rect::from_center_size(ic, vec2(58.0, 58.0));
        painter.rect_filled(ir, CornerRadius::same(29), with_alpha(p.accent, 0.12));
        widgets::paint_book_icon(&painter, ic, 26.0, p.accent_text);

        painter.text(
            pos2(cx, card.top() + 106.0),
            Align2::CENTER_CENTER,
            i18n::tr("Kütüphaneniz henüz boş"),
            font_semi(16.5),
            p.text_primary,
        );
        let g = widgets::g_wrap_centered(
            &painter,
            i18n::tr(
                "Videolar sekmesinde bir kanal açın, bir videonun transkriptini çıkarın; kayıtlar burada listelensin.",
            ),
            font_regular(12.5),
            p.text_muted,
            cw - 64.0,
            2,
        );
        painter.galley(pos2(cx, card.top() + 128.0), g, p.text_muted);

        // Kök dizin bilgisi
        let root_txt = tf!("Kütüphane dizini: {}", settings.root_path().display());
        let rg = widgets::g_elide(
            &painter,
            &root_txt,
            font_regular(11.0),
            p.text_faint,
            cw - 48.0,
        );
        let rw = rg.size().x;
        let ry = card.bottom() - 34.0;
        widgets::paint_folder_icon(&painter, pos2(cx - rw * 0.5 - 10.0, ry), 13.0, p.text_muted);
        painter.galley(
            pos2(cx - rw * 0.5 + 4.0, ry - rg.size().y * 0.5),
            rg,
            p.text_faint,
        );
    }

    fn ui_list(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        images: &mut ImageLoader,
        outbox: &mut Vec<AppMsg>,
    ) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let p = pal();
        let mut y = area.top();

        // --- Filtre satırı ---------------------------------------------------
        let row_h = 40.0;
        let day_labels: Vec<&str> = DAYS.iter().map(|d| i18n::tr(d.0)).collect();
        let day_rect = Rect::from_min_size(pos2(area.left(), y), vec2(388.0, row_h));
        if let Some(i) = widgets::segmented(ui, day_rect, &day_labels, self.day, "lib-day", 12.5)
            && i != self.day
        {
            self.day = i;
            self.scroll_top = true;
        }
        let sort_rect = Rect::from_min_size(pos2(day_rect.right() + 10.0, y), vec2(168.0, row_h));
        let sort_labels: Vec<&str> = SORTS.iter().map(|s| i18n::tr(s)).collect();
        if let Some(i) =
            widgets::segmented(ui, sort_rect, &sort_labels, self.sort, "lib-sort", 12.5)
            && i != self.sort
        {
            self.sort = i;
            self.scroll_top = true;
        }
        y += row_h + 14.0;

        let filtered = self.filtered();
        let total = self.entries.len();

        if filtered.is_empty() {
            let cw = area.width().min(520.0);
            let card =
                Rect::from_min_size(pos2(area.center().x - cw * 0.5, y + 30.0), vec2(cw, 126.0));
            widgets::card(&painter, card, 18, p.surface, p.stroke_soft);
            let (title, hint) = if !self.search.trim().is_empty() {
                (
                    i18n::tr("Aramayla eşleşen kayıt yok"),
                    i18n::tr("Farklı bir başlık, konu ya da tarih deneyin."),
                )
            } else {
                (
                    i18n::tr("Bu aralıkta kayıt yok"),
                    i18n::tr("Daha geniş bir gün aralığı seçin ya da \"Tümü\"ne bakın."),
                )
            };
            painter.text(
                pos2(card.center().x, card.top() + 46.0),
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
            painter.galley(pos2(card.center().x, card.top() + 70.0), g, p.text_muted);
            painter.text(
                pos2(area.left() + 2.0, area.bottom() - 2.0),
                Align2::LEFT_BOTTOM,
                format!("0 / {}", i18n::count(total, "kayıt", "record", "records")),
                font_regular(10.5),
                p.text_faint,
            );
            return;
        }

        let list_area = Rect::from_min_max(
            pos2(area.left(), y),
            pos2(area.right(), area.bottom() - 18.0),
        );
        let mut actions: Vec<LibAction> = Vec::new();
        let mut scroll_to_top = self.scroll_top;
        self.scroll_top = false;

        {
            let entries = &self.entries;
            let filtered_ref = &filtered;
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(list_area)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    let mut sa = egui::ScrollArea::vertical()
                        .id_salt("spark-library")
                        .auto_shrink([false, false]);
                    if scroll_to_top {
                        sa = sa.vertical_scroll_offset(0.0);
                        scroll_to_top = false;
                    }
                    sa.show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
                        let avail_w = ui.available_width();
                        for &ei in filtered_ref.iter() {
                            let e = &entries[ei];
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(avail_w, CARD_H), Sense::hover());
                            if let Some(act) = paint_lib_card(ui, rect, &resp, images, e, ei) {
                                actions.push(act);
                            }
                        }
                        ui.add_space(10.0);
                    });
                },
            );
        }

        for act in actions {
            match act {
                LibAction::Open(i) => self.open_entry(i),
                LibAction::Reveal(i) => {
                    if let Some(e) = self.entries.get(i) {
                        if let Some(tp) = &e.transcript {
                            library::reveal_in_file_manager(tp);
                        } else if let Some(vp) = &e.video {
                            library::reveal_in_file_manager(vp);
                        } else {
                            library::reveal_in_file_manager(&e.channel_dir);
                        }
                    }
                }
                LibAction::OpenYoutube(i) => {
                    if let Some(e) = self.entries.get(i) {
                        if let Some(tp) = &e.transcript {
                            library::open_path(tp);
                        } else if let Some(vp) = &e.video {
                            library::open_path(vp);
                        } else {
                            let _ = outbox;
                        }
                    }
                }
            }
        }

        // Alt bilgi
        let total_label = i18n::count(total, "kayıt", "record", "records");
        let info = if filtered.len() == total {
            total_label
        } else {
            format!("{} / {total_label}", filtered.len())
        };
        painter.text(
            pos2(area.left() + 2.0, area.bottom() - 2.0),
            Align2::LEFT_BOTTOM,
            info,
            font_regular(10.5),
            p.text_faint,
        );
        if matches!(self.modal, Some(LibModal::Transcript { .. })) {
            ctx.request_repaint_after(Duration::from_millis(200));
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
            Some(LibModal::Transcript {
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
            Some(LibModal::Message { title, message }) => Shown::Message {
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

                let closed = widgets::modal(ctx, "lib-modal-tr", full, card, |ui, local| {
                    let p = pal();
                    let pr = ui.painter().clone();
                    let cw = local.width();
                    let ch = local.height();

                    // Kapat düğmesi
                    let xr = Rect::from_min_size(pos2(cw - 46.0, 14.0), vec2(32.0, 32.0));
                    let xresp = ui.interact(xr, Id::unique("lib-tr-close"), Sense::click());
                    let xt = ctx.animate_bool_with_time(
                        Id::unique("lib-tr-close-anim"),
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
                        "lib-modal-open",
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
                        "lib-modal-reveal",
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
                                .id_salt("lib-tr-scroll")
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
                    Id::unique(("lib-msg", "measure")),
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
                let closed = widgets::modal(ctx, "lib-modal-msg", full, card, |ui, local| {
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
                        "lib-msg-close",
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
// Kart çizimi
// ---------------------------------------------------------------------------

fn paint_lib_card(
    ui: &mut Ui,
    rect: Rect,
    resp: &egui::Response,
    images: &mut ImageLoader,
    e: &LibraryEntry,
    idx: usize,
) -> Option<LibAction> {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let key = format!("lib-card-{}", e.video_id);
    let t = ctx.animate_bool_with_time(Id::unique(key.as_str()), resp.hovered(), 0.13);
    let bg = lerp_color(p.surface, p.card_hover, t);
    let border = lerp_color(p.stroke_soft, with_alpha(p.accent, 0.45), t);
    widgets::card(&painter, rect, 16, bg, border);

    let mut action: Option<LibAction> = None;

    // Avatar
    let av = Rect::from_min_size(
        pos2(rect.left() + 18.0, rect.top() + 18.0),
        vec2(44.0, 44.0),
    );
    let av_tex = images.avatar(&e.avatar_url);
    paint_avatar(
        &painter,
        av,
        av_tex.as_ref(),
        &e.channel_title,
        with_alpha(p.accent, 0.50),
    );

    // Metin sütunu
    let act_w = 116.0;
    let tx = av.right() + 14.0;
    let text_w = (rect.right() - act_w - tx - 14.0).max(90.0);

    let tg = widgets::g_elide(&painter, &e.title, font_semi(14.5), p.text_primary, text_w);
    painter.galley(pos2(tx, rect.top() + 15.0), tg, p.text_primary);

    // Meta: kanal · tarih · süre · görüntülenme
    let mut parts: Vec<String> = Vec::new();
    if !e.channel_title.is_empty() {
        parts.push(e.channel_title.clone());
    }
    if !e.published_label.is_empty() {
        parts.push(e.published_label.clone());
    }
    if !e.duration.is_empty() {
        parts.push(e.duration.clone());
    }
    if !e.views_text.is_empty() {
        parts.push(i18n::localize_stat(&e.views_text));
    }
    let meta = parts.join("  ·  ");
    let mg = widgets::g_elide(
        &painter,
        &meta,
        font_regular(11.5),
        p.text_secondary,
        text_w,
    );
    painter.galley(pos2(tx, rect.top() + 38.0), mg, p.text_secondary);

    // Rozetler + konu çipleri
    let by = rect.top() + 62.0;
    let bh = 22.0;
    let bf = font_semi(10.5);
    let mut bx = tx;
    if e.transcript.is_some() {
        let label = i18n::tr("Transkript");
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
    if e.video.is_some() {
        let label = i18n::tr("Video");
        let lw = measure_text(&painter, label, bf.clone()).x;
        let r = Rect::from_min_size(pos2(bx, by), vec2(lw + 22.0, bh));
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
        bx = r.right() + 6.0;
    }
    // Konu çipleri (en fazla 3, kalan yer kadar)
    let cf = font_regular(10.5);
    for topic in e.topics.iter().take(3) {
        let label = if topic.chars().count() > 22 {
            format!("{}…", topic.chars().take(21).collect::<String>())
        } else {
            topic.clone()
        };
        let lw = measure_text(&painter, &label, cf.clone()).x;
        let w = lw + 18.0;
        if bx + w > rect.right() - act_w - 6.0 {
            break;
        }
        let r = Rect::from_min_size(pos2(bx, by), vec2(w, bh));
        pill(
            &painter,
            r,
            p.surface_inset,
            Some(with_alpha(p.overlay, 0.06)),
        );
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            &label,
            cf.clone(),
            p.text_muted,
        );
        bx = r.right() + 5.0;
    }

    // Sağdaki işlemler
    let primary = Rect::from_min_size(
        pos2(rect.right() - 16.0 - 104.0, rect.top() + 12.0),
        vec2(104.0, 34.0),
    );
    let (label, is_primary) = if e.transcript.is_some() {
        (i18n::tr("Aç"), false)
    } else {
        (i18n::tr("Videoyu aç"), true)
    };
    let clicked = if is_primary {
        widgets::primary_button(
            ui,
            primary,
            label,
            &format!("lib-open-{}", e.video_id),
            true,
            12.0,
        )
    } else {
        widgets::subtle_button(
            ui,
            primary,
            label,
            &format!("lib-open-{}", e.video_id),
            true,
            true,
            12.0,
        )
    };
    if clicked {
        action = Some(LibAction::Open(idx));
    }

    let icon_y = rect.top() + 54.0;
    let folder_rect =
        Rect::from_min_size(pos2(rect.right() - 16.0 - 34.0, icon_y), vec2(34.0, 34.0));
    let ext_rect = folder_rect.translate(vec2(-40.0, 0.0));
    if widgets::icon_button(
        ui,
        folder_rect,
        &format!("lib-reveal-{}", e.video_id),
        true,
        |pt, c, color| {
            widgets::paint_folder_icon(pt, c, 15.0, color);
        },
    ) {
        action = Some(LibAction::Reveal(idx));
    }
    let yt_url = format!("https://www.youtube.com/watch?v={}", e.video_id);
    let ext_clicked = widgets::icon_button(
        ui,
        ext_rect,
        &format!("lib-ext-{}", e.video_id),
        true,
        |pt, c, color| {
            widgets::paint_external_icon(pt, c, 14.0, color);
        },
    );
    if ext_clicked {
        let _ = yt_url;
        action = Some(LibAction::OpenYoutube(idx));
    }

    action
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
