//! SpARK görsel dili: dinamik renk paleti (koyu/açık tema + vurgu paletleri),
//! tipografi ve özel çizim yardımcıları.
//! Tüm arayüz bu paletle elle (painter ile) çizilir; böylece egui'nin
//! varsayılan widget görünümünden bağımsız, kendine özgü bir görünüm elde edilir.

use std::sync::{Arc, RwLock};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape,
    Stroke, TextureHandle, Vec2,
};

// ---------------------------------------------------------------------------
// Palet tanımları
// ---------------------------------------------------------------------------

/// Kullanıcının seçebileceği vurgu paletleri ("renk skalası").
pub struct AccentSet {
    pub id: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub accent: Color32,
    pub accent_2: Color32,
    pub purple: Color32,
    pub cyan: Color32,
}

pub const PALETTES: &[AccentSet] = &[
    AccentSet {
        id: "spark",
        name: "Spark",
        hint: "Kırmızı & turuncu",
        accent: Color32::from_rgb(0xFF, 0x2D, 0x55),
        accent_2: Color32::from_rgb(0xFF, 0x7A, 0x2F),
        purple: Color32::from_rgb(0x8B, 0x5C, 0xFF),
        cyan: Color32::from_rgb(0x35, 0xC8, 0xE8),
    },
    AccentSet {
        id: "ocean",
        name: "Okyanus",
        hint: "Mavi & turkuaz",
        accent: Color32::from_rgb(0x2E, 0x7D, 0xFF),
        accent_2: Color32::from_rgb(0x21, 0xC3, 0xDF),
        purple: Color32::from_rgb(0x5B, 0x6C, 0xFF),
        cyan: Color32::from_rgb(0x2F, 0xD3, 0xC8),
    },
    AccentSet {
        id: "emerald",
        name: "Zümrüt",
        hint: "Yeşil & lime",
        accent: Color32::from_rgb(0x12, 0xB9, 0x81),
        accent_2: Color32::from_rgb(0x7A, 0xDB, 0x4C),
        purple: Color32::from_rgb(0x2B, 0xA7, 0x9A),
        cyan: Color32::from_rgb(0x4F, 0xD1, 0xC5),
    },
    AccentSet {
        id: "sunset",
        name: "Gün Batımı",
        hint: "Turuncu & pembe",
        accent: Color32::from_rgb(0xFF, 0x6B, 0x35),
        accent_2: Color32::from_rgb(0xFF, 0xB1, 0x3D),
        purple: Color32::from_rgb(0xFF, 0x4D, 0x8D),
        cyan: Color32::from_rgb(0xFF, 0x8E, 0x53),
    },
    AccentSet {
        id: "violet",
        name: "Mürdüm",
        hint: "Mor & orkide",
        accent: Color32::from_rgb(0x8B, 0x5C, 0xFF),
        accent_2: Color32::from_rgb(0xD6, 0x5C, 0xFF),
        purple: Color32::from_rgb(0x6C, 0x5C, 0xE7),
        cyan: Color32::from_rgb(0xC0, 0x84, 0xFC),
    },
    AccentSet {
        id: "rose",
        name: "Gül",
        hint: "Pembe & fuşya",
        accent: Color32::from_rgb(0xF4, 0x3F, 0x8E),
        accent_2: Color32::from_rgb(0xFF, 0x7E, 0xB6),
        purple: Color32::from_rgb(0xC0, 0x26, 0xD3),
        cyan: Color32::from_rgb(0xFB, 0x71, 0x85),
    },
    AccentSet {
        id: "amber",
        name: "Altın",
        hint: "Amber & sarı",
        accent: Color32::from_rgb(0xF5, 0x9E, 0x0B),
        accent_2: Color32::from_rgb(0xFF, 0xD1, 0x66),
        purple: Color32::from_rgb(0xF9, 0x73, 0x16),
        cyan: Color32::from_rgb(0xFF, 0xC8, 0x57),
    },
    AccentSet {
        id: "mint",
        name: "Nane",
        hint: "Su yeşili & camgöbeği",
        accent: Color32::from_rgb(0x06, 0xB6, 0xD4),
        accent_2: Color32::from_rgb(0x38, 0xBD, 0xF8),
        purple: Color32::from_rgb(0x0E, 0xA5, 0xE9),
        cyan: Color32::from_rgb(0x22, 0xD3, 0xEE),
    },
];

/// Saf beyaz: degrade/rozet gibi vurgu zeminleri üzerindeki sabit metinler.
pub const WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

