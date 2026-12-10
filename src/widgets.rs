//! Reusable custom-painted controls: buttons, sliders, ratings, artwork and
//! text helpers. Everything here is theme-aware and draws without egui's
//! default button chrome, which gives VMP its Windows Media Player look.

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, pos2, vec2,
};

use crate::icons::{self, Icon};
use crate::theme::{self, Palette};

pub fn cr(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)
}

/// Single-line text with ellipsis, aligned inside `rect`.
pub fn text(
    painter: &Painter,
    ui: &Ui,
    rect: Rect,
    value: &str,
    font: FontId,
    color: Color32,
    align: Align2,
) {
    if rect.width() <= 1.0 || value.is_empty() {
        return;
    }
    let mut job = egui::text::LayoutJob::single_section(
        value.to_owned(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let pos = align.align_size_within_rect(galley.size(), rect).min;
    painter.galley(pos, galley, color);
}

/// Multi-line wrapped text (used by dialogs and empty states).
pub fn text_wrapped(
    painter: &Painter,
    ui: &Ui,
    rect: Rect,
    value: &str,
    font: FontId,
    color: Color32,
    align: Align2,
) {
    if rect.width() <= 1.0 || value.is_empty() {
        return;
    }
    let mut job = egui::text::LayoutJob::single_section(
        value.to_owned(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = rect.width();
    job.wrap.break_anywhere = false;
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let pos = align.align_size_within_rect(galley.size(), rect).min;
    painter.galley(pos, galley, color);
}

pub fn measure(ui: &Ui, value: &str, font: &FontId) -> f32 {
    ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(value.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

fn hover_amount(ui: &Ui, response: &Response) -> f32 {
    ui.ctx().animate_bool(response.id, response.hovered())
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    tint: Color32,
    hover_bg: Color32,
    active: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hover = hover_amount(ui, &response);
    if active || hover > 0.0 {
        let bg = if active {
            with_alpha(hover_bg, 0.85)
        } else {
            with_alpha(hover_bg, hover)
        };
        ui.painter().rect_filled(rect, cr(4.0), bg);
    }
    let pad = (size * 0.26).clamp(4.0, 8.0);
    icons::paint(
        ui.painter(),
        rect.shrink(pad),
        icon,
        tint,
        (size * 0.085).clamp(1.25, 2.0),
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn window_button(
    ui: &mut Ui,
    icon: Icon,
    palette: &Palette,
    close: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 30.0), Sense::click());
    let hover = hover_amount(ui, &response);
    if hover > 0.0 {
        let bg = if close {
            with_alpha(palette.danger, hover)
        } else {
            with_alpha(palette.border_strong, hover * 0.55)
        };
        ui.painter().rect_filled(rect.shrink2(vec2(2.0, 2.0)), cr(3.0), bg);
    }
    let tint = if close && hover > 0.5 {
        Color32::WHITE
    } else {
        palette.text_muted
    };
    icons::paint(
        ui.painter(),
        rect.shrink2(vec2(14.0, 8.0)),
        icon,
        tint,
        1.2,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn command_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    palette: &Palette,
    active: bool,
) -> Response {
    let font = theme::regular(12.5);
    let text_w = measure(ui, label, &font);
    let width = text_w + 36.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let hover = hover_amount(ui, &response);
    if active {
        ui.painter()
            .rect_filled(rect, cr(4.0), palette.accent_softer);
        ui.painter().rect_stroke(
            rect,
            cr(4.0),
            Stroke::new(1.0, with_alpha(palette.accent, 0.35)),
            StrokeKind::Inside,
        );
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(rect.left() + 8.0, rect.bottom() - 2.0),
                pos2(rect.right() - 8.0, rect.bottom()),
            ),
            cr(1.0),
            palette.accent,
        );
    } else if hover > 0.0 {
        ui.painter()
            .rect_filled(rect, cr(4.0), with_alpha(palette.hover, hover));
    }
    let tint = if active {
        palette.accent
    } else {
        palette.text_muted
    };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), vec2(16.0, 16.0)),
        icon,
        tint,
        1.4,
    );
    text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(rect.left() + 28.0, rect.top()), pos2(rect.right() - 5.0, rect.bottom())),
        label,
        if active { theme::bold(12.5) } else { font },
        tint,
        Align2::LEFT_CENTER,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn tab_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    palette: &Palette,
    active: bool,
) -> Response {
    let font = theme::regular(13.0);
    let text_w = measure(ui, label, &font);
    let width = text_w + 42.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click());
    let hover = hover_amount(ui, &response);
    if active {
        ui.painter()
            .rect_filled(rect, 0, with_alpha(palette.accent_softer, 0.7));
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(rect.left() + 10.0, rect.bottom() - 3.0),
                pos2(rect.right() - 10.0, rect.bottom()),
            ),
            cr(1.0),
            palette.accent,
        );
    } else if hover > 0.0 {
        ui.painter()
            .rect_filled(rect, 0, with_alpha(palette.hover, hover * 0.8));
    }
    let tint = if active {
        palette.accent
    } else {
        palette.text_muted
    };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 21.0, rect.center().y), vec2(17.0, 17.0)),
        icon,
        tint,
        1.45,
    );
    text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(rect.left() + 33.0, rect.top()), pos2(rect.right() - 6.0, rect.bottom())),
        label,
        if active { theme::bold(13.0) } else { font },
        tint,
        Align2::LEFT_CENTER,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn accent_button(ui: &mut Ui, label: &str, icon: Option<Icon>, palette: &Palette) -> Response {
    accent_button_sized(ui, label, icon, palette, None)
}

