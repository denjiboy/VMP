//! Renders the active `.wmz` or `.vmps` skin. The skin replaces the normal
//! player chrome; the library and dialogs remain available after returning to
//! the standard layout.

use egui::{
    Align2, Color32, CursorIcon, Id, PointerButton, Rect, Sense, Ui, pos2,
    vec2,
};

use crate::app::VmpApp;
use crate::audio::eq::EqPreset;
use crate::icons::{self, Icon};
use crate::playback::PlaybackState;
use crate::skin::{
    ActiveSkin, Element, ElementKind, MediaScope, Orientation, SkinAction, SliderElement, SliderKind,
    TextElement, TextValue, VmpsSkin,
};
use crate::theme::{self};
use crate::types::{Dialog, Section, ToastKind};
use crate::ui::actions::Action;
use crate::ui::{area, row_area, with_alpha};
use crate::util::format_duration;
use crate::widgets;

pub fn show(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let Some(skin) = app.ui.skin.take() else {
        return;
    };
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0, Color32::BLACK);

    let scale = (rect.width() / skin.width.max(1.0))
        .min(rect.height() / skin.height.max(1.0))
        .max(0.05);
    let size = skin.size() * scale;
    let origin = rect.center() - size * 0.5;
    let transform = Transform { origin, scale };
    let view_rect = transform.rect(Rect::from_min_size(pos2(0.0, 0.0), skin.size()));

    painter.rect_filled(view_rect, 0, skin.background_color);
    if let Some(texture) = skin.background_texture() {
        painter.image(
            texture.id(),
            view_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    let painter = painter.with_clip_rect(view_rect);
    paint_context_menu(ui, view_rect, actions);
    paint_drag_strip(ui, &transform, &skin, actions);

    for (index, element) in skin.elements.iter().enumerate() {
        draw_element(app, ui, &painter, &transform, &skin, element, index, actions);
    }

    if let Some(vmps) = &skin.vmps {
        draw_vmps(app, ui, &painter, &transform, &skin, vmps, actions);
    }

    app.ui.skin = Some(skin);
}

#[derive(Clone, Copy)]
struct Transform {
    origin: egui::Pos2,
    scale: f32,
}

impl Transform {
    fn point(&self, point: egui::Pos2) -> egui::Pos2 {
        self.origin + point.to_vec2() * self.scale
    }

    fn rect(&self, rect: Rect) -> Rect {
        Rect::from_min_size(
            self.point(rect.min),
            vec2(
                rect.width() * self.scale,
                rect.height() * self.scale,
            ),
        )
    }

    fn font(&self, size: f32) -> f32 {
        (size * self.scale).max(4.0)
    }
}

fn paint_context_menu(ui: &mut Ui, view: Rect, actions: &mut Vec<Action>) {
    let response = ui.interact(view, Id::unique("vmp-skin-background"), Sense::click());
    response.context_menu(|ui| {
        ui.set_min_width(200.0);
        if ui.button("Return to standard player").clicked() {
            actions.push(Action::ExitSkin);
            ui.close();
        }
        if ui.button("Skin settings…").clicked() {
            actions.push(Action::ExitSkin);
            actions.push(Action::OpenDialog(Dialog::Skins));
            ui.close();
        }
        if ui.button("Now Playing").clicked() {
            actions.push(Action::ExitSkin);
            actions.push(Action::SetSection(Section::NowPlaying));
            ui.close();
        }
        ui.separator();
        if ui.button("Close VMP").clicked() {
            actions.push(Action::Quit);
            ui.close();
        }
    });
}

fn paint_drag_strip(
    ui: &mut Ui,
    transform: &Transform,
    skin: &ActiveSkin,
    actions: &mut Vec<Action>,
) {
    let strip = Rect::from_min_size(
        transform.point(pos2(0.0, 0.0)),
        vec2(
            (skin.width - 78.0).max(40.0) * transform.scale,
            22.0 * transform.scale,
        ),
    );
    let response = ui.interact(strip, Id::unique("vmp-skin-drag"), Sense::click_and_drag());
    if response.drag_started_by(PointerButton::Primary) {
        actions.push(Action::StartDrag);
    }
    if response.double_clicked() {
        actions.push(Action::ExitSkin);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
}

fn draw_element(
    app: &mut VmpApp,
    ui: &mut Ui,
    painter: &egui::Painter,
    transform: &Transform,
    skin: &ActiveSkin,
    element: &Element,
    index: usize,
    actions: &mut Vec<Action>,
) {
    match &element.kind {
        ElementKind::Image { rect, image } => {
            if let Some(texture) = skin.texture(image) {
                painter.image(
                    texture.id(),
                    transform.rect(*rect),
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
        ElementKind::Shape {
            rect,
            color,
            radius,
        } => {
            painter.rect_filled(
                transform.rect(*rect),
                widgets::cr(radius * transform.scale),
                *color,
            );
        }
        ElementKind::Button {
            rect,
            normal,
            hover,
            down,
            disabled,
            action,
            tooltip,
            enabled,
        } => {
            let rect = transform.rect(*rect);
            if rect.width() < 2.0 || rect.height() < 2.0 {
                return;
            }
            let response = ui.interact(
                rect,
                Id::unique(("vmp-skin-button", index)),
                Sense::click(),
            );
            let usable = *enabled
                && (app.player.current.is_some() || button_works_without_media(*action))
                && library_ready_for(app, *action);
            let state = if !usable {
                3
            } else if response.is_pointer_button_down_on() {
                2
            } else if response.hovered() {
                1
            } else {
                0
            };
            let image = match state {
                1 => hover.as_ref().or(Some(normal)),
                2 => down.as_ref().or(Some(normal)),
                3 => disabled.as_ref().or(Some(normal)),
                _ => Some(normal),
            };
            if let Some(image) = image {
                if let Some(texture) = skin.texture(image) {
                    painter.image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        if state == 3 {
                            Color32::from_white_alpha(160)
                        } else {
                            Color32::WHITE
                        },
                    );
                }
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(if usable { CursorIcon::PointingHand } else { CursorIcon::NotAllowed });
            }
            if usable && response.clicked() {
                perform_skin_action(app, *action, actions);
            }
            if !tooltip.is_empty() {
                response.on_hover_text(tooltip);
            }
        }
        ElementKind::ButtonGroup {
            rect,
            normal,
            hover,
            down,
            disabled,
            parts,
        } => {
            let group_rect = transform.rect(*rect);
            let mut hovered = None;
            let mut pressed = None;
            let mut clicked = Vec::new();
            for (part_index, part) in parts.iter().enumerate() {
                let hit = transform.rect(part.hit);
                if hit.width() < 1.0 || hit.height() < 1.0 {
                    continue;
                }
                let response = ui.interact(
                    hit,
                    Id::unique(("vmp-skin-group", index, part_index)),
                    Sense::click(),
                );
                if response.hovered() {
                    hovered = Some(part_index);
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if response.is_pointer_button_down_on() {
                    pressed = Some(part_index);
                }
                if response.clicked() {
                    clicked.push(part.action);
                }
                if !part.tooltip.is_empty() {
                    response.on_hover_text(&part.tooltip);
                }
            }
            // WMP buttongroups are sprite sheets: every button has a region in
            // the normal, hover and down bitmaps. Paint the whole group in its
            // normal state, then only the hovered/pressed button's slice from
            // the matching sprite.
            let base = if app.player.current.is_none() {
                disabled.as_ref().or(Some(normal))
            } else {
                Some(normal)
            };
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            if let Some(image) = base {
                if let Some(texture) = skin.texture(image) {
                    painter.image(texture.id(), group_rect, uv, Color32::WHITE);
                }
            }
            if app.player.current.is_none() {
                // Disabled groups keep their disabled artwork; don't light up.
            } else if let Some(part_index) = pressed.or(hovered) {
                let sprite = if pressed.is_some() {
                    down.as_ref().or(hover.as_ref()).or(Some(normal))
                } else {
                    hover.as_ref().or(Some(normal))
                };
                if let Some(image) = sprite {
                    if let Some(texture) = skin.texture(image) {
                        let hit = transform.rect(parts[part_index].hit).intersect(group_rect);
                        painter
                            .with_clip_rect(hit)
                            .image(texture.id(), group_rect, uv, Color32::WHITE);
                    }
                }
            }
            for action in clicked {
                perform_skin_action(app, action, actions);
            }
        }
        ElementKind::Slider(slider) => {
            draw_skin_slider(app, ui, painter, transform, skin, slider, index, actions)
        }
        ElementKind::Text(text) => draw_skin_text(app, ui, painter, transform, text),
        ElementKind::Media { rect, scope } => {
            draw_media(app, ui, painter, transform.rect(*rect), *scope);
        }
    }
}

fn draw_skin_text(
    app: &VmpApp,
    ui: &Ui,
    painter: &egui::Painter,
    transform: &Transform,
    text: &TextElement,
) {
    let value = match &text.value {
        TextValue::Static(value) => value.clone(),
        TextValue::Metadata => app
            .player
            .current
            .as_ref()
            .map(|track| format!("{} - {}", track.display_artist(), track.display_title()))
            .unwrap_or_else(|| "VMP".into()),
        TextValue::Position => format_duration(app.player.position()),
        TextValue::Duration => format_duration(app.player.duration()),
        TextValue::Status => match app.player.state {
            PlaybackState::Playing => "Playing".into(),
            PlaybackState::Paused => "Paused".into(),
            PlaybackState::Stopped => "Ready".into(),
        },
    };
    if value.is_empty() {
        return;
    }
    let font = if text.bold {
        theme::bold(transform.font(text.font_size))
    } else {
        theme::regular(transform.font(text.font_size))
    };
    widgets::text(
        painter,
        ui,
        transform.rect(text.rect),
        &value,
        font,
        text.color,
        text.align,
    );
}

fn draw_skin_slider(
    app: &mut VmpApp,
    ui: &mut Ui,
    painter: &egui::Painter,
    transform: &Transform,
    skin: &ActiveSkin,
    slider: &SliderElement,
    index: usize,
    actions: &mut Vec<Action>,
) {
    let rect = transform.rect(slider.rect);
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    if let Some(background) = &slider.background {
        if let Some(texture) = skin.texture(background) {
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    } else {
        painter.rect_filled(rect, widgets::cr(4.0), with_alpha(Color32::WHITE, 0.12));
    }

    let response = ui.interact(
        rect,
        Id::unique(("vmp-skin-slider", index, slider.id.clone())),
        Sense::click_and_drag(),
    );
    let border = slider.border * transform.scale;
    let track = rect.shrink(border.max(1.0));
    if track.width() < 2.0 || track.height() < 2.0 {
        return;
    }

    let duration = app.player.duration();
    let current = match slider.kind {
        SliderKind::Seek => app
            .ui
            .seek_preview
            .unwrap_or_else(|| app.player.position()),
        SliderKind::Volume => app.config.volume as f64,
        SliderKind::Equalizer(index) => {
            let gain = app.config.eq.gains.get(index).copied().unwrap_or(0.0);
            ((gain - slider.min) / (slider.max - slider.min).max(0.001)) as f64
        }
        SliderKind::Generic => 0.5,
    };
    let span = match slider.kind {
        SliderKind::Seek => duration,
        SliderKind::Volume => 1.0,
        SliderKind::Equalizer(_) => 1.0,
        SliderKind::Generic => 1.0,
    };
    let mut fraction = if span > 0.0 {
        (current / span).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            fraction = match slider.orientation {
                Orientation::Horizontal => {
                    ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0)
                }
                Orientation::Vertical => {
                    ((track.bottom() - pointer.y) / track.height().max(1.0)).clamp(0.0, 1.0)
                }
            };
        }
        apply_slider_change(app, slider, fraction, false, actions);
    }
    if response.drag_stopped() {
        apply_slider_change(app, slider, fraction, true, actions);
    }

    // Progress fill.
    if let Some(fill) = &slider.fill {
        if let Some(texture) = skin.texture(fill) {
            match slider.orientation {
                Orientation::Horizontal => {
                    let dest = Rect::from_min_max(
                        rect.left_top(),
                        pos2(rect.left() + rect.width() * fraction, rect.bottom()),
                    );
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(fraction, 1.0));
                    painter.image(texture.id(), dest, uv, Color32::WHITE);
                }
                Orientation::Vertical => {
                    let dest = Rect::from_min_max(
                        pos2(rect.left(), rect.bottom() - rect.height() * fraction),
                        rect.right_bottom(),
                    );
                    let uv = Rect::from_min_max(pos2(0.0, 1.0 - fraction), pos2(1.0, 1.0));
                    painter.image(texture.id(), dest, uv, Color32::WHITE);
                }
            }
        }
    }

    let thumb = if response.is_pointer_button_down_on() {
        slider.thumb_down.as_ref().or(slider.thumb.as_ref())
    } else if response.hovered() {
        slider.thumb_hover.as_ref().or(slider.thumb.as_ref())
    } else {
        slider.thumb.as_ref()
    };
    let center = match slider.orientation {
        Orientation::Horizontal => pos2(
            track.left() + track.width() * fraction,
            track.center().y,
        ),
        Orientation::Vertical => pos2(
            track.center().x,
            track.bottom() - track.height() * fraction,
        ),
    };
    if let Some(thumb) = thumb {
        if let Some(texture) = skin.texture(thumb) {
            let native = skin.image_size(thumb).unwrap_or(vec2(10.0, 10.0));
            let size = native * transform.scale;
            let thumb_rect = Rect::from_center_size(center, size);
            painter.image(
                texture.id(),
                thumb_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    } else {
        painter.circle_filled(center, 4.0 * transform.scale.max(0.7), Color32::WHITE);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn apply_slider_change(
    app: &mut VmpApp,
    slider: &SliderElement,
    fraction: f32,
    commit: bool,
    actions: &mut Vec<Action>,
) {
    match slider.kind {
        SliderKind::Seek => {
            let duration = app.player.duration();
            if duration > 0.0 {
                let position = fraction as f64 * duration;
                if commit {
                    app.ui.seek_preview = None;
                    actions.push(Action::Seek(position));
                } else {
                    app.ui.seek_preview = Some(position);
                }
            }
        }
        SliderKind::Volume => {
            actions.push(Action::SetVolume(fraction.clamp(0.0, 1.0)));
        }
        SliderKind::Equalizer(index) => {
            let mut eq = app.config.eq;
            let value = slider.min + (slider.max - slider.min) * fraction;
            if let Some(gain) = eq.gains.get_mut(index) {
                *gain = value.clamp(-24.0, 24.0);
                eq.preset = EqPreset::Custom;
                actions.push(Action::SetEq(eq));
            }
        }
        SliderKind::Generic => {}
    }
}

fn draw_media(
    app: &mut VmpApp,
    ui: &mut Ui,
    painter: &egui::Painter,
    rect: Rect,
    scope: MediaScope,
) {
    if rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let video_texture = app
        .player
        .video
        .as_ref()
        .and_then(|video| video.texture())
        .cloned();
    let video_aspect = app
        .player
        .video
        .as_ref()
        .map(|video| video.aspect())
        .unwrap_or(16.0 / 9.0);

    if let Some(texture) = video_texture {
        let target = fit_aspect(rect, video_aspect);
        painter.rect_filled(rect, 0, Color32::BLACK);
        painter.image(
            texture.id(),
            target,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }

    if scope == MediaScope::Artwork {
        if let Some(track) = app.player.current.clone() {
            let art = app.ui.art_handle(ui.ctx(), track.art.as_deref());
            let p = app.palette();
            if art.is_some() {
                widgets::paint_art(ui, rect, art.as_ref(), track.id, 4.0, &p);
                return;
            }
        }
        painter.rect_filled(rect, widgets::cr(4.0), with_alpha(Color32::WHITE, 0.05));
        icons::paint(
            painter,
            Rect::from_center_size(rect.center(), vec2(28.0, 28.0)),
            Icon::MusicNote,
            with_alpha(Color32::WHITE, 0.3),
            1.4,
        );
        return;
    }

    let p = app.palette();
    let intensity = if app.player.state == PlaybackState::Playing {
        0.8
    } else {
        0.28
    };
    crate::ui::visualizer::draw(
        painter,
        rect,
        &app.ui.visualizer,
        &p,
        app.config.visualization,
        intensity,
    );
}

fn perform_skin_action(app: &mut VmpApp, action: SkinAction, actions: &mut Vec<Action>) {
    match action {
        SkinAction::None => {}
        SkinAction::Close => actions.push(Action::Quit),
        SkinAction::Minimize => actions.push(Action::Minimize),
        SkinAction::Restore => actions.push(Action::ExitSkin),
        SkinAction::TogglePlay => actions.push(Action::TogglePlay),
        SkinAction::Play => {
            if app.player.state != PlaybackState::Playing {
                actions.push(Action::TogglePlay);
            }
        }
        SkinAction::Pause => {
            if app.player.state == PlaybackState::Playing {
                actions.push(Action::TogglePlay);
            }
        }
        SkinAction::Stop => actions.push(Action::Stop),
        SkinAction::Next => actions.push(Action::Next),
        SkinAction::Previous => actions.push(Action::Previous),
        SkinAction::ToggleMute => actions.push(Action::ToggleMute),
        SkinAction::NextVisualization => {
            actions.push(Action::SetVisualization(app.config.visualization.next()))
        }
        SkinAction::OpenLibrary => {
            actions.push(Action::ExitSkin);
            actions.push(Action::SetSection(Section::Library));
            actions.push(Action::Toast(
                "Left skin mode. Pick another skin from Settings → Skins.".into(),
                ToastKind::Info,
            ));
        }
        SkinAction::OpenEqualizer => {
            actions.push(Action::ExitSkin);
            actions.push(Action::OpenDialog(Dialog::Equalizer));
        }
        SkinAction::ToggleFullscreen => actions.push(Action::ExitSkin),
    }
}

fn button_works_without_media(action: SkinAction) -> bool {
    matches!(
        action,
        SkinAction::Close
            | SkinAction::Minimize
            | SkinAction::Restore
            | SkinAction::OpenLibrary
            | SkinAction::OpenEqualizer
            | SkinAction::ToggleMute
            | SkinAction::None
    )
}

fn library_ready_for(app: &VmpApp, action: SkinAction) -> bool {
    match action {
        SkinAction::Next | SkinAction::Previous => !app.player.queue.is_empty(),
        _ => true,
    }
}

fn fit_aspect(outer: Rect, aspect: f32) -> Rect {
    if !aspect.is_finite() || aspect <= 0.0 {
        return outer;
    }
    let mut width = outer.width();
    let mut height = width / aspect;
    if height > outer.height() {
        height = outer.height();
        width = height * aspect;
    }
    Rect::from_center_size(outer.center(), vec2(width, height))
}

// --------------------------------------------------------------------- VMPS

fn draw_vmps(
    app: &mut VmpApp,
    ui: &mut Ui,
    painter: &egui::Painter,
    transform: &Transform,
    skin: &ActiveSkin,
    vmps: &VmpsSkin,
    actions: &mut Vec<Action>,
) {
    let view = transform.rect(Rect::from_min_size(pos2(0.0, 0.0), skin.size()));
    let p = app.palette();

    if let Some((top, bottom)) = vmps.background_gradient {
        theme::vertical_gradient(painter, view, top, bottom);
    }
    if let Some(image) = &vmps.background_image {
        if let Some(texture) = skin.texture(image) {
            painter.image(
                texture.id(),
                view,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    // Window controls and return button.
    let button_size = 22.0 * transform.scale;
    let gap = 4.0 * transform.scale;
    let close_rect = Rect::from_center_size(
        pos2(view.right() - button_size * 0.7, view.top() + button_size * 0.7),
        vec2(button_size, button_size),
    );
    if skin_window_button(ui, painter, close_rect, Icon::Close, with_alpha(Color32::WHITE, 0.75)).clicked() {
        actions.push(Action::Quit);
    }
    let min_rect = close_rect.translate(vec2(-(button_size + gap), 0.0));
    if skin_window_button(ui, painter, min_rect, Icon::Minimize, with_alpha(Color32::WHITE, 0.75)).clicked() {
        actions.push(Action::Minimize);
    }
    let restore_rect = min_rect.translate(vec2(-(button_size + gap), 0.0));
    if skin_window_button(
        ui,
        painter,
        restore_rect,
        Icon::Restore,
        with_alpha(Color32::WHITE, 0.75),
    )
    .on_hover_text("Return to the full player")
    .clicked()
    {
        actions.push(Action::ExitSkin);
    }

    let background = ui.interact(view, Id::unique("vmp-vmps-background"), Sense::click());
    background.context_menu(|ui| {
        ui.set_min_width(180.0);
        if ui.button("Open library").clicked() {
            actions.push(Action::ExitSkin);
            actions.push(Action::SetSection(Section::Library));
            ui.close();
        }
        if ui.button("Now Playing").clicked() {
            actions.push(Action::ExitSkin);
            actions.push(Action::SetSection(Section::NowPlaying));
            ui.close();
        }
        if ui.button("Skin settings…").clicked() {
            actions.push(Action::ExitSkin);
            actions.push(Action::OpenDialog(Dialog::Skins));
            ui.close();
        }
        ui.separator();
        if ui.button("Close VMP").clicked() {
            actions.push(Action::Quit);
            ui.close();
        }
    });

    // Video or artwork.
    if let Some(rect) = vmps.art {
        let target = transform.rect(rect);
        let video_texture = app
            .player
            .video
            .as_ref()
            .and_then(|video| video.texture())
            .cloned();
        if let Some(texture) = video_texture {
            let aspect = app
                .player
                .video
                .as_ref()
                .map(|video| video.aspect())
                .unwrap_or(16.0 / 9.0);
            painter.rect_filled(target, widgets::cr(vmps.art_radius), Color32::BLACK);
            painter.image(
                texture.id(),
                fit_aspect(target, aspect),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let art = app
                .player
                .current
                .as_ref()
                .and_then(|track| app.ui.art_handle(ui.ctx(), track.art.as_deref()));
            widgets::shadow_rect(ui, target, vmps.art_radius, p.shadow);
            widgets::paint_art(
                ui,
                target,
                art.as_ref(),
                app.player.current_id().unwrap_or(1),
                vmps.art_radius,
                &p,
            );
        }
    }

    if let Some(rect) = vmps.visualizer {
        let target = transform.rect(rect);
        crate::ui::visualizer::draw(
            painter,
            target,
            &app.ui.visualizer,
            &p,
            app.config.visualization,
            if app.player.state == PlaybackState::Playing {
                0.8
            } else {
                0.3
            },
        );
    }

    let track = app.player.current.clone();
    let title = track
        .as_ref()
        .map(|track| track.display_title().to_string())
        .unwrap_or_else(|| "Nothing playing".into());
    let artist = track
        .as_ref()
        .map(|track| {
            format!(
                "{}  ·  {}",
                track.display_artist(),
                track.display_album()
            )
        })
        .unwrap_or_else(|| "Choose a song in the library".into());
    if let Some(rect) = vmps.title {
        widgets::text(
            painter,
            ui,
            transform.rect(rect),
            &title,
            theme::bold(transform.font(15.0)),
            vmps.text_color,
            Align2::LEFT_CENTER,
        );
    }
    if let Some(rect) = vmps.artist {
        widgets::text(
            painter,
            ui,
            transform.rect(rect),
            &artist,
            theme::regular(transform.font(10.5)),
            vmps.muted_color,
            Align2::LEFT_CENTER,
        );
    }

    if let Some(rect) = vmps.seek {
        let seek_rect = transform.rect(rect);
        let position = app.ui.seek_preview.unwrap_or_else(|| app.player.position());
        let duration = app.player.duration();
        let mut seek_ui = area(ui, seek_rect);
        let seek = widgets::seek_bar(&mut seek_ui, "vmp-vmps-seek", position, duration, &p, true);
        if seek.preview.is_some() {
            app.ui.seek_preview = seek.preview;
        }
        if let Some(commit) = seek.commit {
            app.ui.seek_preview = None;
            actions.push(Action::Seek(commit));
        }
    }

    let current = app.ui.seek_preview.unwrap_or_else(|| app.player.position());
    let duration = app.player.duration();
    if let Some(rect) = vmps.time {
        let time_rect = transform.rect(rect);
        widgets::text(
            painter,
            ui,
            time_rect,
            &format_duration(current),
            theme::mono(transform.font(9.5)),
            vmps.muted_color,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            painter,
            ui,
            time_rect,
            &format_duration(duration),
            theme::mono(transform.font(9.5)),
            vmps.muted_color,
            Align2::RIGHT_CENTER,
        );
    }

    if let Some(rect) = vmps.controls {
        let controls_rect = transform.rect(rect);
        let mut controls = row_area(ui, controls_rect);
        controls.spacing_mut().item_spacing.x = 6.0 * transform.scale;
        let playing = app.player.state == PlaybackState::Playing;
        controls.add_space(((controls_rect.width() - 150.0 * transform.scale).max(0.0)) * 0.5);
        if widgets::transport_button(&mut controls, Icon::Previous, &p, true, false).clicked() {
            actions.push(Action::Previous);
        }
        if widgets::transport_button(
            &mut controls,
            if playing { Icon::Pause } else { Icon::Play },
            &p,
            true,
            true,
        )
        .clicked()
        {
            actions.push(Action::TogglePlay);
        }
        if widgets::transport_button(&mut controls, Icon::Next, &p, true, false).clicked() {
            actions.push(Action::Next);
        }
        if widgets::transport_button(&mut controls, Icon::Stop, &p, true, false).clicked() {
            actions.push(Action::Stop);
        }
    }

    if let Some(rect) = vmps.volume {
        let volume_rect = transform.rect(rect);
        let mut volume_ui = area(ui, volume_rect);
        volume_ui.horizontal(|ui| {
            let mute_icon = if app.config.muted || app.config.volume <= 0.001 {
                Icon::VolumeMute
            } else if app.config.volume < 0.45 {
                Icon::VolumeLow
            } else {
                Icon::Volume
            };
            if widgets::icon_button(
                ui,
                mute_icon,
                22.0,
                vmps.muted_color,
                with_alpha(Color32::WHITE, 0.12),
                app.config.muted,
            )
            .clicked()
            {
                actions.push(Action::ToggleMute);
            }
            let width = (ui.available_width() - 4.0).max(22.0);
            if let Some(volume) = widgets::volume_slider(ui, app.config.volume, &p, true, width) {
                actions.push(Action::SetVolume(volume));
            }
        });
    }
}

fn skin_window_button(
    ui: &mut Ui,
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    color: Color32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        Id::unique(("vmp-skin-window", icon as u8 as u32, rect.left() as i32)),
        Sense::click(),
    );
    if response.hovered() {
        painter.rect_filled(
            rect,
            widgets::cr(5.0),
            with_alpha(Color32::WHITE, 0.14),
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::paint(painter, rect.shrink(rect.width() * 0.32), icon, color, 1.3);
    response
}
