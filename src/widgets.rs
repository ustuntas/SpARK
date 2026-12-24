//! Paylaşılan arayüz çizim yardımcıları: metin sarma, kapsül girdi,
//! segmentli seçim, çipler ve basit Markdown görüntüleyici.

use std::sync::Arc;

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Id, Margin,
    Painter, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};

use crate::theme::*;
use crate::youtube::ChannelInfo;

/// Sayfaların uygulamaya ilettiği olaylar (bağlantı açma, bildirim, tema,
/// ayar kaydı, üyelik değişikliği).
pub enum AppMsg {
    OpenUrl(String, String),
    Toast(String),
    ApplyTheme,
    /// Ayarları diske yaz (tema değişmediyse).
    SaveSettings,
    /// Kanalın üyelik durumunu değiştir: üyeyse çıkar, değilse ekle.
    ToggleSubscription(Box<ChannelInfo>),
    /// Kanalı üye yap (zaten üyeyse dokunma).
    AddSubscription(Box<ChannelInfo>),
}

// ---------------------------------------------------------------------------
// Metin yardımcıları
// ---------------------------------------------------------------------------

pub fn g_wrap(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
    max_rows: usize,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_string(), font, color, max_width);
    job.wrap.max_rows = max_rows.max(1);
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

pub fn g_elide(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_string(), font, color, max_width);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    job.wrap.break_anywhere = false;
    painter.layout_job(job)
}

/// Ortalanmış, satır kıran galley üretir. `pos2(cx, y)` noktasından çizilir.
pub fn g_wrap_centered(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
    max_rows: usize,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_string(), font, color, max_width);
    job.halign = Align::Center;
    job.wrap.max_rows = max_rows.max(1);
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}

/// Etiketlerin akış (flow) yerleşimini hesaplar: (x, y, genişlik) listesi + toplam yükseklik.
pub fn flow_place(
    painter: &Painter,
    items: &[String],
    font: &FontId,
    pad_x: f32,
    gap: f32,
    max_w: f32,
    chip_h: f32,
) -> (Vec<(f32, f32, f32)>, f32) {
    let mut out: Vec<(f32, f32, f32)> = Vec::new();
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    for it in items {
        let tw = measure_text(painter, it, font.clone()).x;
        let w = tw + pad_x * 2.0;
        if x > 0.0 && x + w > max_w {
            x = 0.0;
            y += chip_h + gap;
        }
        out.push((x, y, w));
        x += w + gap;
    }
    let total = if out.is_empty() { 0.0 } else { y + chip_h };
    (out, total)
}

pub fn draw_flow_chips(
    painter: &Painter,
    x0: f32,
    y0: f32,
    items: &[String],
    place: &[(f32, f32, f32)],
    font: &FontId,
    chip_h: f32,
    fill: Color32,
    border: Color32,
    text_color: Color32,
) {
    for (i, (dx, dy, w)) in place.iter().enumerate() {
        let Some(label) = items.get(i) else { continue };
        let r = Rect::from_min_size(pos2(x0 + dx, y0 + dy), vec2(*w, chip_h));
        pill(painter, r, fill, Some(border));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            text_color,
        );
    }
}

/// Tek renk çipler yerleştirir; toplam yüksekliği döndürür.
#[allow(dead_code)]
pub fn draw_chips(
    painter: &Painter,
    x0: f32,
    y0: f32,
    items: &[String],
    font: &FontId,
    max_w: f32,
    chip_h: f32,
    fill: Color32,
    border: Color32,
    text_color: Color32,
) -> f32 {
    let pad = 10.0;
    let (place, total) = flow_place(painter, items, font, pad, 6.0, max_w, chip_h);
    draw_flow_chips(
        painter, x0, y0, items, &place, font, chip_h, fill, border, text_color,
    );
    total
}

// ---------------------------------------------------------------------------
// Kapsül girdi (arama / filtre kutuları)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PillIcon {
    Search,
    Folder,
    None,
}