pub fn palette_def(id: &str) -> &'static AccentSet {
    PALETTES.iter().find(|p| p.id == id).unwrap_or(&PALETTES[0])
}

// ---------------------------------------------------------------------------
// Aktif palet
// ---------------------------------------------------------------------------

/// Arayüzde kullanılan tüm renkler (koyu ya da açık temaya göre türetilir).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub light: bool,
    pub bg_deep: Color32,
    pub bg_bottom: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_inset: Color32,
    /// Düğme/chip hover gibi hafif yükseltilmiş yüzeyler.
    pub elevated: Color32,
    /// Alternatif/video kartlarının hover zemini.
    pub card_hover: Color32,
    /// Seçili segment düğmesinin zemini.
    pub segment_active: Color32,
    pub chip_hover: Color32,
    pub stroke_soft: Color32,
    pub stroke_mid: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub desc: Color32,
    pub accent: Color32,
    pub accent_2: Color32,
    pub accent_hi: Color32,
    pub accent_text: Color32,
    pub accent_warm: Color32,
    pub accent_purple: Color32,
    pub accent_cyan: Color32,
    pub cyan_text: Color32,
    pub on_accent: Color32,
    /// Koyu temada beyaz, açık temada koyu lacivert: ince ayraç/çerçeveler için.
    pub overlay: Color32,
    pub avatar_bg: Color32,
    pub avatar_fg: Color32,
    pub skeleton_card: Color32,
    pub skeleton_a: Color32,
    pub skeleton_b: Color32,
    pub toast_bg: Color32,
    pub shadow: Color32,
    pub selection: Color32,
    /// Modal arka fonu karartması.
    pub scrim: Color32,
}

