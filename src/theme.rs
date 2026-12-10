//! Colour palettes, typography and global egui styling for the three themes.
//!
//! The UI is mostly custom-painted, so the palette is passed explicitly to the
//! drawing code instead of relying on egui's widget visuals. The global style
//! still matters for text edits, scroll areas, combo boxes and menus.

use std::sync::Arc;

use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals,
};

use crate::types::ThemeId;

pub const BOLD_FAMILY: &str = "vmp-bold";
pub const MONO_FAMILY: &str = "vmp-mono";

pub fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD_FAMILY.into())
}

pub fn mono_family() -> FontFamily {
    FontFamily::Name(MONO_FAMILY.into())
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, mono_family())
}

/// Loads system fonts. Everything is optional: if a font is missing we fall
/// back to egui's bundled fonts so the app still starts on minimal systems.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let candidates: [(&str, &[&str]); 3] = [
        (
            "vmp-regular",
            &[
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
            ],
        ),
        (
            "vmp-bold",
            &[
                "/usr/share/fonts/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            ],
        ),
        (
            "vmp-mono",
            &[
                "/usr/share/fonts/TTF/Hack-Regular.ttf",
                "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            ],
        ),
    ];

    for (name, paths) in candidates {
        if let Some(bytes) = paths.iter().find_map(|path| std::fs::read(path).ok()) {
            fonts
                .font_data
                .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
            match name {
                "vmp-regular" => fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, name.to_string()),
                "vmp-bold" => {
                    fonts.families.insert(
                        bold_family(),
                        vec![name.to_string(), "vmp-regular".to_string()],
                    );
                }
                "vmp-mono" => {
                    fonts.families.insert(
                        mono_family(),
                        vec![name.to_string(), "vmp-regular".to_string()],
                    );
                }
                _ => {}
            }
        }
    }

    ctx.set_fonts(fonts);
}

/// A full colour scheme. `now_playing` fields are always dark, matching the
/// dedicated Now Playing page in Windows Media Player 12.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub window_bg: Color32,
    pub chrome_top: Color32,
    pub chrome_bottom: Color32,
    pub chrome_border: Color32,
    pub nav_bg: Color32,
    pub content_bg: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub card: Color32,
    pub table_header: Color32,
    pub table_stripe: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub text_on_accent: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_soft: Color32,
    pub accent_softer: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub selected_text: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub shadow: Color32,
    pub np_top: Color32,
    pub np_bottom: Color32,
    pub np_text: Color32,
    pub np_muted: Color32,
    pub np_panel: Color32,
    pub np_border: Color32,
    pub transport_light: Color32,
    pub transport_dark: Color32,
    pub classic: bool,
}

impl Palette {
    pub fn for_theme(theme: ThemeId) -> Self {
        match theme {
            ThemeId::Aero => Self::aero(),
            ThemeId::Carbon => Self::carbon(),
            ThemeId::Classic => Self::classic(),
        }
    }