pub struct PillOpts<'a> {
    pub id: &'a str,
    pub hint: &'a str,
    /// Sağda gradyan düğme etiketi (`None` ise düğme yok).
    pub button: Option<&'a str>,
    pub icon: PillIcon,
    pub loading: bool,
    pub font_size: f32,
}

impl<'a> PillOpts<'a> {
    #[allow(dead_code)]
    pub fn search(id: &'a str, hint: &'a str, button: Option<&'a str>) -> Self {
        Self {
            id,
            hint,
            button,
            icon: PillIcon::Search,
            loading: false,
            font_size: 13.5,
        }
    }
}

/// Yuvarlak kapsül içinde tek satırlık metin girişi ve isteğe bağlı
/// degrade düğme çizer. Enter'a basılır ya da düğmeye tıklanırsa `true` döner.
pub fn pill_input(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    o: PillOpts,
    want_focus: bool,
) -> bool {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let id = Id::unique(o.id);
    let radius = rect.height() * 0.5;
    let cr = CornerRadius::same(radius.round().min(255.0) as u8);

    let btn_h = (rect.height() - 12.0).clamp(26.0, 40.0);
    let btn_w = o
        .button
        .map(|b| measure_text(&painter, b, font_xbold(o.font_size - 0.5)).x + 34.0)
        .unwrap_or(0.0);
    let btn_rect = Rect::from_min_size(
        pos2(rect.right() - 7.0 - btn_w, rect.center().y - btn_h * 0.5),
        vec2(btn_w, btn_h),
    );
    let icon_pad = match o.icon {
        PillIcon::None => 14.0,
        _ => 40.0,
    };
    let right_limit = if o.button.is_some() {
        btn_rect.left() - 10.0
    } else {
        rect.right() - 16.0
    };
    let t_rect = Rect::from_min_max(
        pos2(rect.left() + icon_pad, rect.top() + 4.0),
        pos2(
            right_limit.max(rect.left() + icon_pad + 20.0),
            rect.bottom() - 4.0,
        ),
    );

    let hovered = ui.rect_contains_pointer(rect);
    let focused = ctx.memory(|m| m.has_focus(id));
    let left_rect = Rect::from_min_max(rect.min, pos2(right_limit - 2.0, rect.bottom()));
    let left_resp = ui.interact(left_rect, Id::unique((o.id, "pill")), Sense::click());
    let btn_resp = if o.button.is_some() {
        Some(ui.interact(btn_rect, Id::unique((o.id, "btn")), Sense::click()))
    } else {
        None
    };
    let hover_btn = btn_resp.as_ref().map(|r| r.hovered()).unwrap_or(false) && !o.loading;

    let t_focus =
        ctx.animate_bool_with_time(Id::unique((o.id, "focus-anim")), focused || hovered, 0.16);
    let t_btn = ctx.animate_bool_with_time(Id::unique((o.id, "btn-anim")), hover_btn, 0.12);
    let p = pal();

    if t_focus > 0.01 {
        painter.rect_stroke(
            rect.expand(3.0),
            CornerRadius::same((radius + 3.0).round() as u8),
            Stroke::new(4.0, with_alpha(p.accent, 0.10 * t_focus)),
            StrokeKind::Outside,
        );
    }
    painter.rect_filled(rect, cr, lerp_color(p.surface_inset, p.surface, t_focus));
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(
            1.0,
            lerp_color(p.stroke_mid, with_alpha(p.accent, 0.85), t_focus),
        ),
        StrokeKind::Inside,
    );

    // İkon
    let ic_c = pos2(rect.left() + 22.0, rect.center().y - 1.0);
    let ic = lerp_color(p.text_muted, p.accent, t_focus);
    match o.icon {
        PillIcon::Search => {
            let ir = 5.6;
            painter.circle_stroke(ic_c, ir, Stroke::new(1.8, ic));
            painter.line_segment(
                [
                    ic_c + vec2(ir * 0.72, ir * 0.72),
                    ic_c + vec2(ir * 0.72 + 4.2, ir * 0.72 + 4.2),
                ],
                Stroke::new(1.8, ic),
            );
        }
        PillIcon::Folder => {
            let r = Rect::from_center_size(ic_c + vec2(0.0, -0.5), vec2(13.0, 10.0));
            painter.rect_stroke(
                r,
                CornerRadius::same(2),
                Stroke::new(1.6, ic),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    pos2(r.left(), r.top() - 2.5),
                    pos2(r.left() + 5.5, r.top() - 2.5),
                ],
                Stroke::new(1.6, ic),
            );
            painter.line_segment(
                [
                    pos2(r.left() + 5.5, r.top() - 2.5),
                    pos2(r.left() + 7.0, r.top()),
                ],
                Stroke::new(1.6, ic),
            );
        }
        PillIcon::None => {}
    }

    if want_focus {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.request_repaint();
    }
    let edit = TextEdit::singleline(text)
        .id(id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .font(font_regular(o.font_size))
        .text_color(p.text_primary)
        .hint_text(
            RichText::new(o.hint)
                .color(p.text_muted)
                .font(font_regular(o.font_size - 0.5)),
        )
        .align(Align2::LEFT_CENTER)
        .desired_width(t_rect.width());
    let resp = ui.put(t_rect, edit);

    if left_resp.clicked() {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.request_repaint();
    }

    if let Some(label) = o.button {
        if o.loading {
            gradient_pill(
                &painter,
                btn_rect,
                btn_h * 0.5,
                with_alpha(p.accent, 0.40),
                with_alpha(p.accent_2, 0.40),
            );
            paint_spinner(
                &painter,
                btn_rect.center(),
                btn_h * 0.28,
                ctx.input(|i| i.time) as f32,
                p.on_accent,
            );
        } else {
            if t_btn > 0.01 {
                paint_glow(&painter, btn_rect.center(), btn_w, p.accent, 0.20 * t_btn);
            }
            let press = if btn_resp
                .as_ref()
                .map(|r| r.is_pointer_button_down_on())
                .unwrap_or(false)
            {
                0.07
            } else {
                0.0
            };
            let c0 = lerp_color(
                lerp_color(p.accent, Color32::WHITE, 0.14 * t_btn),
                Color32::from_rgb(0, 0, 0),
                0.22 * press,
            );
            let c1 = lerp_color(
                lerp_color(p.accent_2, Color32::WHITE, 0.14 * t_btn),
                Color32::from_rgb(0, 0, 0),
                0.22 * press,
            );
            gradient_pill(&painter, btn_rect, btn_h * 0.5, c0, c1);
            painter.text(
                btn_rect.center(),
                Align2::CENTER_CENTER,
                label,
                font_xbold(o.font_size - 0.5),
                p.on_accent,
            );
        }
    }

    if hover_btn {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    } else if hovered {
        ctx.set_cursor_icon(CursorIcon::Text);
    }

    (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
        || (btn_resp.map(|r| r.clicked()).unwrap_or(false) && !o.loading)
}

// ---------------------------------------------------------------------------
// Segmentli seçim
// ---------------------------------------------------------------------------

/// Yatay segmentli seçim çizer; tıklanan öğenin indeksini döndürür.
pub fn segmented(
    ui: &mut Ui,
    rect: Rect,
    labels: &[&str],
    selected: usize,
    id_salt: &str,
    font_size: f32,
) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    painter.rect_filled(rect, CornerRadius::same(12), p.surface_inset);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, p.stroke_soft),
        StrokeKind::Inside,
    );
    let n = labels.len().max(1);
    let w = rect.width() / n as f32;
    let mut clicked = None;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rect.left() + w * i as f32 + 2.0, rect.top() + 2.0),
            vec2(w - 4.0, rect.height() - 4.0),
        );
        let resp = ui.interact(r, Id::unique((id_salt, i)), Sense::click());
        let t = ctx.animate_bool_with_time(Id::unique((id_salt, "anim", i)), resp.hovered(), 0.10);
        if i == selected {
            painter.rect_filled(r, CornerRadius::same(10), p.segment_active);
            painter.rect_stroke(
                r,
                CornerRadius::same(10),
                Stroke::new(1.0, with_alpha(p.accent, 0.35)),
                StrokeKind::Inside,
            );
        } else if t > 0.01 {
            painter.rect_filled(r, CornerRadius::same(10), with_alpha(p.surface_hover, t));
        }
        let color = if i == selected {
            p.text_primary
        } else {
            lerp_color(p.text_muted, p.text_secondary, t)
        };
        let font = if i == selected {
            font_semi(font_size)
        } else {
            font_regular(font_size)
        };
        painter.text(r.center(), Align2::CENTER_CENTER, *label, font, color);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