impl Palette {
    pub fn from_mode(light: bool, a: &AccentSet) -> Self {
        let white = Color32::from_rgb(0xFF, 0xFF, 0xFF);
        let black = Color32::from_rgb(0x00, 0x00, 0x00);
        if light {
            let surface = lerp_color(white, a.accent, 0.012);
            let surface_inset = lerp_color(Color32::from_rgb(0xEF, 0xF2, 0xF8), a.accent, 0.035);
            Self {
                light: true,
                bg_deep: lerp_color(Color32::from_rgb(0xF4, 0xF6, 0xFB), a.accent, 0.025),
                bg_bottom: lerp_color(Color32::from_rgb(0xEB, 0xEF, 0xF7), a.accent, 0.04),
                surface,
                surface_hover: lerp_color(white, a.accent, 0.055),
                surface_inset,
                elevated: lerp_color(surface, Color32::from_rgb(0x0F, 0x17, 0x2A), 0.07),
                card_hover: lerp_color(white, a.accent, 0.06),
                segment_active: lerp_color(white, a.accent, 0.13),
                chip_hover: lerp_color(surface_inset, a.accent, 0.09),
                stroke_soft: Color32::from_rgba_unmultiplied(15, 23, 42, 24),
                stroke_mid: Color32::from_rgba_unmultiplied(15, 23, 42, 48),
                text_primary: Color32::from_rgb(0x12, 0x16, 0x22),
                text_secondary: Color32::from_rgb(0x44, 0x4E, 0x63),
                text_muted: Color32::from_rgb(0x6E, 0x79, 0x90),
                text_faint: Color32::from_rgb(0x94, 0x9F, 0xB5),
                desc: Color32::from_rgb(0x5B, 0x66, 0x7C),
                accent: a.accent,
                accent_2: a.accent_2,
                accent_hi: lerp_color(a.accent, black, 0.10),
                accent_text: lerp_color(a.accent, black, 0.24),
                accent_warm: lerp_color(a.accent_2, black, 0.28),
                accent_purple: a.purple,
                accent_cyan: a.cyan,
                cyan_text: lerp_color(a.cyan, black, 0.36),
                on_accent: white,
                overlay: Color32::from_rgb(0x0F, 0x17, 0x2A),
                avatar_bg: lerp_color(a.accent, white, 0.85),
                avatar_fg: lerp_color(a.accent, black, 0.18),
                skeleton_card: surface_inset,
                skeleton_a: lerp_color(surface_inset, black, 0.035),
                skeleton_b: lerp_color(surface_inset, a.accent, 0.13),
                toast_bg: Color32::from_rgb(0x17, 0x1F, 0x35),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 46),
                selection: with_alpha(a.accent, 0.26),
                scrim: Color32::from_rgba_unmultiplied(15, 23, 42, 110),
            }
        } else {
            let surface = lerp_color(Color32::from_rgb(0x12, 0x18, 0x27), a.accent, 0.035);
            let surface_inset = lerp_color(Color32::from_rgb(0x0D, 0x13, 0x20), a.accent, 0.035);
            Self {
                light: false,
                bg_deep: lerp_color(Color32::from_rgb(0x07, 0x0A, 0x11), a.accent, 0.05),
                bg_bottom: lerp_color(Color32::from_rgb(0x0B, 0x10, 0x1E), a.accent, 0.06),
                surface,
                surface_hover: lerp_color(Color32::from_rgb(0x19, 0x21, 0x35), a.accent, 0.04),
                surface_inset,
                elevated: lerp_color(surface, white, 0.10),
                card_hover: lerp_color(Color32::from_rgb(0x1B, 0x24, 0x3B), a.accent, 0.06),
                segment_active: lerp_color(Color32::from_rgb(0x22, 0x2C, 0x46), a.accent, 0.06),
                chip_hover: lerp_color(Color32::from_rgb(0x14, 0x1B, 0x2E), a.accent, 0.05),
                stroke_soft: Color32::from_rgba_premultiplied(16, 16, 16, 16),
                stroke_mid: Color32::from_rgba_premultiplied(30, 30, 30, 30),
                text_primary: Color32::from_rgb(0xF2, 0xF5, 0xFB),
                text_secondary: Color32::from_rgb(0xA9, 0xB3, 0xC9),
                text_muted: Color32::from_rgb(0x6C, 0x77, 0x93),
                text_faint: Color32::from_rgb(0x4E, 0x58, 0x70),
                desc: Color32::from_rgb(0x92, 0x9E, 0xB8),
                accent: a.accent,
                accent_2: a.accent_2,
                accent_hi: lerp_color(a.accent, white, 0.16),
                accent_text: lerp_color(a.accent, white, 0.42),
                accent_warm: lerp_color(a.accent_2, white, 0.30),
                accent_purple: a.purple,
                accent_cyan: a.cyan,
                cyan_text: lerp_color(a.cyan, white, 0.35),
                on_accent: white,
                overlay: white,
                avatar_bg: lerp_color(surface, a.accent, 0.22),
                avatar_fg: lerp_color(a.accent, white, 0.80),
                skeleton_card: lerp_color(surface_inset, a.accent, 0.03),
                skeleton_a: lerp_color(surface, white, 0.05),
                skeleton_b: lerp_color(surface, white, 0.20),
                toast_bg: Color32::from_rgb(0x17, 0x1F, 0x35),
                shadow: Color32::from_rgba_unmultiplied_const(0, 0, 0, 110),
                selection: with_alpha(a.accent, 0.35),
                scrim: Color32::from_rgba_unmultiplied_const(0, 0, 0, 170),
            }
        }
    }

    /// Açık temada ışımaları biraz yumuşatır.
    pub fn glow_scale(&self) -> f32 {
        if self.light { 0.55 } else { 1.0 }
    }
}

