//! Bottom transport bar: seek, time, now-playing summary, playback buttons,
//! volume and view controls.

use egui::{Align2, Id, Rect, Sense, Ui, pos2, vec2};

use crate::app::VmpApp;
use crate::icons::Icon;
use crate::playback::PlaybackState;
use crate::theme::{self, Palette};
use crate::types::{Dialog, VisualizationKind};
use crate::ui::actions::Action;
use crate::ui::{area, row_area, with_alpha};
use crate::util::format_duration;
use crate::widgets;

/// Height of the full bar: seek row plus the now-playing summary.
const FULL_H: f32 = 88.0;
/// Height of the reduced bar used by the album-art Now Playing layout.
const REDUCED_H: f32 = 72.0;

/// Height the transport bar needs for the current section and Now Playing mode.
pub fn height(app: &VmpApp) -> f32 {
    if reduced(app) { REDUCED_H } else { FULL_H }
}

/// True when Now Playing shows album art in the stage, so the bottom bar can
/// drop the duplicated artwork/title/artist block.
fn reduced(app: &VmpApp) -> bool {
    app.now_playing_dark()
        && !app.config.visualization.shows_visualizer()
        && app.player.video.is_none()
}

/// Right-click picker for the visualizer button, like WMP's visualization
/// menu. "Album art" turns the visualizer off and switches Now Playing to the
/// large-artwork layout.
fn visualizer_menu(app: &VmpApp, actions: &mut Vec<Action>, ui: &mut Ui) {
    ui.set_min_width(190.0);
    if ui
        .selectable_label(
            app.config.visualization == VisualizationKind::Off,
            "Album art (no visualizer)",
        )
        .clicked()
    {
        actions.push(Action::SetVisualization(VisualizationKind::Off));
        ui.close();
    }
    ui.separator();
    for kind in VisualizationKind::ALL {
        if !kind.shows_visualizer() {
            continue;
        }
        if ui
            .selectable_label(app.config.visualization == kind, kind.label())
            .clicked()
        {
            actions.push(Action::SetVisualization(kind));
            ui.close();
        }
    }
}