pub fn accent_button_sized(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    palette: &Palette,
    width: Option<f32>,
) -> Response {
    let font = theme::bold(12.5);
    let text_w = measure(ui, label, &font);
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let width = width.unwrap_or(text_w + icon_w + 26.0).max(60.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let hover = hover_amount(ui, &response);
    let fill = if response.is_pointer_button_down_on() {
        palette.accent_pressed
    } else if hover > 0.0 {
        theme::mix(palette.accent, palette.accent_hover, hover)
    } else {
        palette.accent
    };
    ui.painter().rect_filled(rect, cr(4.0), fill);
    if palette.classic {
        theme::bevel(ui.painter(), rect, true, palette);
    }
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(15.0, 15.0)),
            icon,
            palette.text_on_accent,
            1.4,
        );
        x += icon_w;
    }
    text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(x, rect.top()), pos2(rect.right() - 8.0, rect.bottom())),
        label,
        font,
        palette.text_on_accent,
        Align2::CENTER_CENTER,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn secondary_button(ui: &mut Ui, label: &str, icon: Option<Icon>, palette: &Palette) -> Response {
    let font = theme::regular(12.5);
    let text_w = measure(ui, label, &font);
    // With an icon the label starts at x = left + 29 and ends at
    // right - 8, so leave enough padding for the text to fit without
    // ellipsising its last glyph (e.g. "Add to que…", "So…").
    let width = text_w + if icon.is_some() { 42.0 } else { 22.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(58.0), 30.0), Sense::click());
    let hover = hover_amount(ui, &response);
    let fill = theme::mix(palette.panel_alt, palette.hover, hover);
    ui.painter().rect_filled(rect, cr(4.0), fill);
    ui.painter().rect_stroke(
        rect,
        cr(4.0),
        Stroke::new(1.0, theme::mix(palette.border, palette.border_strong, hover)),
        StrokeKind::Inside,
    );
    if palette.classic {
        theme::bevel(ui.painter(), rect, true, palette);
    }
    let mut x = rect.left() + 9.0;
    if let Some(icon) = icon {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(14.0, 14.0)),
            icon,
            palette.text_muted,
            1.35,
        );
        x += 20.0;
    }
    text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(x, rect.top()), pos2(rect.right() - 8.0, rect.bottom())),
        label,
        font,
        palette.text,
        Align2::CENTER_CENTER,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn link_button(ui: &mut Ui, label: &str, palette: &Palette) -> Response {
    let font = theme::regular(12.0);
    let width = measure(ui, label, &font) + 10.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    let hover = hover_amount(ui, &response);
    let color = theme::mix(palette.text_muted, palette.accent, hover.max(0.3));
    text(
        ui.painter(),
        ui,
        rect,
        label,
        font,
        color,
        Align2::CENTER_CENTER,
    );
    if hover > 0.4 {
        ui.painter().line_segment(
            [
                pos2(rect.left() + 5.0, rect.bottom() - 5.0),
                pos2(rect.right() - 5.0, rect.bottom() - 5.0),
            ],
            Stroke::new(1.0, with_alpha(color, hover)),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn chip(ui: &mut Ui, label: &str, selected: bool, palette: &Palette) -> Response {
    let font = if selected { theme::bold(11.5) } else { theme::regular(11.5) };
    let width = measure(ui, label, &font) + 20.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    let hover = hover_amount(ui, &response);
    let fill = if selected {
        palette.accent_soft
    } else {
        theme::mix(palette.panel_alt, palette.hover, hover)
    };
    ui.painter().rect_filled(rect, cr(12.0), fill);
    ui.painter().rect_stroke(
        rect,
        cr(12.0),
        Stroke::new(
            1.0,
            if selected {
                with_alpha(palette.accent, 0.6)
            } else {
                palette.border
            },
        ),
        StrokeKind::Inside,
    );
    text(
        ui.painter(),
        ui,
        rect,
        label,
        font,
        if selected { palette.accent } else { palette.text_muted },
        Align2::CENTER_CENTER,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn transport_button(
    ui: &mut Ui,
    icon: Icon,
    palette: &Palette,
    dark: bool,
    primary: bool,
) -> Response {
    let size = if primary { 42.0 } else { 32.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hover = hover_amount(ui, &response);
    let base = if dark { palette.np_text } else { palette.text };
    let muted = if dark { palette.np_muted } else { palette.text_muted };
    if primary {
        let fill = if response.is_pointer_button_down_on() {
            palette.accent_pressed
        } else {
            theme::mix(palette.accent, palette.accent_hover, hover * 0.7)
        };
        ui.painter().circle_filled(rect.center(), size * 0.5, fill);
        if hover > 0.1 {
            ui.painter().circle_stroke(
                rect.center(),
                size * 0.5 - 1.0,
                Stroke::new(1.0, with_alpha(Color32::WHITE, hover * 0.25)),
            );
        }
        icons::paint(
            ui.painter(),
            rect.shrink(size * 0.28),
            icon,
            palette.text_on_accent,
            1.8,
        );
    } else {
        if hover > 0.0 {
            ui.painter()
                .circle_filled(rect.center(), size * 0.46, with_alpha(muted, hover * 0.16));
        }
        icons::paint(
            ui.painter(),
            rect.shrink(size * 0.27),
            icon,
            if response.hovered() { base } else { muted },
            1.55,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SeekResult {
    pub preview: Option<f64>,
    pub commit: Option<f64>,
}

pub fn seek_bar(
    ui: &mut Ui,
    id_salt: &str,
    position: f64,
    duration: f64,
    palette: &Palette,
    dark: bool,
) -> SeekResult {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let mut result = SeekResult::default();
    let usable = Rect::from_min_max(
        pos2(rect.left() + 2.0, rect.center().y - 2.0),
        pos2(rect.right() - 2.0, rect.center().y + 2.0),
    );
    let track_color = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    } else {
        palette.border
    };
    let accent = palette.accent_hover;
    let mut fraction = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let dragging = response.dragged() || response.drag_started();
    if dragging {
        if let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| ui.ctx().pointer_interact_pos())
        {
            fraction = ((pointer.x - usable.left()) / usable.width().max(1.0)).clamp(0.0, 1.0);
            result.preview = Some(fraction as f64 * duration);
        }
    } else if response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            fraction = ((pointer.x - usable.left()) / usable.width().max(1.0)).clamp(0.0, 1.0);
            result.commit = Some(fraction as f64 * duration);
        }
    }
    if response.drag_stopped() {
        if let Some(pointer) = response.interact_pointer_pos() {
            fraction = ((pointer.x - usable.left()) / usable.width().max(1.0)).clamp(0.0, 1.0);
        }
        result.commit = Some(fraction as f64 * duration);
    }

    ui.painter()
        .rect_filled(usable, cr(2.0), with_alpha(track_color, 0.9));
    let filled = Rect::from_min_max(
        usable.left_top(),
        pos2(usable.left() + usable.width() * fraction, usable.bottom()),
    );
    ui.painter().rect_filled(filled, cr(2.0), accent);

    let hover = hover_amount(ui, &response);
    let handle_r = 4.5 + hover * 2.0 + if dragging { 1.0 } else { 0.0 };
    let handle_center = pos2(
        usable.left() + usable.width() * fraction,
        usable.center().y,
    );
    if hover > 0.0 || dragging {
        ui.painter().circle_filled(
            handle_center,
            handle_r + 2.5,
            with_alpha(accent, 0.22),
        );
    }
    ui.painter()
        .circle_filled(handle_center, handle_r, Color32::WHITE);
    ui.painter().circle_stroke(
        handle_center,
        handle_r,
        Stroke::new(1.2, accent),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let _ = id_salt;
    result
}

pub fn volume_slider(
    ui: &mut Ui,
    volume: f32,
    palette: &Palette,
    dark: bool,
    width: f32,
) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let rail = Rect::from_min_max(
        pos2(rect.left(), rect.center().y - 1.5),
        pos2(rect.right(), rect.center().y + 1.5),
    );
    let track = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 40)
    } else {
        palette.border
    };
    let mut value = volume.clamp(0.0, 1.0);
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            value = ((pointer.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        }
    }
    ui.painter().rect_filled(rail, cr(2.0), track);
    let filled = Rect::from_min_max(
        rail.left_top(),
        pos2(rail.left() + rail.width() * value, rail.bottom()),
    );
    ui.painter().rect_filled(filled, cr(2.0), palette.accent_hover);
    let hover = hover_amount(ui, &response);
    let center = pos2(rail.left() + rail.width() * value, rail.center().y);
    ui.painter()
        .circle_filled(center, 4.0 + hover * 1.2, Color32::WHITE);
    ui.painter()
        .circle_stroke(center, 4.0 + hover * 1.2, Stroke::new(1.2, palette.accent_hover));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.dragged() || response.clicked() {
        Some(value)
    } else {
        None
    }
}

pub fn star_rating(painter: &Painter, rect: Rect, rating: u8, color: Color32, muted: Color32) {
    let count = 5;
    let gap = 1.0;
    let star_w = (rect.width() - gap * (count as f32 - 1.0)) / count as f32;
    for i in 0..count {
        let x = rect.left() + i as f32 * (star_w + gap);
        let r = Rect::from_min_size(pos2(x, rect.center().y - star_w * 0.5), vec2(star_w, star_w));
        let filled = (i as u8) < rating;
        icons::paint(
            painter,
            r,
            if filled { Icon::StarFilled } else { Icon::Star },
            if filled { color } else { muted },
            1.0,
        );
    }
}

pub fn album_art(
    ui: &mut Ui,
    size: f32,
    texture: Option<&TextureHandle>,
    seed: u64,
    radius: f32,
    palette: &Palette,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    paint_art(
        ui,
        rect,
        texture,
        seed,
        radius,
        palette,
    );
    response
}

pub fn paint_art(
    ui: &mut Ui,
    rect: Rect,
    texture: Option<&TextureHandle>,
    seed: u64,
    radius: f32,
    palette: &Palette,
) {
    if let Some(texture) = texture {
        let image = egui::Image::new(texture)
            .fit_to_exact_size(rect.size())
            .corner_radius(cr(radius));
        ui.put(rect, image);
    } else {
        let painter = ui.painter();
        let hue = (seed % 360) as f32 / 360.0;
        let top = egui::ecolor::Hsva::new(hue, 0.55, 0.62, 1.0);
        let bottom = egui::ecolor::Hsva::new((hue + 0.08).fract(), 0.72, 0.30, 1.0);
        let top: Color32 = top.into();
        let bottom: Color32 = bottom.into();
        painter.rect_filled(rect, cr(radius), bottom);
        theme::vertical_gradient(painter, rect.shrink(1.0), top, bottom);
        // Subtle diagonal sheen.
        painter.add(egui::Shape::convex_polygon(
            vec![
                rect.left_top(),
                pos2(rect.left() + rect.width() * 0.55, rect.top()),
                pos2(rect.left(), rect.top() + rect.height() * 0.55),
            ],
            Color32::from_white_alpha(18),
            Stroke::NONE,
        ));
        icons::paint(
            painter,
            Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.38)),
            Icon::MusicNote,
            Color32::from_white_alpha(190),
            (rect.width() * 0.02).clamp(1.2, 2.4),
        );
    }
    ui.painter().rect_stroke(
        rect,
        cr(radius),
        Stroke::new(1.0, Color32::from_black_alpha(if palette.dark { 90 } else { 26 })),
        StrokeKind::Inside,
    );
}

pub fn divider_h(ui: &mut Ui, palette: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0, palette.border);
}

