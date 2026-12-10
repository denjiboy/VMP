//! Floating toast notifications, painted above the transport bar.

use egui::{
    Align2, Color32, CursorIcon, Id, Order, Rect, Sense, Stroke, StrokeKind, Vec2, Area, pos2,
    vec2,
};

use crate::theme;
use crate::types::{Toast, ToastKind};
use crate::ui::state::UiState;
use crate::widgets;

const LIFETIME: f32 = 5.0;

fn accent(kind: ToastKind) -> Color32 {
    match kind {
        ToastKind::Info => Color32::from_rgb(0x53, 0xA9, 0xE8),
        ToastKind::Success => Color32::from_rgb(0x58, 0xC8, 0x7B),
        ToastKind::Error => Color32::from_rgb(0xEE, 0x7A, 0x68),
    }
}

pub fn show(ctx: &egui::Context, state: &mut UiState) {
    if state.toasts.is_empty() {
        return;
    }
    let mut height = 0.0;
    for _ in &state.toasts {
        height += 38.0;
    }
    let offset = vec2(0.0, -(126.0 + height * 0.5));

    Area::new(Id::unique("vmp-toasts"))
        .anchor(Align2::CENTER_BOTTOM, offset)
        .order(Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 6.0);
            for toast in &state.toasts {
                paint_toast(ui, toast);
            }
        });
}

fn paint_toast(ui: &mut egui::Ui, toast: &Toast) {
    let age = toast.age();
    let fade_in = (age * 5.0).clamp(0.0, 1.0);
    let fade_out = ((LIFETIME - age) * 2.0).clamp(0.0, 1.0);
    let alpha = fade_in.min(fade_out);
    let slide = (1.0 - fade_in) * 8.0;

    let font = theme::regular(12.5);
    let text_w = widgets::measure(ui, &toast.message, &font);
    let width = (text_w + 52.0).clamp(220.0, 560.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let rect = rect.translate(vec2(0.0, slide));
    let color = accent(toast.kind);

    ui.painter().rect_filled(
        rect.translate(vec2(0.0, 4.0)),
        widgets::cr(9.0),
        Color32::from_black_alpha((70.0 * alpha) as u8),
    );
    ui.painter().rect_filled(
        rect,
        widgets::cr(9.0),
        Color32::from_rgba_unmultiplied(0x11, 0x1A, 0x24, (244.0 * alpha) as u8),
    );
    ui.painter().rect_stroke(
        rect,
        widgets::cr(9.0),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, (30.0 * alpha) as u8),
        ),
        StrokeKind::Inside,
    );
    // Accent strip and status dot.
    ui.painter().rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + 12.0, rect.center().y - 4.0),
            pos2(rect.left() + 20.0, rect.center().y + 4.0),
        ),
        widgets::cr(4.0),
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (255.0 * alpha) as u8,
        ),
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 30.0, rect.top()),
            pos2(rect.right() - 14.0, rect.bottom()),
        ),
        &toast.message,
        font,
        Color32::from_rgba_unmultiplied(237, 245, 252, (245.0 * alpha) as u8),
        Align2::LEFT_CENTER,
    );
    if response.hovered() && age > 0.5 {
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
}
