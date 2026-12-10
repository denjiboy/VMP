//! User-interface modules. Painting code only enqueues [`actions::Action`]s;
//! the application applies them after the frame.

pub mod actions;
pub mod chrome;
pub mod compact;
pub mod dialogs;
pub mod library;
pub mod nav;
pub mod now_playing;
pub mod pages;
pub mod playlist;
pub mod state;
pub mod status;
pub mod skin;
pub mod toasts;
pub mod transport;
pub mod visualizer;

use egui::{Align, Layout, Rect, Ui, UiBuilder};

/// Creates a clipped child region with a top-down layout. Panels position
/// themselves with explicit rectangles so the UI is stable at any window size.
pub fn area(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect);
    child
}

/// A child region laid out left-to-right, vertically centred.
pub fn row_area(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(rect);
    child
}

/// A clipped child region with no layout assumptions, used for absolute
/// positioning inside dialogs and cards.
pub fn free_area(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    child
}

pub fn with_alpha(color: egui::Color32, alpha: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

pub fn shadow_rect(ui: &Ui, rect: Rect, radius: f32, color: egui::Color32) {
    ui.painter().rect_filled(
        Rect::from_min_max(
            rect.left_top() + egui::vec2(0.0, 3.0),
            rect.right_bottom() + egui::vec2(0.0, 6.0),
        ),
        egui::CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8),
        color,
    );
}