    fn aero() -> Self {
        Self {
            dark: false,
            window_bg: Color32::from_rgb(0xF3, 0xF7, 0xFB),
            chrome_top: Color32::from_rgb(0xFC, 0xFE, 0xFF),
            chrome_bottom: Color32::from_rgb(0xE4, 0xEF, 0xFA),
            chrome_border: Color32::from_rgb(0xC4, 0xD7, 0xE8),
            nav_bg: Color32::from_rgb(0xF5, 0xF9, 0xFD),
            content_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            panel: Color32::from_rgb(0xFA, 0xFC, 0xFE),
            panel_alt: Color32::from_rgb(0xF1, 0xF6, 0xFB),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            table_header: Color32::from_rgb(0xF4, 0xF8, 0xFC),
            table_stripe: Color32::from_rgb(0xFA, 0xFC, 0xFE),
            text: Color32::from_rgb(0x18, 0x26, 0x34),
            text_muted: Color32::from_rgb(0x5C, 0x6B, 0x7B),
            text_faint: Color32::from_rgb(0x8C, 0x9A, 0xA9),
            text_on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            accent: Color32::from_rgb(0x1B, 0x77, 0xBE),
            accent_hover: Color32::from_rgb(0x2A, 0x8B, 0xD8),
            accent_pressed: Color32::from_rgb(0x12, 0x5D, 0x99),
            accent_soft: Color32::from_rgb(0xD3, 0xE8, 0xF9),
            accent_softer: Color32::from_rgb(0xEC, 0xF5, 0xFD),
            border: Color32::from_rgb(0xD7, 0xE2, 0xED),
            border_strong: Color32::from_rgb(0xB7, 0xC8, 0xD9),
            hover: Color32::from_rgb(0xEE, 0xF6, 0xFD),
            selected: Color32::from_rgb(0xCC, 0xE6, 0xFA),
            selected_text: Color32::from_rgb(0x0B, 0x38, 0x5A),
            danger: Color32::from_rgb(0xC4, 0x2B, 0x1C),
            success: Color32::from_rgb(0x0F, 0x7B, 0x0F),
            warning: Color32::from_rgb(0xB8, 0x6E, 0x00),
            shadow: Color32::from_black_alpha(38),
            np_top: Color32::from_rgb(0x09, 0x16, 0x24),
            np_bottom: Color32::from_rgb(0x03, 0x09, 0x10),
            np_text: Color32::from_rgb(0xF2, 0xF7, 0xFC),
            np_muted: Color32::from_rgb(0x9F, 0xB5, 0xC9),
            np_panel: Color32::from_rgba_unmultiplied(0x12, 0x22, 0x33, 235),
            np_border: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 26),
            transport_light: Color32::from_rgb(0xEE, 0xF4, 0xFA),
            transport_dark: Color32::from_rgb(0x0B, 0x13, 0x1D),
            classic: false,
        }
    }

    fn carbon() -> Self {
        Self {
            dark: true,
            window_bg: Color32::from_rgb(0x14, 0x16, 0x1A),
            chrome_top: Color32::from_rgb(0x22, 0x25, 0x2B),
            chrome_bottom: Color32::from_rgb(0x18, 0x1A, 0x1F),
            chrome_border: Color32::from_rgb(0x2C, 0x31, 0x39),
            nav_bg: Color32::from_rgb(0x17, 0x1A, 0x1F),
            content_bg: Color32::from_rgb(0x10, 0x12, 0x16),
            panel: Color32::from_rgb(0x1A, 0x1D, 0x22),
            panel_alt: Color32::from_rgb(0x1F, 0x23, 0x29),
            card: Color32::from_rgb(0x1E, 0x22, 0x28),
            table_header: Color32::from_rgb(0x1B, 0x1E, 0x24),
            table_stripe: Color32::from_rgb(0x15, 0x18, 0x1D),
            text: Color32::from_rgb(0xE9, 0xED, 0xF2),
            text_muted: Color32::from_rgb(0x9B, 0xA6, 0xB3),
            text_faint: Color32::from_rgb(0x70, 0x7B, 0x88),
            text_on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            accent: Color32::from_rgb(0x4B, 0xA3, 0xE8),
            accent_hover: Color32::from_rgb(0x63, 0xB4, 0xF2),
            accent_pressed: Color32::from_rgb(0x33, 0x86, 0xC7),
            accent_soft: Color32::from_rgb(0x21, 0x3E, 0x56),
            accent_softer: Color32::from_rgb(0x1A, 0x2A, 0x38),
            border: Color32::from_rgb(0x2A, 0x2F, 0x36),
            border_strong: Color32::from_rgb(0x3A, 0x41, 0x4A),
            hover: Color32::from_rgb(0x24, 0x29, 0x30),
            selected: Color32::from_rgb(0x24, 0x46, 0x61),
            selected_text: Color32::from_rgb(0xE8, 0xF4, 0xFE),
            danger: Color32::from_rgb(0xE8, 0x6A, 0x5E),
            success: Color32::from_rgb(0x5D, 0xC9, 0x7A),
            warning: Color32::from_rgb(0xE6, 0xB0, 0x54),
            shadow: Color32::from_black_alpha(90),
            np_top: Color32::from_rgb(0x08, 0x09, 0x0C),
            np_bottom: Color32::from_rgb(0x02, 0x03, 0x05),
            np_text: Color32::from_rgb(0xF2, 0xF5, 0xF9),
            np_muted: Color32::from_rgb(0x96, 0xA3, 0xB2),
            np_panel: Color32::from_rgba_unmultiplied(0x14, 0x17, 0x1C, 238),
            np_border: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 22),
            transport_light: Color32::from_rgb(0x1E, 0x22, 0x28),
            transport_dark: Color32::from_rgb(0x08, 0x0A, 0x0D),
            classic: false,
        }
    }

    fn classic() -> Self {
        Self {
            dark: false,
            window_bg: Color32::from_rgb(0xEC, 0xE9, 0xD8),
            chrome_top: Color32::from_rgb(0xF7, 0xF5, 0xEA),
            chrome_bottom: Color32::from_rgb(0xDE, 0xD9, 0xC3),
            chrome_border: Color32::from_rgb(0xA6, 0x9F, 0x85),
            nav_bg: Color32::from_rgb(0xE9, 0xE5, 0xD2),
            content_bg: Color32::from_rgb(0xFC, 0xFB, 0xF4),
            panel: Color32::from_rgb(0xF2, 0xEF, 0xE0),
            panel_alt: Color32::from_rgb(0xE6, 0xE1, 0xCC),
            card: Color32::from_rgb(0xFF, 0xFE, 0xF7),
            table_header: Color32::from_rgb(0xE9, 0xE5, 0xD2),
            table_stripe: Color32::from_rgb(0xF6, 0xF3, 0xE8),
            text: Color32::from_rgb(0x1B, 0x1B, 0x18),
            text_muted: Color32::from_rgb(0x5F, 0x5B, 0x4E),
            text_faint: Color32::from_rgb(0x8B, 0x86, 0x74),
            text_on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            accent: Color32::from_rgb(0x2A, 0x59, 0x9B),
            accent_hover: Color32::from_rgb(0x3A, 0x70, 0xB8),
            accent_pressed: Color32::from_rgb(0x1B, 0x42, 0x78),
            accent_soft: Color32::from_rgb(0xD8, 0xE2, 0xF2),
            accent_softer: Color32::from_rgb(0xEE, 0xF2, 0xF9),
            border: Color32::from_rgb(0xC9, 0xC4, 0xB0),
            border_strong: Color32::from_rgb(0x9E, 0x98, 0x80),
            hover: Color32::from_rgb(0xF3, 0xF0, 0xE2),
            selected: Color32::from_rgb(0xCF, 0xDD, 0xF0),
            selected_text: Color32::from_rgb(0x14, 0x2B, 0x4A),
            danger: Color32::from_rgb(0xA3, 0x28, 0x1C),
            success: Color32::from_rgb(0x2E, 0x6B, 0x2E),
            warning: Color32::from_rgb(0x96, 0x5B, 0x00),
            shadow: Color32::from_black_alpha(50),
            np_top: Color32::from_rgb(0x0B, 0x1C, 0x38),
            np_bottom: Color32::from_rgb(0x03, 0x09, 0x16),
            np_text: Color32::from_rgb(0xF1, 0xF5, 0xFC),
            np_muted: Color32::from_rgb(0xA3, 0xB5, 0xCE),
            np_panel: Color32::from_rgba_unmultiplied(0x12, 0x25, 0x44, 235),
            np_border: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 28),
            transport_light: Color32::from_rgb(0xE7, 0xE3, 0xD1),
            transport_dark: Color32::from_rgb(0x08, 0x12, 0x22),
            classic: true,
        }
    }

    pub fn now_playing_bg(&self) -> (Color32, Color32) {
        (self.np_top, self.np_bottom)
    }

    pub fn border_color(&self) -> Color32 {
        self.border
    }
}