// ---------------------------------------------------------------------------
// Basit Markdown görüntüleyici (transkript dosyaları için)
// ---------------------------------------------------------------------------

pub enum MdBlock {
    Text {
        galley: Arc<Galley>,
        gap: f32,
        indent: f32,
        bullet: bool,
    },
    Rule,
}

impl MdBlock {
    pub fn height(&self) -> f32 {
        match self {
            MdBlock::Text { galley, gap, .. } => galley.size().y + gap,
            MdBlock::Rule => 17.0,
        }
    }
}

fn inline_job(
    text: &str,
    size: f32,
    base_color: Color32,
    bold_color: Color32,
    width: f32,
    max_rows: usize,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.wrap.max_rows = max_rows.max(1);
    job.wrap.overflow_character = Some('…');
    let mut rest = text;
    let mut bold = false;
    loop {
        if let Some(i) = rest.find("**") {
            if i > 0 {
                let seg = &rest[..i];
                job.append(
                    seg,
                    0.0,
                    egui::TextFormat {
                        font_id: if bold {
                            font_semi(size)
                        } else {
                            font_regular(size)
                        },
                        color: if bold { bold_color } else { base_color },
                        ..Default::default()
                    },
                );
            }
            bold = !bold;
            rest = &rest[i + 2..];
        } else {
            if !rest.is_empty() {
                job.append(
                    rest,
                    0.0,
                    egui::TextFormat {
                        font_id: if bold {
                            font_semi(size)
                        } else {
                            font_regular(size)
                        },
                        color: if bold { bold_color } else { base_color },
                        ..Default::default()
                    },
                );
            }
            break;
        }
    }
    job
}

