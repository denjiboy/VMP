//! The immersive Now Playing page and the full-screen playback view.

use egui::{
    Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::playback::PlaybackState;
use crate::theme;
use crate::types::Section;
use crate::ui::actions::Action;
use crate::ui::{area, row_area, with_alpha};
use crate::util::format_duration;
use crate::widgets;

pub fn show(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let rect = ui.max_rect();
    let p = app.palette();

    let show_queue = app.ui.show_playlist && rect.width() > 980.0;
    let queue_w = 296.0;
    let main_rect = if show_queue {
        Rect::from_min_max(rect.min, pos2(rect.right() - queue_w, rect.bottom()))
    } else {
        rect
    };

    theme::vertical_gradient(ui.painter(), rect, p.np_top, p.np_bottom);
    paint_stage(app, ui, main_rect, actions);

    if show_queue {
        let queue_rect = Rect::from_min_max(
            pos2(rect.right() - queue_w, rect.top()),
            rect.right_bottom(),
        );
        let mut queue_ui = area(ui, queue_rect);
        crate::ui::playlist::show_pane(app, &mut queue_ui, actions, true);
    }
}

fn paint_stage(app: &mut VmpApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let painter = ui.painter().clone();

    // Faint vignette to focus attention on the artwork.
    painter.rect_filled(
        Rect::from_min_max(rect.left_top(), pos2(rect.left() + 1.0, rect.bottom())),
        0,
        p.np_border,
    );
    theme::vertical_gradient(
        &painter,
        Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.top() + rect.height() * 0.3)),
        with_alpha(p.accent, 0.08),
        Color32::TRANSPARENT,
    );

    let Some(track) = app.player.current.clone() else {
        paint_empty(app, ui, rect, actions);
        return;
    };

    // Video textures are collected before painting so the mutable player
    // lookup cannot conflict with the painter.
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
    let kind = app.config.visualization;
    let playing = app.player.state == PlaybackState::Playing;

    // Video takes over the stage regardless of the visualization setting.
    if let Some(texture) = &video_texture {
        let video_rect = fit_aspect(rect.shrink(18.0), video_aspect);
        painter.rect_filled(video_rect.expand(2.0), widgets::cr(4.0), Color32::BLACK);
        painter.rect_stroke(
            video_rect.expand(2.0),
            widgets::cr(4.0),
            Stroke::new(1.0, p.np_border),
            StrokeKind::Inside,
        );
        ui.put(
            video_rect,
            egui::Image::new(texture).fit_to_exact_size(video_rect.size()),
        );
        let click = ui.interact(video_rect, Id::unique("vmp-np-video"), Sense::click());
        if click.double_clicked() {
            actions.push(Action::ToggleFullscreen);
        }
        click.on_hover_cursor(CursorIcon::PointingHand);
        return;
    }

    // Visualizer mode: the stage belongs to the visualization alone. The
    // artwork and track details stay in the bottom bar, as in WMP.
    if kind.shows_visualizer() {
        crate::ui::visualizer::draw(
            &painter,
            rect,
            &app.ui.visualizer,
            &p,
            kind,
            if playing { 1.0 } else { 0.55 },
        );
        return;
    }

    // Album-art mode: the stage carries the artwork and track details, so the
    // bottom bar collapses to a plain transport row.
    let art_texture = app.ui.art_handle(ui.ctx(), track.art.as_deref());
    let average = app
        .ui
        .average_color(ui.ctx(), track.art.as_deref())
        .unwrap_or(p.accent);
    let art_size = (rect.height() * 0.46)
        .min(rect.width() * 0.44)
        .clamp(160.0, 380.0);
    let gap = 24.0;
    let total_h = art_size + gap + 100.0;
    let top = (rect.center().y - total_h * 0.5).max(rect.top() + 18.0);
    let art_rect = Rect::from_min_size(
        pos2(rect.center().x - art_size * 0.5, top),
        vec2(art_size, art_size),
    );

    theme::glow(&painter, art_rect.center(), art_size * 0.9, average, 0.35);
    widgets::shadow_rect(ui, art_rect, 8.0, Color32::from_black_alpha(140));
    widgets::paint_art(ui, art_rect, art_texture.as_ref(), track.id, 8.0, &p);

    // Track details under the artwork.
    let text_top = art_rect.bottom() + gap;
    let line = |offset: f32, height: f32| {
        Rect::from_min_max(
            pos2(rect.left() + 40.0, text_top + offset),
            pos2(rect.right() - 40.0, text_top + offset + height),
        )
    };
    widgets::text(
        &painter,
        ui,
        line(0.0, 36.0),
        track.display_title(),
        theme::bold(30.0),
        p.np_text,
        Align2::CENTER_CENTER,
    );
    widgets::text(
        &painter,
        ui,
        line(35.0, 20.0),
        &format!("{}  ·  {}", track.display_artist(), track.display_album()),
        theme::regular(14.0),
        p.np_muted,
        Align2::CENTER_CENTER,
    );
    let mut meta = Vec::new();
    if let Some(year) = track.year {
        meta.push(year.to_string());
    }
    meta.push(format_duration(track.duration));
    if !track.genre.trim().is_empty() {
        meta.push(track.display_genre().to_string());
    }
    widgets::text(
        &painter,
        ui,
        line(55.0, 16.0),
        &meta.join("  ·  "),
        theme::regular(11.0),
        with_alpha(p.np_muted, 0.8),
        Align2::CENTER_CENTER,
    );

    // Clickable five-star rating.
    let star_rect = Rect::from_center_size(
        pos2(rect.center().x, text_top + 84.0),
        vec2(104.0, 15.0),
    );
    widgets::star_rating(
        &painter,
        star_rect,
        track.rating,
        p.warning,
        with_alpha(p.np_muted, 0.4),
    );
    let stars = ui.interact(star_rect, Id::unique("vmp-np-rating"), Sense::click());
    if stars.clicked() {
        if let Some(pointer) = stars.interact_pointer_pos() {
            let value = (((pointer.x - star_rect.left()) / (star_rect.width() / 5.0))
                .floor() as i32
                + 1)
                .clamp(1, 5) as u8;
            let rating = if track.rating == value { 0 } else { value };
            actions.push(Action::SetRating(track.id, rating));
        }
    }
    if stars.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn paint_empty(app: &mut VmpApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let painter = ui.painter().clone();
    if app.config.visualization.shows_visualizer() {
        crate::ui::visualizer::idle_wave(
            &painter,
            Rect::from_center_size(
                pos2(rect.center().x, rect.center().y + 40.0),
                vec2(rect.width().min(520.0), 80.0),
            ),
            app.started_at.elapsed().as_secs_f32(),
            with_alpha(p.accent, 0.35),
        );
    }
    icons::paint(
        &painter,
        Rect::from_center_size(
            pos2(rect.center().x, rect.center().y - 96.0),
            vec2(66.0, 66.0),
        ),
        Icon::MusicNote,
        with_alpha(p.np_muted, 0.55),
        1.8,
    );
    widgets::text(
        &painter,
        ui,
        Rect::from_center_size(
            pos2(rect.center().x, rect.center().y - 26.0),
            vec2(rect.width() - 60.0, 34.0),
        ),
        "Nothing is playing",
        theme::bold(26.0),
        p.np_text,
        Align2::CENTER_CENTER,
    );
    widgets::text(
        &painter,
        ui,
        Rect::from_center_size(
            pos2(rect.center().x, rect.center().y + 4.0),
            vec2(rect.width() - 80.0, 22.0),
        ),
        "Pick a song from your library, or open a media file to begin.",
        theme::regular(12.0),
        p.np_muted,
        Align2::CENTER_CENTER,
    );

    let buttons = Rect::from_center_size(
        pos2(rect.center().x, rect.center().y + 108.0),
        vec2(360.0, 34.0),
    );
    let mut row = row_area(ui, buttons);
    row.spacing_mut().item_spacing.x = 8.0;
    if widgets::accent_button(&mut row, "Open library", Some(Icon::Library), &p).clicked() {
        actions.push(Action::SetSection(Section::Library));
    }
    if widgets::secondary_button(&mut row, "Add music", Some(Icon::Plus), &p).clicked() {
        app.request_add_files();
    }
    if widgets::secondary_button(&mut row, "Visualizer", Some(Icon::Equalizer), &p).clicked() {
        actions.push(Action::SetVisualization(app.config.visualization.next()));
    }
}