pub fn show(app: &mut VmpApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let dark = app.now_playing_dark();
    let mut bar = area(ui, rect);

    if dark {
        theme::vertical_gradient(
            bar.painter(),
            rect,
            theme::mix(p.np_bottom, p.np_panel, 0.55),
            p.np_bottom,
        );
    } else {
        theme::vertical_gradient(
            bar.painter(),
            rect,
            theme::mix(p.chrome_top, p.panel, 0.35),
            p.panel_alt,
        );
    }
    bar.painter().rect_filled(
        Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.top() + 1.0)),
        0,
        if dark { p.np_border } else { p.border },
    );

    let base = if dark { p.np_text } else { p.text };
    let muted = if dark { p.np_muted } else { p.text_muted };

    if reduced(app) {
        show_reduced(app, &mut bar, rect, actions, &p);
        return;
    }

    // Seek row.
    let time_w = 48.0;
    let seek_rect = Rect::from_min_max(
        pos2(rect.left() + 16.0 + time_w, rect.top() + 8.0),
        pos2(rect.right() - 16.0 - time_w, rect.top() + 26.0),
    );
    let position = if let Some(preview) = app.ui.seek_preview {
        preview
    } else {
        app.player.position()
    };
    let duration = app.player.duration();
    let mut seek_ui = area(&mut bar, seek_rect);
    let result = widgets::seek_bar(&mut seek_ui, "transport-seek", position, duration, &p, dark);
    if result.preview.is_some() {
        app.ui.seek_preview = result.preview;
    }
    if let Some(commit) = result.commit {
        app.ui.seek_preview = None;
        actions.push(Action::Seek(commit));
    }
    let elapsed = format_duration(position);
    let total = format_duration(duration);
    widgets::text(
        bar.painter(),
        &bar,
        Rect::from_min_max(
            pos2(rect.left() + 14.0, rect.top() + 8.0),
            pos2(rect.left() + 14.0 + time_w - 5.0, rect.top() + 26.0),
        ),
        &elapsed,
        theme::mono(10.5),
        if app.ui.seek_preview.is_some() { p.accent_hover } else { muted },
        Align2::RIGHT_CENTER,
    );
    widgets::text(
        bar.painter(),
        &bar,
        Rect::from_min_max(
            pos2(rect.right() - 14.0 - time_w, rect.top() + 8.0),
            pos2(rect.right() - 14.0, rect.top() + 26.0),
        ),
        &total,
        theme::mono(10.5),
        muted,
        Align2::LEFT_CENTER,
    );

    // Now-playing summary.
    let info_w = (rect.width() * 0.30).clamp(240.0, 360.0);
    let info_rect = Rect::from_min_max(
        pos2(rect.left() + 16.0, rect.top() + 30.0),
        pos2(rect.left() + 16.0 + info_w, rect.bottom() - 4.0),
    );
    let track = app.player.current.clone();
    let art_rect = Rect::from_min_size(pos2(info_rect.left(), info_rect.top() + 3.0), vec2(50.0, 50.0));
    let art_texture = match &track {
        Some(t) => app.ui.art_handle(ui.ctx(), t.art.as_deref()),
        None => None,
    };
    let seed = track.as_ref().map(|t| t.id).unwrap_or(1);
    widgets::paint_art(&mut bar, art_rect, art_texture.as_ref(), seed, 3.0, &p);
    let art_resp = bar.interact(art_rect, Id::unique("transport-art"), Sense::click());
    if art_resp.clicked() {
        actions.push(Action::SetSection(crate::types::Section::NowPlaying));
    }
    art_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let text_left = art_rect.right() + 11.0;
    let text_right = info_rect.right() - 2.0;
    let title = track
        .as_ref()
        .map(|t| t.display_title().to_string())
        .unwrap_or_else(|| "Nothing playing".into());
    let artist = track
        .as_ref()
        .map(|t| {
            format!(
                "{}  ·  {}",
                t.display_artist(),
                t.display_album()
            )
        })
        .unwrap_or_else(|| "Double-click a song to begin".into());
    widgets::text(
        bar.painter(),
        &bar,
        Rect::from_min_max(pos2(text_left, info_rect.top() + 1.0), pos2(text_right, info_rect.top() + 19.0)),
        &title,
        theme::bold(13.0),
        base,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        bar.painter(),
        &bar,
        Rect::from_min_max(pos2(text_left, info_rect.top() + 18.0), pos2(text_right, info_rect.top() + 34.0)),
        &artist,
        theme::regular(11.0),
        muted,
        Align2::LEFT_CENTER,
    );
    if let Some(track) = &track {
        widgets::star_rating(
            bar.painter(),
            Rect::from_min_max(
                pos2(text_left, info_rect.top() + 36.0),
                pos2(text_left + 68.0, info_rect.top() + 47.0),
            ),
            track.rating,
            p.warning,
            with_alpha(muted, if dark { 0.35 } else { 0.55 }),
        );
        if let Some(video) = &track.video {
            if video.width > 0 {
                widgets::text(
                    bar.painter(),
                    &bar,
                    Rect::from_min_max(
                        pos2(text_left + 78.0, info_rect.top() + 34.0),
                        pos2(text_right, info_rect.top() + 48.0),
                    ),
                    &format!("{}×{}", video.width, video.height),
                    theme::mono(9.5),
                    muted,
                    Align2::LEFT_CENTER,
                );
            }
        }
    }

    // Centre transport.
    let playing = app.player.state == PlaybackState::Playing;
    let center_w = 224.0;
    let center_rect = Rect::from_center_size(
        pos2(rect.center().x, info_rect.center().y),
        vec2(center_w, 46.0),
    );
    let mut center = row_area(&mut bar, center_rect);
    center.spacing_mut().item_spacing.x = 2.0;
    let shuffle = widgets::transport_button(&mut center, Icon::Shuffle, &p, dark, false);
    let shuffle = shuffle.on_hover_text(if app.player.shuffle { "Shuffle: on" } else { "Shuffle: off" });
    if shuffle.clicked() {
        actions.push(Action::ToggleShuffle);
    }
    if app.player.shuffle {
        bar.painter().rect_filled(
            Rect::from_center_size(pos2(center_rect.left() + 16.0, center_rect.bottom() - 3.0), vec2(12.0, 2.0)),
            widgets::cr(1.0),
            p.accent,
        );
    }
    let prev = widgets::transport_button(&mut center, Icon::Previous, &p, dark, false);
    if prev.clicked() {
        actions.push(Action::Previous);
    }
    prev.on_hover_text("Previous");
    let play = widgets::transport_button(
        &mut center,
        if playing { Icon::Pause } else { Icon::Play },
        &p,
        dark,
        true,
    );
    if play.clicked() {
        actions.push(Action::TogglePlay);
    }
    play.on_hover_text(if playing { "Pause" } else { "Play" });
    let next = widgets::transport_button(&mut center, Icon::Next, &p, dark, false);
    if next.clicked() {
        actions.push(Action::Next);
    }
    next.on_hover_text("Next");
    let repeat = widgets::transport_button(
        &mut center,
        if app.player.repeat == crate::types::RepeatMode::One {
            Icon::RepeatOne
        } else {
            Icon::Repeat
        },
        &p,
        dark,
        false,
    );
    let repeat = repeat.on_hover_text(match app.player.repeat {
        crate::types::RepeatMode::Off => "Repeat: off",
        crate::types::RepeatMode::All => "Repeat: all",
        crate::types::RepeatMode::One => "Repeat: one",
    });
    if repeat.clicked() {
        actions.push(Action::CycleRepeat);
    }
    if app.player.repeat != crate::types::RepeatMode::Off {
        bar.painter().rect_filled(
            Rect::from_center_size(pos2(center_rect.right() - 16.0, center_rect.bottom() - 3.0), vec2(12.0, 2.0)),
            widgets::cr(1.0),
            p.accent,
        );
    }

    // Right-hand controls, laid out right to left.
    let right_rect = Rect::from_min_max(
        pos2((rect.right() - 342.0).max(center_rect.right() + 10.0), info_rect.top() + 4.0),
        pos2(rect.right() - 12.0, info_rect.bottom()),
    );
    let mut right = bar.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right.spacing_mut().item_spacing.x = 3.0;

    let fullscreen = widgets::icon_button(
        &mut right,
        if app.ui.fullscreen_video { Icon::ExitFullscreen } else { Icon::Fullscreen },
        28.0,
        muted,
        p.hover,
        app.ui.fullscreen_video,
    );
    if fullscreen.clicked() {
        actions.push(Action::ToggleFullscreen);
    }
    fullscreen.on_hover_text("Full screen (F)");
    let compact = widgets::icon_button(&mut right, Icon::Minimize, 28.0, muted, p.hover, false);
    if compact.clicked() {
        actions.push(Action::ToggleCompact);
    }
    compact.on_hover_text("Compact player");
    let queue = widgets::icon_button(
        &mut right,
        Icon::Playlist,
        28.0,
        if app.ui.show_playlist { p.accent } else { muted },
        p.hover,
        app.ui.show_playlist,
    );
    if queue.clicked() {
        actions.push(Action::TogglePlaylistPane);
    }
    queue.on_hover_text("Show the queue");
    let viz = widgets::icon_button(&mut right, Icon::Equalizer, 28.0, muted, p.hover, false);
    if viz.clicked() {
        actions.push(Action::SetVisualization(app.config.visualization.next()));
    }
    viz.on_hover_text(format!(
        "Visualizer: {} (right-click to choose)",
        app.config.visualization.label()
    ))
    .context_menu(|ui| visualizer_menu(app, actions, ui));
    let eq = widgets::icon_button(&mut right, Icon::Equalizer, 28.0, muted, p.hover, false);
    if eq.clicked() {
        actions.push(Action::OpenDialog(Dialog::Equalizer));
    }
    eq.on_hover_text("Equalizer");
    widgets::divider_v(&mut right, 22.0, &p);
    let slider_width = if rect.width() < 1040.0 { 64.0 } else { 88.0 };
    let volume_change = widgets::volume_slider(&mut right, app.config.volume, &p, dark, slider_width);
    if let Some(value) = volume_change {
        actions.push(Action::SetVolume(value));
    }
    let volume_icon = if app.config.muted || app.config.volume <= 0.001 {
        Icon::VolumeMute
    } else if app.config.volume < 0.45 {
        Icon::VolumeLow
    } else {
        Icon::Volume
    };
    let vol = widgets::icon_button(&mut right, volume_icon, 26.0, muted, p.hover, app.config.muted);
    if vol.clicked() {
        actions.push(Action::ToggleMute);
    }
    vol.on_hover_text("Mute (M)");

    // Small visual separator between transport and info columns.
    bar.painter().rect_filled(
        Rect::from_min_max(
            pos2(info_rect.right() + 8.0, info_rect.top() + 6.0),
            pos2(info_rect.right() + 9.0, info_rect.bottom() - 6.0),
        ),
        0,
        if dark { p.np_border } else { p.border },
    );
}