/// Markdown metnini görüntülenecek bloklara böler (başlıklar, madde işaretleri,
/// kalın satır içi vurgular, yatay çizgi).
pub fn md_blocks(painter: &Painter, md: &str, width: f32) -> Vec<MdBlock> {
    let p = pal();
    let mut out: Vec<MdBlock> = Vec::new();
    for raw in md.lines() {
        let line = raw.trim_end();
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t == "---" {
            out.push(MdBlock::Rule);
            continue;
        }
        if let Some(rest) = t.strip_prefix("### ") {
            let g = g_wrap(painter, rest, font_semi(14.0), p.text_primary, width, 3);
            out.push(MdBlock::Text {
                galley: g,
                gap: 8.0,
                indent: 0.0,
                bullet: false,
            });
            continue;
        }
        if let Some(rest) = t.strip_prefix("## ") {
            let g = g_wrap(painter, rest, font_bold(17.0), p.text_primary, width, 2);
            out.push(MdBlock::Text {
                galley: g,
                gap: 10.0,
                indent: 0.0,
                bullet: false,
            });
            continue;
        }
        if let Some(rest) = t.strip_prefix("# ") {
            let g = g_wrap(painter, rest, font_xbold(22.0), p.text_primary, width, 3);
            out.push(MdBlock::Text {
                galley: g,
                gap: 14.0,
                indent: 0.0,
                bullet: false,
            });
            continue;
        }
        if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            let job = inline_job(
                rest,
                13.0,
                p.text_secondary,
                p.text_primary,
                width - 18.0,
                6,
            );
            let g = painter.layout_job(job);
            out.push(MdBlock::Text {
                galley: g,
                gap: 7.0,
                indent: 18.0,
                bullet: true,
            });
            continue;
        }
        if let Some(rest) = t.strip_prefix("> ") {
            let job = inline_job(rest, 13.0, p.text_muted, p.text_secondary, width - 26.0, 6);
            let g = painter.layout_job(job);
            out.push(MdBlock::Text {
                galley: g,
                gap: 6.0,
                indent: 26.0,
                bullet: false,
            });
            continue;
        }
        let job = inline_job(t, 13.5, p.text_primary, p.text_primary, width, 40);
        let g = painter.layout_job(job);
        out.push(MdBlock::Text {
            galley: g,
            gap: 12.0,
            indent: 0.0,
            bullet: false,
        });
    }
    out
}