pub fn divider_v(ui: &mut Ui, height: f32, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().rect_filled(rect, 0, palette.border);
}

pub fn section_label(ui: &mut Ui, label: &str, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 14.0, rect.top()),
            pos2(rect.right() - 8.0, rect.bottom()),
        ),
        &label.to_ascii_uppercase(),
        theme::bold(10.0),
        palette.text_faint,
        Align2::LEFT_CENTER,
    );
}

pub fn badge(
    ui: &mut Ui,
    label: &str,
    fill: Color32,
    color: Color32,
) -> Response {
    let font = theme::bold(9.5);
    let width = measure(ui, label, &font) + 12.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    ui.painter().rect_filled(rect, cr(8.0), fill);
    text(
        ui.painter(),
        ui,
        rect,
        label,
        font,
        color,
        Align2::CENTER_CENTER,
    );
    response
}

pub fn progress_bar(ui: &mut Ui, fraction: f32, palette: &Palette, height: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter()
        .rect_filled(rect, cr(height * 0.5), palette.panel_alt);
    let fill = Rect::from_min_max(
        rect.left_top(),
        pos2(rect.left() + rect.width() * fraction.clamp(0.0, 1.0), rect.bottom()),
    );
    ui.painter()
        .rect_filled(fill, cr(height * 0.5), palette.accent);
    response
}