/// Applies the theme's global egui style.
pub fn apply(ctx: &Context, theme: ThemeId) {
    let p = Palette::for_theme(theme);
    let mut style = (*ctx.style_of(if p.dark { egui::Theme::Dark } else { egui::Theme::Light })).clone();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_width = 160.0;
    style.spacing.scroll.bar_width = 10.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_inner_margin = 3.0;
    style.spacing.scroll.bar_outer_margin = 2.0;
    style.animation_time = 0.14;

    style.text_styles = [
        (TextStyle::Heading, bold(22.0)),
        (TextStyle::Body, regular(14.0)),
        (TextStyle::Button, regular(13.5)),
        (TextStyle::Small, regular(11.5)),
        (TextStyle::Monospace, mono(12.5)),
    ]
    .into();

    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.content_bg;
    visuals.window_fill = p.panel;
    visuals.extreme_bg_color = if p.dark {
        Color32::from_rgb(0x0C, 0x0E, 0x12)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    };
    visuals.faint_bg_color = p.table_stripe;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = egui::CornerRadius::same(8);
    visuals.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 2,
        color: p.shadow,
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: p.shadow,
    };
    visuals.menu_corner_radius = egui::CornerRadius::same(6);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.hyperlink_color = p.accent;
    visuals.slider_trailing_fill = true;

    let w = &mut visuals.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text_muted);
    w.noninteractive.corner_radius = egui::CornerRadius::same(4);

    w.inactive.bg_fill = p.panel_alt;
    w.inactive.weak_bg_fill = p.panel_alt;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = egui::CornerRadius::same(4);

    w.hovered.bg_fill = p.hover;
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.corner_radius = egui::CornerRadius::same(4);

    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.active.corner_radius = egui::CornerRadius::same(4);

    w.open.bg_fill = p.panel_alt;
    w.open.weak_bg_fill = p.panel_alt;
    w.open.bg_stroke = Stroke::new(1.0, p.border_strong);
    w.open.fg_stroke = Stroke::new(1.0, p.text);

    style.visuals = visuals;
    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