/// Blokları verilen orijinden itibaren çizer; toplam yüksekliği döndürür.
pub fn paint_md_blocks(
    painter: &Painter,
    blocks: &[MdBlock],
    origin: egui::Pos2,
    clip: Rect,
) -> f32 {
    let p = pal();
    let mut y = origin.y;
    for b in blocks {
        match b {
            MdBlock::Rule => {
                let ly = y + 8.0;
                if ly >= clip.top() && ly <= clip.bottom() {
                    painter.line_segment(
                        [pos2(origin.x, ly), pos2(clip.right(), ly)],
                        Stroke::new(1.0, p.stroke_soft),
                    );
                }
                y += 17.0;
            }
            MdBlock::Text {
                galley,
                gap,
                indent,
                bullet,
            } => {
                let h = galley.size().y;
                let top = y;
                let bottom = y + h;
                if bottom >= clip.top() - 4.0 && top <= clip.bottom() + 4.0 {
                    let pos = pos2(origin.x + *indent, y);
                    if *bullet {
                        painter.circle_filled(pos2(origin.x + 5.0, y + 8.5), 2.4, p.accent);
                    }
                    painter.galley(pos, galley.clone(), p.text_primary);
                }
                y += h + gap;
            }
        }
    }
    y - origin.y
}

// ---------------------------------------------------------------------------
// Küçük çizim parçaları
// ---------------------------------------------------------------------------

/// Yuvarlatılmış zemin + ince çerçeve (kart yüzeyi).
pub fn card(painter: &Painter, rect: Rect, radius: u8, fill: Color32, border: Color32) {
    painter.rect_filled(rect, CornerRadius::same(radius), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
}

/// Dışa aktarma (harici bağlantı) ikonu çizer.
pub fn paint_external_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    let r = Rect::from_center_size(center + vec2(-s * 0.08, s * 0.08), vec2(s * 0.72, s * 0.72));
    painter.rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.5, color),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            center + vec2(-s * 0.05, s * 0.05),
            center + vec2(s * 0.46, -s * 0.46),
        ],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [
            center + vec2(s * 0.16, -s * 0.46),
            center + vec2(s * 0.46, -s * 0.46),
        ],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [
            center + vec2(s * 0.46, -s * 0.46),
            center + vec2(s * 0.46, -s * 0.16),
        ],
        Stroke::new(1.5, color),
    );
}

/// Aşağı ok (indir) ikonu.
pub fn paint_download_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    painter.line_segment(
        [center + vec2(0.0, -s * 0.46), center + vec2(0.0, s * 0.26)],
        Stroke::new(1.6, color),
    );
    painter.line_segment(
        [
            center + vec2(-s * 0.28, s * 0.02),
            center + vec2(0.0, s * 0.30),
        ],
        Stroke::new(1.6, color),
    );
    painter.line_segment(
        [
            center + vec2(s * 0.28, s * 0.02),
            center + vec2(0.0, s * 0.30),
        ],
        Stroke::new(1.6, color),
    );
    painter.line_segment(
        [
            center + vec2(-s * 0.40, s * 0.44),
            center + vec2(s * 0.40, s * 0.44),
        ],
        Stroke::new(1.6, color),
    );
}

/// Play (oynat) üçgeni.
pub fn paint_play_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    let pts = vec![
        center + vec2(-s * 0.30, -s * 0.40),
        center + vec2(s * 0.42, 0.0),
        center + vec2(-s * 0.30, s * 0.40),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Geri (üst dizin) oku.
#[allow(dead_code)]
pub fn paint_back_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    painter.line_segment(
        [
            center + vec2(s * 0.32, -s * 0.40),
            center + vec2(-s * 0.24, 0.0),
        ],
        Stroke::new(1.8, color),
    );
    painter.line_segment(
        [
            center + vec2(-s * 0.24, 0.0),
            center + vec2(s * 0.32, s * 0.40),
        ],
        Stroke::new(1.8, color),
    );
}