pub fn toggle_switch(ui: &mut Ui, on: &mut bool, palette: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(38.0, 21.0), Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let fill = theme::mix(palette.border_strong, palette.accent, t);
    ui.painter().rect_filled(rect, cr(10.0), fill);
    let x = rect.left() + 2.5 + t * (rect.width() - 21.0);
    ui.painter().circle_filled(
        pos2(x + 8.0, rect.center().y),
        8.0,
        Color32::WHITE,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn dot(ui: &mut Ui, color: Color32, radius: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(radius * 2.0, radius * 2.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}

pub fn hover_rect(ui: &Ui, rect: Rect, color: Color32, radius: f32) {
    ui.painter().rect_filled(rect, cr(radius), color);
}

/// Draws the soft drop shadow used beneath album art and cards.
pub fn shadow_rect(ui: &Ui, rect: Rect, radius: f32, color: Color32) {
    ui.painter().rect_filled(
        Rect::from_min_max(
            rect.left_top() + vec2(0.0, 3.0),
            rect.right_bottom() + vec2(0.0, 6.0),
        ),
        cr(radius),
        color,
    );
}

/// Centres a `size` rectangle inside `outer`.
pub fn centered_rect(outer: Rect, size: Vec2) -> Rect {
    Rect::from_center_size(outer.center(), size)
}

/// Utility for drawing a soft card background.
pub fn card_rect(ui: &Ui, rect: Rect, palette: &Palette) {
    ui.painter().rect_filled(rect, cr(8.0), palette.card);
    ui.painter().rect_stroke(
        rect,
        cr(8.0),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
}

pub fn text_at(
    painter: &Painter,
    pos: Pos2,
    value: &str,
    font: FontId,
    color: Color32,
    align: Align2,
) {
    painter.text(pos, align, value, font, color);
}