const DEFAULT_PALETTE: Palette = Palette {
    light: false,
    bg_deep: Color32::from_rgb(0x07, 0x0A, 0x11),
    bg_bottom: Color32::from_rgb(0x0B, 0x10, 0x1E),
    surface: Color32::from_rgb(0x12, 0x18, 0x27),
    surface_hover: Color32::from_rgb(0x19, 0x21, 0x35),
    surface_inset: Color32::from_rgb(0x0D, 0x13, 0x20),
    elevated: Color32::from_rgb(0x24, 0x2E, 0x48),
    card_hover: Color32::from_rgb(0x1B, 0x24, 0x3B),
    segment_active: Color32::from_rgb(0x22, 0x2C, 0x46),
    chip_hover: Color32::from_rgb(0x14, 0x1B, 0x2E),
    stroke_soft: Color32::from_rgba_premultiplied(16, 16, 16, 16),
    stroke_mid: Color32::from_rgba_premultiplied(30, 30, 30, 30),
    text_primary: Color32::from_rgb(0xF2, 0xF5, 0xFB),
    text_secondary: Color32::from_rgb(0xA9, 0xB3, 0xC9),
    text_muted: Color32::from_rgb(0x6C, 0x77, 0x93),
    text_faint: Color32::from_rgb(0x4E, 0x58, 0x70),
    desc: Color32::from_rgb(0x92, 0x9E, 0xB8),
    accent: Color32::from_rgb(0xFF, 0x2D, 0x55),
    accent_2: Color32::from_rgb(0xFF, 0x7A, 0x2F),
    accent_hi: Color32::from_rgb(0xFF, 0x44, 0x68),
    accent_text: Color32::from_rgb(0xFF, 0x9D, 0xB0),
    accent_warm: Color32::from_rgb(0xFF, 0xB2, 0x80),
    accent_purple: Color32::from_rgb(0x8B, 0x5C, 0xFF),
    accent_cyan: Color32::from_rgb(0x35, 0xC8, 0xE8),
    cyan_text: Color32::from_rgb(0x62, 0xCF, 0xEC),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    overlay: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    avatar_bg: Color32::from_rgb(0x1B, 0x24, 0x3A),
    avatar_fg: Color32::from_rgb(0xD7, 0xE0, 0xFF),
    skeleton_card: Color32::from_rgb(0x0E, 0x14, 0x24),
    skeleton_a: Color32::from_rgb(0x16, 0x1D, 0x31),
    skeleton_b: Color32::from_rgb(0x2A, 0x35, 0x56),
    toast_bg: Color32::from_rgb(0x17, 0x1F, 0x35),
    shadow: Color32::from_rgba_unmultiplied_const(0, 0, 0, 110),
    selection: Color32::from_rgb(0x59, 0x0F, 0x1D),
    scrim: Color32::from_rgba_unmultiplied_const(0, 0, 0, 170),
};

static ACTIVE: RwLock<Palette> = RwLock::new(DEFAULT_PALETTE);

/// Aktif paletin kopyasını döndürür (ucuz: `Palette: Copy`).
#[inline]
pub fn pal() -> Palette {
    *ACTIVE.read().unwrap_or_else(|e| e.into_inner())
}

/// Tema modu ve vurgu paletini değiştirir ve egui görsellerini günceller.
pub fn set_theme(ctx: &egui::Context, light: bool, palette_id: &str) {
    let p = Palette::from_mode(light, palette_def(palette_id));
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = p;
    apply_visuals(ctx);
}

/// egui'nin genel görsel ayarlarını aktif palete göre uygular.
pub fn apply_visuals(ctx: &egui::Context) {
    let p = pal();
    let mut visuals = if p.light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = p.bg_deep;
    visuals.window_fill = p.surface;
    visuals.window_stroke = Stroke::new(1.0, p.stroke_soft);
    visuals.extreme_bg_color = p.surface_inset;
    visuals.faint_bg_color = p.surface;
    visuals.override_text_color = Some(p.text_primary);
    visuals.hyperlink_color = p.cyan_text;
    visuals.selection.bg_fill = p.selection;
    visuals.selection.stroke = Stroke::new(1.5, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.stroke_soft);
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.hovered.bg_fill = p.surface_hover;
    visuals.widgets.active.bg_fill = p.surface_hover;
    ctx.set_visuals(visuals);
}

// ---------------------------------------------------------------------------
// Tipografi
// ---------------------------------------------------------------------------

pub const FAMILY_SEMIBOLD: &str = "spark-semibold";
pub const FAMILY_BOLD: &str = "spark-bold";
pub const FAMILY_XBOLD: &str = "spark-xbold";

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_SEMIBOLD)))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_BOLD)))
}