/// Klasör ikonu (liste satırları için).
pub fn paint_folder_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let r = Rect::from_center_size(center + vec2(0.0, 1.0), vec2(size, size * 0.72));
    painter.rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.5, color),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            pos2(r.left(), r.top() - size * 0.18),
            pos2(r.left() + size * 0.38, r.top() - size * 0.18),
        ],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [
            pos2(r.left() + size * 0.38, r.top() - size * 0.18),
            pos2(r.left() + size * 0.48, r.top()),
        ],
        Stroke::new(1.5, color),
    );
}

/// Onay işareti.
pub fn paint_check(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    painter.line_segment(
        [
            center + vec2(-s * 0.42, 0.0),
            center + vec2(-s * 0.10, s * 0.34),
        ],
        Stroke::new(2.0, color),
    );
    painter.line_segment(
        [
            center + vec2(-s * 0.10, s * 0.34),
            center + vec2(s * 0.44, -s * 0.34),
        ],
        Stroke::new(2.0, color),
    );
}

/// Grafik eşiği / yönetici düğmesi için ikon: dişli (ayarlar).
pub fn paint_gear_icon(painter: &Painter, center: egui::Pos2, radius: f32, color: Color32) {
    painter.circle_stroke(center, radius * 0.52, Stroke::new(1.7, color));
    let segs = 8;
    for i in 0..segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        let d = egui::vec2(a.cos(), a.sin());
        painter.line_segment(
            [center + d * (radius * 0.78), center + d * radius],
            Stroke::new(1.8, color),
        );
    }
}

/// Kitap (kütüphane) ikonu.
pub fn paint_book_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    let r = Rect::from_center_size(center, vec2(s * 0.86, s * 1.0));
    painter.rect_stroke(
        r,
        CornerRadius::same(2),
        Stroke::new(1.6, color),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            pos2(r.left() + s * 0.22, r.top() + 1.5),
            pos2(r.left() + s * 0.22, r.bottom() - 1.5),
        ],
        Stroke::new(1.4, color),
    );
    painter.line_segment(
        [
            pos2(r.left() + s * 0.34, r.top() + s * 0.32),
            pos2(r.right() - s * 0.14, r.top() + s * 0.32),
        ],
        Stroke::new(1.2, color),
    );
    painter.line_segment(
        [
            pos2(r.left() + s * 0.34, r.top() + s * 0.52),
            pos2(r.right() - s * 0.14, r.top() + s * 0.52),
        ],
        Stroke::new(1.2, color),
    );
}

/// Video (oynatma) sekmesi ikonu.
pub fn paint_video_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size;
    let r = Rect::from_center_size(center, vec2(s * 1.0, s * 0.74));
    painter.rect_stroke(
        r,
        CornerRadius::same(3),
        Stroke::new(1.6, color),
        StrokeKind::Inside,
    );
    paint_play_icon(painter, center, s * 0.52, color);
}

// ---------------------------------------------------------------------------
// Düğmeler ve modal
// ---------------------------------------------------------------------------

/// "Kolaj" sekmesi simgesi: 2×2 bento mozaği.
pub fn paint_collage_icon(painter: &Painter, center: egui::Pos2, size: f32, color: Color32) {
    let gap = (size * 0.16).max(1.5);
    let cell = (size - gap) * 0.5;
    let x0 = center.x - size * 0.5;
    let y0 = center.y - size * 0.5;
    let cr = CornerRadius::same(((size * 0.14).round() as u8).max(2));
    for (ix, iy) in [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let r = Rect::from_min_size(
            pos2(x0 + ix * (cell + gap), y0 + iy * (cell + gap)),
            vec2(cell, cell),
        );
        painter.rect_filled(r, cr, color);
    }
}

