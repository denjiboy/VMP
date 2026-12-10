//! Compact "mini player" layout. It deliberately uses the classic palette so
//! the small window keeps the Windows Media Player style even when the main
//! window is using Aero or Carbon.

use egui::{Align2, Color32, CursorIcon, Id, PointerButton, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::playback::PlaybackState;
use crate::theme::{self, Palette};
use crate::types::ThemeId;
use crate::ui::actions::Action;
use crate::ui::{area, row_area, with_alpha};
use crate::util::format_duration;
use crate::widgets;

pub fn show(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let rect = ui.max_rect();
    let p = Palette::for_theme(ThemeId::Classic);
    let painter = ui.painter().clone();

    // Classic brushed-metal shell.
    theme::vertical_gradient(&painter, rect, p.chrome_top, p.chrome_bottom);
    painter.rect_stroke(
        rect.shrink(0.5),
        0,
        Stroke::new(1.0, p.chrome_border),
        StrokeKind::Inside,
    );
    theme::bevel(&painter, rect.shrink(2.0), true, &p);
    theme::vertical_gradient(
        &painter,
        Rect::from_min_max(
            pos2(rect.left(), rect.top() + 1.0),
            pos2(rect.right(), rect.top() + rect.height() * 0.45),
        ),
        with_alpha(Color32::WHITE, 0.30),
        Color32::TRANSPARENT,
    );

    // Dragging and double-click-to-restore on the top strip.
    let title_h = 22.0;
    let drag_rect = Rect::from_min_max(
        rect.left_top(),
        pos2(rect.right() - 58.0, rect.top() + title_h),
    );
    let drag = ui.interact(drag_rect, Id::unique("vmp-compact-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        actions.push(Action::StartDrag);
    }
    if drag.double_clicked() {
        actions.push(Action::ToggleCompact);
    }

    // Title strip.
    theme::vertical_gradient(
        &painter,
        Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.top() + title_h)),
        theme::mix(p.accent, p.chrome_top, 0.55),
        theme::mix(p.accent_pressed, p.chrome_bottom, 0.35),
    );
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + 6.0, rect.top() + 7.0),
            pos2(rect.left() + 12.0, rect.top() + 15.0),
        ),
        widgets::cr(2.0),
        Color32::WHITE,
    );
    widgets::text(
        &painter,
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 17.0, rect.top()),
            pos2(rect.right() - 60.0, rect.top() + title_h),
        ),
        if app.player.current.is_some() {
            "VMP · Now Playing"
        } else {
            "VMP"
        },
        theme::bold(9.5),
        Color32::WHITE,
        Align2::LEFT_CENTER,
    );

    // Restore and close.
    let restore_rect = Rect::from_center_size(
        pos2(rect.right() - 42.0, rect.top() + title_h * 0.5),
        vec2(18.0, 16.0),
    );
    let restore = ui.interact(restore_rect, Id::unique("vmp-compact-restore"), Sense::click());
    if restore.hovered() {
        painter.rect_filled(restore_rect, widgets::cr(3.0), with_alpha(Color32::WHITE, 0.22));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::paint(
        &painter,
        restore_rect.shrink(3.0),
        Icon::Restore,
        Color32::WHITE,
        1.2,
    );
    if restore.clicked() {
        actions.push(Action::ToggleCompact);
    }
    restore.on_hover_text("Restore full player");

    let close_rect = Rect::from_center_size(
        pos2(rect.right() - 20.0, rect.top() + title_h * 0.5),
        vec2(18.0, 16.0),
    );
    let close = ui.interact(close_rect, Id::unique("vmp-compact-close"), Sense::click());
    if close.hovered() {
        painter.rect_filled(close_rect, widgets::cr(3.0), with_alpha(p.danger, 0.85));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::paint(
        &painter,
        close_rect.shrink(3.0),
        Icon::Close,
        if close.hovered() { Color32::WHITE } else { p.text_muted },
        1.2,
    );
    if close.clicked() {
        actions.push(Action::Quit);
    }

    // Body.
    let body = Rect::from_min_max(
        pos2(rect.left() + 5.0, rect.top() + title_h + 5.0),
        pos2(rect.right() - 5.0, rect.bottom() - 5.0),
    );
    painter.rect_filled(body, widgets::cr(2.0), p.content_bg);
    painter.rect_stroke(
        body,
        widgets::cr(2.0),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );

    let track = app.player.current.clone();
    let art_size = 60.0;
    let art_rect = Rect::from_min_size(
        pos2(body.left() + 7.0, body.top() + 7.0),
        vec2(art_size, art_size),
    );
    let texture = match &track {
        Some(track) => app.ui.art_handle(ui.ctx(), track.art.as_deref()),
        None => None,
    };
    widgets::shadow_rect(ui, art_rect, 2.0, p.shadow);
    widgets::paint_art(
        ui,
        art_rect,
        texture.as_ref(),
        track.as_ref().map(|t| t.id).unwrap_or(1),
        2.0,
        &p,
    );

    let text_left = art_rect.right() + 8.0;
    let text_right = body.right() - 5.0;
    let title = track
        .as_ref()
        .map(|t| t.display_title().to_string())
        .unwrap_or_else(|| "Nothing playing".into());
    let artist = track
        .as_ref()
        .map(|t| format!("{}  ·  {}", t.display_artist(), t.display_album()))
        .unwrap_or_else(|| "Choose a song in the library".into());
    widgets::text(
        &painter,
        ui,
        Rect::from_min_max(
            pos2(text_left, body.top() + 8.0),
            pos2(text_right - 4.0, body.top() + 26.0),
        ),
        &title,
        theme::bold(11.5),
        p.text,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        &painter,
        ui,
        Rect::from_min_max(
            pos2(text_left, body.top() + 24.0),
            pos2(text_right - 4.0, body.top() + 40.0),
        ),
        &artist,
        theme::regular(9.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );

    // Small live spectrum under the text.
    let bars_rect = Rect::from_min_max(
        pos2(text_left, body.top() + 42.0),
        pos2(text_right - 6.0, body.top() + 58.0),
    );
    crate::ui::visualizer::mini_bars(
        &painter,
        bars_rect,
        &app.ui.visualizer,
        with_alpha(p.accent, 0.65),
        22,
    );

    // Seek row.
    let seek_rect = Rect::from_min_max(
        pos2(body.left() + 7.0, art_rect.bottom() + 7.0),
        pos2(body.right() - 7.0, art_rect.bottom() + 21.0),
    );
    let position = app.ui.seek_preview.unwrap_or_else(|| app.player.position());
    let duration = app.player.duration();
    let mut seek_ui = area(ui, seek_rect);
    let seek = widgets::seek_bar(&mut seek_ui, "vmp-compact-seek", position, duration, &p, false);
    if seek.preview.is_some() {
        app.ui.seek_preview = seek.preview;
    }
    if let Some(commit) = seek.commit {
        app.ui.seek_preview = None;
        actions.push(Action::Seek(commit));
    }
    let time_rect = Rect::from_min_max(
        pos2(body.left() + 8.0, seek_rect.bottom() - 1.0),
        pos2(body.right() - 8.0, seek_rect.bottom() + 11.0),
    );
    widgets::text(
        &painter,
        ui,
        time_rect,
        &format_duration(position),
        theme::mono(8.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        &painter,
        ui,
        time_rect,
        &format_duration(duration),
        theme::mono(8.5),
        p.text_muted,
        Align2::RIGHT_CENTER,
    );

    // Transport row.
    let playing = app.player.state == PlaybackState::Playing;
    let controls_rect = Rect::from_min_max(
        pos2(body.left() + 7.0, time_rect.bottom() + 1.0),
        pos2(body.right() - 7.0, body.bottom() - 3.0),
    );
    let mut controls = row_area(ui, controls_rect);
    controls.spacing_mut().item_spacing.x = 2.0;

    if widgets::transport_button(&mut controls, Icon::Previous, &p, false, false).clicked() {
        actions.push(Action::Previous);
    }
    if widgets::transport_button(
        &mut controls,
        if playing { Icon::Pause } else { Icon::Play },
        &p,
        false,
        true,
    )
    .clicked()
    {
        actions.push(Action::TogglePlay);
    }
    if widgets::transport_button(&mut controls, Icon::Next, &p, false, false).clicked() {
        actions.push(Action::Next);
    }
    controls.add_space(4.0);
    let mute_icon = if app.config.muted || app.config.volume <= 0.001 {
        Icon::VolumeMute
    } else if app.config.volume < 0.45 {
        Icon::VolumeLow
    } else {
        Icon::Volume
    };
    if widgets::icon_button(&mut controls, mute_icon, 24.0, p.text_muted, p.hover, app.config.muted)
        .clicked()
    {
        actions.push(Action::ToggleMute);
    }
    if widgets::icon_button(
        &mut controls,
        if app.ui.show_playlist {
            Icon::Playlist
        } else {
            Icon::List
        },
        24.0,
        if app.ui.show_playlist { p.accent } else { p.text_muted },
        p.hover,
        app.ui.show_playlist,
    )
    .clicked()
    {
        actions.push(Action::TogglePlaylistPane);
    }
    if widgets::icon_button(&mut controls, Icon::Equalizer, 24.0, p.text_muted, p.hover, false)
        .clicked()
    {
        actions.push(Action::SetVisualization(app.config.visualization.next()));
    }

    // Keep the whole mini player clickable for the context menu.
    let body_resp = ui.interact(body, Id::unique("vmp-compact-body"), Sense::click());
    body_resp.context_menu(|ui| {
        ui.set_min_width(180.0);
        if ui.button("Open library").clicked() {
            actions.push(Action::SetSection(crate::types::Section::Library));
            actions.push(Action::ToggleCompact);
            ui.close();
        }
        if ui.button("Now Playing").clicked() {
            actions.push(Action::SetSection(crate::types::Section::NowPlaying));
            actions.push(Action::ToggleCompact);
            ui.close();
        }
        ui.separator();
        if ui.button("Exit compact player").clicked() {
            actions.push(Action::ToggleCompact);
            ui.close();
        }
        if ui.button("Close VMP").clicked() {
            actions.push(Action::Quit);
            ui.close();
        }
    });
}