/// Mixes two colours in gamma space; good enough for subtle UI gradients.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

/// Paints a smooth vertical gradient using thin strips.
pub fn vertical_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    top: Color32,
    bottom: Color32,
) {
    if rect.height() <= 0.0 || rect.width() <= 0.0 {
        return;
    }
    const STEPS: usize = 40;
    let step_h = rect.height() / STEPS as f32;
    for i in 0..STEPS {
        let t = i as f32 / (STEPS - 1) as f32;
        let y0 = rect.top() + i as f32 * step_h;
        let strip = egui::Rect::from_min_max(
            egui::pos2(rect.left(), y0),
            egui::pos2(rect.right(), y0 + step_h + 0.5),
        );
        painter.rect_filled(strip, 0, mix(top, bottom, t));
    }
}

/// Soft radial-ish glow built from concentric translucent circles.
pub fn glow(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    color: Color32,
    strength: f32,
) {
    const RINGS: usize = 18;
    for i in (0..RINGS).rev() {
        let t = i as f32 / RINGS as f32;
        let r = radius * (0.18 + t * 0.82);
        let alpha = (strength * (1.0 - t).powi(2) * 255.0).clamp(0.0, 255.0) as u8;
        if alpha == 0 {
            continue;
        }
        let c = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 2);
        painter.circle_filled(center, r, c);
    }
}

/// Draws the bevel used by the classic theme.
pub fn bevel(painter: &egui::Painter, rect: egui::Rect, raised: bool, p: &Palette) {
    let (tl, br) = if raised {
        (Color32::from_rgb(0xFF, 0xFF, 0xFF), Color32::from_rgb(0x8C, 0x87, 0x72))
    } else {
        (Color32::from_rgb(0x8C, 0x87, 0x72), Color32::from_rgb(0xFF, 0xFF, 0xFF))
    };
    painter.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, tl));
    painter.line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, tl));
    painter.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, br));
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, br));
    painter.rect_stroke(
        rect,
        0,
        Stroke::new(1.0, p.chrome_border),
        egui::StrokeKind::Inside,
    );
}