/// Üyelik düğmesi (kapsül): üye değilse degrade "Üye ol", üyeyse vurgu
/// çerçeveli "Üyesin" + onay işareti. Tıklanırsa `true`.
pub fn sub_button(ui: &mut Ui, rect: Rect, id: &str, subscribed: bool, font_size: f32) -> bool {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let resp = ui.interact(rect, Id::unique(id), Sense::click());
    let t = ctx.animate_bool_with_time(Id::unique((id, "sub-anim")), resp.hovered(), 0.12);
    let press = if resp.is_pointer_button_down_on() {
        0.07
    } else {
        0.0
    };
    if subscribed {
        let fill = lerp_color(with_alpha(p.accent, 0.13), with_alpha(p.accent, 0.22), t);
        let border = lerp_color(with_alpha(p.accent, 0.36), with_alpha(p.accent, 0.72), t);
        pill(&painter, rect, fill, Some(border));
        let label = "Üyesin";
        let f = font_semi(font_size);
        let tw = measure_text(&painter, label, f.clone()).x;
        let total = 12.0 + 5.0 + tw;
        let sx = rect.center().x - total * 0.5;
        paint_check(&painter, pos2(sx + 5.5, rect.center().y), 8.5, p.accent);
        painter.text(
            pos2(sx + 17.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            f,
            p.accent_text,
        );
    } else {
        if t > 0.01 {
            paint_glow(
                &painter,
                rect.center(),
                rect.width() * 0.85,
                p.accent,
                0.18 * t,
            );
        }
        let c0 = lerp_color(
            lerp_color(p.accent, Color32::WHITE, 0.13 * t),
            Color32::from_rgb(0, 0, 0),
            0.22 * press,
        );
        let c1 = lerp_color(
            lerp_color(p.accent_2, Color32::WHITE, 0.13 * t),
            Color32::from_rgb(0, 0, 0),
            0.22 * press,
        );
        gradient_pill(&painter, rect, rect.height() * 0.5, c0, c1);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Üye ol",
            font_xbold(font_size),
            p.on_accent,
        );
    }
    if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Degrade dolgulu birincil düğme (hover'da ışıma). Tıklanırsa `true`.
pub fn primary_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    id: &str,
    enabled: bool,
    font_size: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let resp = ui.interact(rect, Id::unique(id), Sense::click());
    let hover = resp.hovered() && enabled;
    let t = ctx.animate_bool_with_time(Id::unique((id, "hov")), hover, 0.12);
    if t > 0.01 && enabled {
        paint_glow(
            &painter,
            rect.center(),
            rect.width() * 0.9,
            p.accent,
            0.20 * t,
        );
    }
    let press = if resp.is_pointer_button_down_on() && enabled {
        0.07
    } else {
        0.0
    };
    let base0 = if enabled {
        p.accent
    } else {
        with_alpha(p.accent, 0.35)
    };
    let base1 = if enabled {
        p.accent_2
    } else {
        with_alpha(p.accent_2, 0.35)
    };
    let c0 = lerp_color(
        lerp_color(base0, Color32::WHITE, 0.14 * t),
        Color32::from_rgb(0, 0, 0),
        0.22 * press,
    );
    let c1 = lerp_color(
        lerp_color(base1, Color32::WHITE, 0.14 * t),
        Color32::from_rgb(0, 0, 0),
        0.22 * press,
    );
    gradient_pill(&painter, rect, rect.height() * 0.5, c0, c1);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font_xbold(font_size),
        if enabled {
            p.on_accent
        } else {
            with_alpha(p.on_accent, 0.75)
        },
    );
    if hover {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked() && enabled
}

/// İnce çerçeveli ikincil düğme. `accent` true ise vurgu tonlu olur.
pub fn subtle_button(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    id: &str,
    accent: bool,
    enabled: bool,
    font_size: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let resp = ui.interact(rect, Id::unique(id), Sense::click());
    let hover = resp.hovered() && enabled;
    let t = ctx.animate_bool_with_time(Id::unique((id, "hov")), hover, 0.10);
    let (fill, border, text_color) = if accent {
        (
            lerp_color(with_alpha(p.accent, 0.12), with_alpha(p.accent, 0.24), t),
            lerp_color(with_alpha(p.accent, 0.32), with_alpha(p.accent, 0.70), t),
            p.accent_text,
        )
    } else {
        (
            lerp_color(p.surface_inset, p.surface_hover, t),
            lerp_color(p.stroke_soft, p.stroke_mid, t),
            lerp_color(p.text_secondary, p.text_primary, t),
        )
    };
    let fill = if enabled {
        fill
    } else {
        with_alpha(fill, 0.45)
    };
    pill(&painter, rect, fill, Some(border));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font_semi(font_size),
        if enabled {
            text_color
        } else {
            with_alpha(text_color, 0.5)
        },
    );
    if hover {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked() && enabled
}

/// Kare ikon düğmesi (hover'da yuvarlatılmış zemin). Tıklanırsa `true`.
pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    enabled: bool,
    draw: impl FnOnce(&Painter, egui::Pos2, Color32),
) -> bool {
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let p = pal();
    let resp = ui.interact(rect, Id::unique(id), Sense::click());
    let hover = resp.hovered() && enabled;
    let t = ctx.animate_bool_with_time(Id::unique((id, "hov")), hover, 0.10);
    if t > 0.01 {
        painter.rect_filled(rect, CornerRadius::same(10), with_alpha(p.surface_hover, t));
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, with_alpha(p.overlay, 0.07 * t)),
            StrokeKind::Inside,
        );
    }
    let color = if !enabled {
        with_alpha(p.text_faint, 0.5)
    } else {
        lerp_color(p.text_muted, p.text_primary, t)
    };
    let c = rect.center();
    draw(&painter, c, color);
    if hover {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked() && enabled
}