pub fn font_xbold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FAMILY_XBOLD)))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Sistemdeki açık kaynaklı yazı tiplerini bulup egui'ye tanıtır ve
/// genel görsel ayarları aktif palete göre uygular.
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let home = std::env::var("HOME").unwrap_or_default();
    let dirs: Vec<String> = vec![
        format!("{home}/.fonts"),
        format!("{home}/.local/share/fonts"),
        "/usr/share/fonts/TTF".to_owned(),
        "/usr/share/fonts/truetype".to_owned(),
        "/usr/share/fonts/opentype".to_owned(),
        "/usr/share/fonts/open-sans".to_owned(),
        "/usr/local/share/fonts".to_owned(),
        "/usr/share/fonts".to_owned(),
    ];

    let load = |names: &[&str]| -> Option<Vec<u8>> {
        for dir in &dirs {
            for name in names {
                let p = format!("{dir}/{name}");
                if let Ok(bytes) = std::fs::read(&p)
                    && bytes.len() > 1024
                {
                    return Some(bytes);
                }
            }
        }
        None
    };

    let regular = load(&["OpenSans-Regular.ttf", "NotoSans-Regular.ttf"]);
    let semibold = load(&["OpenSans-Semibold.ttf", "NotoSans-SemiBold.ttf"]);
    let bold = load(&["OpenSans-Bold.ttf", "NotoSans-Bold.ttf"]);
    let xbold = load(&[
        "OpenSans-ExtraBold.ttf",
        "NotoSans-Black.ttf",
        "OpenSans-Bold.ttf",
    ]);

    if let Some(bytes) = regular {
        fonts.font_data.insert(
            "spark-regular".into(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "spark-regular".into());
    }

    let base_chain = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    for (family, key, data) in [
        (FAMILY_SEMIBOLD, "spark-semibold", semibold),
        (FAMILY_BOLD, "spark-bold", bold),
        (FAMILY_XBOLD, "spark-xbold", xbold),
    ] {
        let mut chain: Vec<String> = Vec::new();
        if let Some(bytes) = data {
            fonts
                .font_data
                .insert(key.into(), Arc::new(egui::FontData::from_owned(bytes)));
            chain.push(key.to_owned());
        }
        chain.extend(base_chain.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(Arc::from(family)), chain);
    }

    ctx.set_fonts(fonts);
    apply_visuals(ctx);

    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Body, font_regular(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, font_semi(13.5));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, font_bold(20.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, font_regular(11.5));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, font_mono(12.5));
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;
    });
}

// ---------------------------------------------------------------------------
// Renk yardımcıları
// ---------------------------------------------------------------------------

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [r1, g1, b1, a1] = a.to_srgba_unmultiplied();
    let [r2, g2, b2, a2] = b.to_srgba_unmultiplied();
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(r1, r2), l(g1, g2), l(b1, b2), l(a1, a2))
}

/// Alfa kanalını ölçekler (0.0-1.0).
pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

// ---------------------------------------------------------------------------
// Çizim yardımcıları
// ---------------------------------------------------------------------------

/// Tüm pencere için yumuşak arka plan + renkli ışımalar.
pub fn paint_background(painter: &Painter, rect: Rect) {
    let p = pal();
    vertical_gradient(painter, rect, p.bg_deep, p.bg_bottom);

    let w = rect.width();
    let h = rect.height();
    let g = p.glow_scale();
    paint_glow(
        painter,
        Pos2::new(rect.left() + w * 0.12, rect.top() + h * 0.02),
        w * 0.52,
        p.accent,
        0.17 * g,
    );
    paint_glow(
        painter,
        Pos2::new(rect.right() - w * 0.06, rect.bottom() + h * 0.05),
        w * 0.55,
        p.accent_purple,
        0.20 * g,
    );
    paint_glow(
        painter,
        Pos2::new(rect.left() + w * 0.86, rect.top() + h * 0.10),
        w * 0.28,
        p.accent_cyan,
        0.06 * g,
    );
}

/// Merkezden kenara doğru yumuşak dairesel ışıma (radial glow).
pub fn paint_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32, alpha: f32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, with_alpha(color, alpha));
    let segs = 48u32;
    let edge = with_alpha(color, 0.0);
    for i in 0..=segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + Vec2::new(a.cos() * radius, a.sin() * radius), edge);
    }
    for i in 1..=segs {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(Shape::mesh(mesh));
}

/// Dikey doğrusal degrade (üstten alta).
pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(Shape::mesh(mesh));
}

/// Yatay degrade dolgulu, yuvarlatılmış köşeli şekil (gradyan düğmeler için).
pub fn gradient_pill(painter: &Painter, rect: Rect, radius: f32, c0: Color32, c1: Color32) {
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let arc_segs = 6;
    let corners = [
        (
            Pos2::new(rect.left() + r, rect.top() + r),
            1.0 * std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r, rect.top() + r),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r, rect.bottom() - r),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.left() + r, rect.bottom() - r),
            0.5 * std::f32::consts::PI,
            1.0 * std::f32::consts::PI,
        ),
    ];
    for (center, a0, a1) in corners {
        for i in 0..=arc_segs {
            let a = a0 + (a1 - a0) * i as f32 / arc_segs as f32;
            pts.push(center + Vec2::new(a.cos() * r, a.sin() * r));
        }
    }
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), lerp_color(c0, c1, 0.5));
    let width = rect.width().max(1.0);
    for p in &pts {
        let t = ((p.x - rect.left()) / width).clamp(0.0, 1.0);
        mesh.colored_vertex(*p, lerp_color(c0, c1, t));
    }
    let n = pts.len() as u32;
    for k in 0..n {
        let a = 1 + k;
        let b = 1 + (k + 1) % n;
        mesh.add_triangle(0, a, b);
    }
    painter.add(Shape::mesh(mesh));
}