/// Reduced transport bar for the album-art Now Playing layout. The stage
/// already shows the artwork, title and artist, so this bar keeps only the
/// seek row, mode toggles, transport buttons and the right-hand utilities.
fn show_reduced(
    app: &mut VmpApp,
    ui: &mut Ui,
    rect: Rect,
    actions: &mut Vec<Action>,
    p: &Palette,
) {
    let muted = p.np_muted;

    // Seek row.
    let time_w = 48.0;
    let seek_rect = Rect::from_min_max(
        pos2(rect.left() + 16.0 + time_w, rect.top() + 7.0),
        pos2(rect.right() - 16.0 - time_w, rect.top() + 25.0),
    );
    let position = app.ui.seek_preview.unwrap_or_else(|| app.player.position());
    let duration = app.player.duration();
    let mut seek_ui = area(ui, seek_rect);
    let result = widgets::seek_bar(&mut seek_ui, "transport-seek", position, duration, p, true);
    if result.preview.is_some() {
        app.ui.seek_preview = result.preview;
    }
    if let Some(commit) = result.commit {
        app.ui.seek_preview = None;
        actions.push(Action::Seek(commit));
    }
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 14.0, rect.top() + 7.0),
            pos2(rect.left() + 14.0 + time_w - 5.0, rect.top() + 25.0),
        ),
        &format_duration(position),
        theme::mono(10.5),
        if app.ui.seek_preview.is_some() {
            p.accent_hover
        } else {
            muted
        },
        Align2::RIGHT_CENTER,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(rect.right() - 14.0 - time_w, rect.top() + 7.0),
            pos2(rect.right() - 14.0, rect.top() + 25.0),
        ),
        &format_duration(duration),
        theme::mono(10.5),
        muted,
        Align2::LEFT_CENTER,
    );

    let controls = Rect::from_min_max(
        pos2(rect.left() + 14.0, rect.top() + 27.0),
        pos2(rect.right() - 14.0, rect.bottom() - 1.0),
    );

    // Shuffle and repeat live on the left edge.
    let mut modes = row_area(
        ui,
        Rect::from_min_size(controls.left_top(), vec2(80.0, controls.height())),
    );
    modes.spacing_mut().item_spacing.x = 3.0;
    let shuffle = widgets::transport_button(&mut modes, Icon::Shuffle, p, true, false);
    if shuffle.clicked() {
        actions.push(Action::ToggleShuffle);
    }
    shuffle.clone().on_hover_text(if app.player.shuffle {
        "Shuffle: on"
    } else {
        "Shuffle: off"
    });
    if app.player.shuffle {
        ui.painter().rect_filled(
            Rect::from_center_size(
                pos2(shuffle.rect.center().x, rect.bottom() - 5.0),
                vec2(12.0, 2.0),
            ),
            widgets::cr(1.0),
            p.accent,
        );
    }
    let repeat = widgets::transport_button(
        &mut modes,
        if app.player.repeat == crate::types::RepeatMode::One {
            Icon::RepeatOne
        } else {
            Icon::Repeat
        },
        p,
        true,
        false,
    );
    if repeat.clicked() {
        actions.push(Action::CycleRepeat);
    }
    repeat.clone().on_hover_text(match app.player.repeat {
        crate::types::RepeatMode::Off => "Repeat: off",
        crate::types::RepeatMode::All => "Repeat: all",
        crate::types::RepeatMode::One => "Repeat: one",
    });
    if app.player.repeat != crate::types::RepeatMode::Off {
        ui.painter().rect_filled(
            Rect::from_center_size(
                pos2(repeat.rect.center().x, rect.bottom() - 5.0),
                vec2(12.0, 2.0),
            ),
            widgets::cr(1.0),
            p.accent,
        );
    }

    // Playback controls stay centred, as in WMP's album-art view.
    let playing = app.player.state == PlaybackState::Playing;
    let center_rect =
        Rect::from_center_size(controls.center(), vec2(170.0, controls.height()));
    let mut center = row_area(ui, center_rect);
    center.spacing_mut().item_spacing.x = 3.0;
    let prev = widgets::transport_button(&mut center, Icon::Previous, p, true, false);
    if prev.clicked() {
        actions.push(Action::Previous);
    }
    prev.on_hover_text("Previous");
    let play = widgets::transport_button(
        &mut center,
        if playing { Icon::Pause } else { Icon::Play },
        p,
        true,
        true,
    );
    if play.clicked() {
        actions.push(Action::TogglePlay);
    }
    play.on_hover_text(if playing { "Pause" } else { "Play" });
    let next = widgets::transport_button(&mut center, Icon::Next, p, true, false);
    if next.clicked() {
        actions.push(Action::Next);
    }
    next.on_hover_text("Next");
    let stop = widgets::transport_button(&mut center, Icon::Stop, p, true, false);
    if stop.clicked() {
        actions.push(Action::Stop);
    }
    stop.on_hover_text("Stop");

    // Utilities on the right.
    let right_w = if rect.width() < 1040.0 { 300.0 } else { 324.0 };
    let right_rect = Rect::from_min_max(
        pos2(
            (rect.right() - right_w).max(center_rect.right() + 10.0),
            controls.top(),
        ),
        pos2(rect.right() - 12.0, controls.bottom()),
    );
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right.spacing_mut().item_spacing.x = 3.0;

    let fullscreen = widgets::icon_button(
        &mut right,
        if app.ui.fullscreen_video {
            Icon::ExitFullscreen
        } else {
            Icon::Fullscreen
        },
        28.0,
        muted,
        p.hover,
        app.ui.fullscreen_video,
    );
    if fullscreen.clicked() {
        actions.push(Action::ToggleFullscreen);
    }
    fullscreen.on_hover_text("Full screen (F)");
    let compact = widgets::icon_button(&mut right, Icon::Minimize, 28.0, muted, p.hover, false);
    if compact.clicked() {
        actions.push(Action::ToggleCompact);
    }
    compact.on_hover_text("Compact player");
    let queue = widgets::icon_button(
        &mut right,
        Icon::Playlist,
        28.0,
        if app.ui.show_playlist {
            p.accent
        } else {
            muted
        },
        p.hover,
        app.ui.show_playlist,
    );
    if queue.clicked() {
        actions.push(Action::TogglePlaylistPane);
    }
    queue.on_hover_text("Show the queue");
    let viz = widgets::icon_button(
        &mut right,
        if app.config.visualization.shows_visualizer() {
            Icon::Equalizer
        } else {
            Icon::MusicNote
        },
        28.0,
        muted,
        p.hover,
        false,
    );
    if viz.clicked() {
        actions.push(Action::SetVisualization(app.config.visualization.next()));
    }
    viz.on_hover_text(if app.config.visualization.shows_visualizer() {
        format!(
            "Visualizer: {} (right-click to choose)",
            app.config.visualization.label()
        )
    } else {
        "Visualizer off (right-click to choose)".to_string()
    })
    .context_menu(|ui| visualizer_menu(app, actions, ui));
    widgets::divider_v(&mut right, 22.0, p);
    let slider_width = if rect.width() < 1040.0 { 64.0 } else { 88.0 };
    let volume_change = widgets::volume_slider(&mut right, app.config.volume, p, true, slider_width);
    if let Some(value) = volume_change {
        actions.push(Action::SetVolume(value));
    }
    let volume_icon = if app.config.muted || app.config.volume <= 0.001 {
        Icon::VolumeMute
    } else if app.config.volume < 0.45 {
        Icon::VolumeLow
    } else {
        Icon::Volume
    };
    let vol = widgets::icon_button(
        &mut right,
        volume_icon,
        26.0,
        muted,
        p.hover,
        app.config.muted,
    );
    if vol.clicked() {
        actions.push(Action::ToggleMute);
    }
    vol.on_hover_text("Mute (M)");
}