pub fn show_fullscreen(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let rect = ui.max_rect();
    let p = app.palette();
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0, Color32::BLACK);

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
    let playing = app.player.state == PlaybackState::Playing;
    let track = app.player.current.clone();

    if let Some(texture) = &video_texture {
        let video_rect = fit_aspect(rect, video_aspect);
        ui.put(
            video_rect,
            egui::Image::new(texture).fit_to_exact_size(video_rect.size()),
        );
    } else if let Some(track) = &track {
        if app.config.visualization.shows_visualizer() {
            crate::ui::visualizer::draw(
                &painter,
                rect,
                &app.ui.visualizer,
                &p,
                app.config.visualization,
                1.0,
            );
        } else {
            // Album-art mode: keep the artwork large on the black stage.
            let art_size = (rect.height() * 0.62).min(rect.width() * 0.62);
            let art_rect =
                Rect::from_center_size(rect.center(), vec2(art_size, art_size));
            let texture = app.ui.art_handle(ui.ctx(), track.art.as_deref());
            widgets::shadow_rect(ui, art_rect, 12.0, Color32::from_black_alpha(180));
            widgets::paint_art(ui, art_rect, texture.as_ref(), track.id, 10.0, &p);
        }
    } else {
        widgets::text(
            &painter,
            ui,
            rect,
            "Nothing is playing",
            theme::bold(26.0),
            p.np_muted,
            Align2::CENTER_CENTER,
        );
    }

    // Top overlay: title and the way out.
    let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 64.0));
    theme::vertical_gradient(
        &painter,
        top,
        Color32::from_black_alpha(170),
        Color32::TRANSPARENT,
    );
    let title = track
        .as_ref()
        .map(|t| format!("{} — {}", t.display_title(), t.display_artist()))
        .unwrap_or_else(|| "VMP".into());
    widgets::text(
        &painter,
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 24.0, rect.top() + 12.0),
            pos2(rect.right() - 80.0, rect.top() + 46.0),
        ),
        &title,
        theme::bold(16.0),
        Color32::WHITE,
        Align2::LEFT_CENTER,
    );
    let exit_rect = Rect::from_center_size(
        pos2(rect.right() - 34.0, rect.top() + 34.0),
        vec2(32.0, 32.0),
    );
    let exit = ui.interact(exit_rect, Id::unique("vmp-fs-exit"), Sense::click());
    if exit.hovered() {
        painter.circle_filled(exit_rect.center(), 16.0, Color32::from_white_alpha(40));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::paint(
        &painter,
        exit_rect.shrink(8.0),
        Icon::ExitFullscreen,
        Color32::WHITE,
        1.5,
    );
    if exit.clicked() {
        actions.push(Action::ToggleFullscreen);
    }
    exit.on_hover_text("Exit full screen (Esc)");

    let pointer = ui.ctx().pointer_latest_pos();
    let controls_visible = pointer
        .map(|pos| pos.y > rect.bottom() - 150.0)
        .unwrap_or(false);

    if controls_visible {
        let controls = Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - 118.0),
            rect.right_bottom(),
        );
        theme::vertical_gradient(
            &painter,
            controls,
            Color32::TRANSPARENT,
            Color32::from_black_alpha(210),
        );

        let seek_rect = Rect::from_min_max(
            pos2(rect.left() + 40.0, rect.bottom() - 96.0),
            pos2(rect.right() - 40.0, rect.bottom() - 78.0),
        );
        let position = app.ui.seek_preview.unwrap_or_else(|| app.player.position());
        let duration = app.player.duration();
        let mut seek_ui = area(ui, seek_rect);
        let seek = widgets::seek_bar(&mut seek_ui, "vmp-fs-seek", position, duration, &p, true);
        if seek.preview.is_some() {
            app.ui.seek_preview = seek.preview;
        }
        if let Some(commit) = seek.commit {
            app.ui.seek_preview = None;
            actions.push(Action::Seek(commit));
        }
        widgets::text(
            &painter,
            ui,
            Rect::from_min_max(
                pos2(rect.left() + 40.0, seek_rect.bottom()),
                pos2(rect.left() + 160.0, rect.bottom() - 50.0),
            ),
            &format_duration(position),
            theme::mono(10.5),
            Color32::from_white_alpha(190),
            Align2::LEFT_CENTER,
        );
        widgets::text(
            &painter,
            ui,
            Rect::from_min_max(
                pos2(rect.right() - 160.0, seek_rect.bottom()),
                pos2(rect.right() - 40.0, rect.bottom() - 50.0),
            ),
            &format_duration(duration),
            theme::mono(10.5),
            Color32::from_white_alpha(190),
            Align2::RIGHT_CENTER,
        );

        let transport_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - 46.0),
            vec2(260.0, 48.0),
        );
        let mut transport = row_area(ui, transport_rect);
        transport.spacing_mut().item_spacing.x = 4.0;
        if widgets::transport_button(&mut transport, Icon::Previous, &p, true, false).clicked() {
            actions.push(Action::Previous);
        }
        if widgets::transport_button(
            &mut transport,
            if playing { Icon::Pause } else { Icon::Play },
            &p,
            true,
            true,
        )
        .clicked()
        {
            actions.push(Action::TogglePlay);
        }
        if widgets::transport_button(&mut transport, Icon::Next, &p, true, false).clicked() {
            actions.push(Action::Next);
        }
        if widgets::transport_button(&mut transport, Icon::Stop, &p, true, false).clicked() {
            actions.push(Action::Stop);
        }
        if widgets::transport_button(&mut transport, Icon::Volume, &p, true, false).clicked() {
            actions.push(Action::ToggleMute);
        }
    }

    // Always leave a hint in the bottom-right corner when controls are hidden.
    if !controls_visible {
        widgets::text(
            &painter,
            ui,
            Rect::from_min_max(
                pos2(rect.right() - 260.0, rect.bottom() - 30.0),
                pos2(rect.right() - 18.0, rect.bottom() - 10.0),
            ),
            "Move the pointer down for controls · Esc to exit",
            theme::regular(10.0),
            Color32::from_white_alpha(90),
            Align2::RIGHT_CENTER,
        );
    }

}

/// Fits a rectangle with `aspect = width / height` inside `outer`, centred.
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