/// 4 uçlu "kıvılcım" yıldızı (logo ve rozetlerde kullanılır).
pub fn paint_spark(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let mut pts = Vec::with_capacity(8);
    for i in 0..8 {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 4.0;
        let r = if i % 2 == 0 { radius } else { radius * 0.36 };
        pts.push(center + Vec2::new(angle.cos() * r, angle.sin() * r));
    }
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Dönen yükleme halkası.
pub fn paint_spinner(painter: &Painter, center: Pos2, radius: f32, time: f32, color: Color32) {
    let start = time * 4.2;
    let sweep = 1.45 * std::f32::consts::PI;
    let segs = 24;
    let mut pts: Vec<Pos2> = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = start + sweep * i as f32 / segs as f32;
        pts.push(center + Vec2::new(a.cos() * radius, a.sin() * radius));
    }
    painter.add(Shape::line(pts, egui::epaint::PathStroke::new(2.6, color)));
}

/// Dairesel avatar çizer: yüklendiyse gerçek görsel, değilse baş harf.
/// `ring` alfası > 0 ise çevresine vurgu halkası ekler.
pub fn paint_avatar(
    painter: &Painter,
    rect: Rect,
    texture: Option<&TextureHandle>,
    fallback: &str,
    ring: Color32,
) {
    let p = pal();
    let radius = rect.width() * 0.5;
    let center = rect.center();

    painter.circle_filled(center, radius, p.avatar_bg);

    match texture {
        Some(tex) => {
            let shape = egui::epaint::RectShape::filled(
                rect,
                CornerRadius::same(radius.round() as u8),
                Color32::WHITE,
            )
            .with_texture(
                tex.id(),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            );
            painter.add(shape);
        }
        None => {
            let ch = fallback
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".to_string());
            painter.text(
                center,
                Align2::CENTER_CENTER,
                ch,
                font_xbold(radius * 0.86),
                p.avatar_fg,
            );
        }
    }

    if ring.to_srgba_unmultiplied()[3] > 0 {
        painter.circle_stroke(center, radius, Stroke::new(2.0, ring));
    }
}

/// Yuvarlatılmış dikdörtgen kapsül çizer.
pub fn pill(painter: &Painter, rect: Rect, fill: Color32, border: Option<Color32>) {
    let cr = CornerRadius::same((rect.height() * 0.5).round().min(255.0) as u8);
    painter.rect_filled(rect, cr, fill);
    if let Some(b) = border {
        painter.rect_stroke(rect, cr, Stroke::new(1.0, b), egui::StrokeKind::Inside);
    }
}

/// Metnin kapladığı genişliği ölçer (tek satır, kısaltmasız).
pub fn measure_text(painter: &Painter, text: &str, font: FontId) -> Vec2 {
    painter
        .layout_no_wrap(text.to_string(), font, pal().text_primary)
        .size()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_are_unique_and_fall_back_to_spark() {
        let mut ids: Vec<&str> = PALETTES.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        let mut dedup = ids.clone();
        dedup.dedup();
        assert_eq!(ids, dedup, "palet kimlikleri benzersiz olmalı");
        assert_eq!(palette_def("ocean").id, "ocean");
        assert_eq!(palette_def("bilinmeyen-palet").id, "spark");
    }

    #[test]
    fn color_helpers_clamp_and_interpolate() {
        let black = Color32::from_rgb(0, 0, 0);
        let white = Color32::from_rgb(255, 255, 255);
        assert_eq!(lerp_color(black, white, 0.0), black);
        assert_eq!(lerp_color(black, white, 1.0), white);
        let half = lerp_color(black, white, 0.5);
        assert_eq!(half.to_srgba_unmultiplied(), [128, 128, 128, 255]);
        // 0..1 dışı değerler kırpılır.
        assert_eq!(lerp_color(black, white, -1.0), black);
        assert_eq!(lerp_color(black, white, 2.0), white);
        assert_eq!(with_alpha(white, 0.5).to_srgba_unmultiplied()[3], 128);
        assert_eq!(with_alpha(white, 2.0).to_srgba_unmultiplied()[3], 255);
        assert_eq!(with_alpha(white, -1.0).to_srgba_unmultiplied()[3], 0);
    }
}