/// Modal pencere: arka fonu karartır, kartı çizer ve gövde UI'ını kart
/// koordinatlarında çalıştırır. Dışarı tıklama veya Esc ile kapanırsa `true`.
pub fn modal(
    ctx: &egui::Context,
    id: &str,
    full: Rect,
    card: Rect,
    body: impl FnOnce(&mut Ui, Rect),
) -> bool {
    let p = pal();

    // 1) Arka fon karartması + kart: kendi katmanı (alttaki sayfanın tıklamalarını engeller).
    let backdrop_id = Id::unique((id, "backdrop"));
    egui::Area::new(backdrop_id)
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(full.size())
        .constrain(false)
        .movable(false)
        .show(ctx, |ui| {
            ui.set_min_size(full.size());
            let painter = ui.painter().clone();
            painter.rect_filled(full, CornerRadius::ZERO, p.scrim);
            painter.rect_filled(
                card.translate(vec2(0.0, 10.0)),
                CornerRadius::same(26),
                with_alpha(p.shadow, 0.55),
            );
            painter.rect_filled(card, CornerRadius::same(24), p.surface);
            painter.rect_stroke(
                card,
                CornerRadius::same(24),
                Stroke::new(1.0, p.stroke_mid),
                StrokeKind::Inside,
            );
        });

    // 2) Gövde: kartın sol-üst köşesine ötelenmiş ayrı bir katman. Böylece sayfa kodları
    //    kartın yerel (0,0) koordinatlarını kullanabilir; hem çizim hem etkileşim ötelenir.
    let body_id = Id::unique((id, "area"));
    let body_layer = egui::LayerId::new(egui::Order::Foreground, body_id);
    egui::Area::new(body_id)
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(card.size())
        .constrain(false)
        .movable(false)
        .show(ctx, |ui| {
            let local = Rect::from_min_size(egui::Pos2::ZERO, card.size());
            ui.set_min_size(card.size());
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(local)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| body(ui, local),
            );
        });
    ctx.set_transform_layer(
        body_layer,
        egui::emath::TSTransform::from_translation(card.min.to_vec2()),
    );

    let mut closed = false;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        closed = true;
    }
    if ctx.input(|i| i.pointer.primary_clicked())
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        && !card.contains(pos)
    {
        closed = true;
    }
    closed
}
