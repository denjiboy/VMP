//! Slim status strip at the bottom of the main window.

use egui::{Align2, Rect, Ui, pos2};

use crate::app::VmpApp;
use crate::playback::PlaybackState;
use crate::theme;
use crate::util::{format_count, format_duration, format_long_duration};
use crate::widgets;

pub fn show(app: &VmpApp, ui: &mut Ui, rect: Rect) {
    let p = app.palette();
    ui.painter().rect_filled(rect, 0, p.panel_alt);
    ui.painter().rect_filled(
        Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.top() + 1.0)),
        0,
        p.border,
    );

    let font = theme::regular(10.5);
    let dark = app.now_playing_dark();
    let muted = if dark { p.np_muted } else { p.text_faint };
    let text = if dark { p.np_text } else { p.text_muted };

    let state = app.player.state;
    let (dot_color, state_label) = match state {
        PlaybackState::Playing => (p.success, "Playing"),
        PlaybackState::Paused => (p.warning, "Paused"),
        PlaybackState::Stopped => (p.text_faint, "Ready"),
    };
    let dot = pos2(rect.left() + 13.0, rect.center().y);
    ui.painter().circle_filled(dot, 3.0, dot_color);
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(rect.left() + 21.0, rect.top()), pos2(rect.left() + 70.0, rect.bottom())),
        state_label,
        theme::bold(10.5),
        text,
        Align2::LEFT_CENTER,
    );

    let left_limit = rect.left() + 82.0;
    let mut center_text = String::new();
    if let Some(track) = &app.player.current {
        center_text = format!("{} — {}", track.display_title(), track.display_artist());
    }
    if let Some(scan) = &app.scan {
        if scan.running {
            center_text = if scan.total > 0 {
                format!(
                    "Scanning library · {} of {} files · {} added",
                    scan.done, scan.total, scan.added
                )
            } else {
                "Scanning library…".to_string()
            };
        }
    }
    if let Some(sync) = &app.sync {
        let snapshot = sync.snapshot();
        if !snapshot.finished {
            center_text = format!(
                "Syncing to {} · {:.0}% · {}",
                sync.destination
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("device"),
                snapshot_bytes(&snapshot),
                snapshot.current
            );
        }
    }
    if !center_text.is_empty() {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(pos2(left_limit, rect.top()), pos2(rect.right() - 420.0, rect.bottom())),
            &center_text,
            font.clone(),
            muted,
            Align2::LEFT_CENTER,
        );
    }

    let right_text = if !app.ui.selection.is_empty() {
        format_count(app.ui.selection.len(), "item selected", "items selected")
    } else {
        let (songs, videos, duration) = app.library_summary();
        if songs + videos == 0 {
            "Library is empty · add a folder to begin".to_string()
        } else {
            let mut parts = Vec::new();
            if songs > 0 {
                parts.push(format_count(songs, "song", "songs"));
            }
            if videos > 0 {
                parts.push(format_count(videos, "video", "videos"));
            }
            format!("{} · {}", parts.join(" · "), format_long_duration(duration))
        }
    };
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(rect.right() - 410.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom())),
        &right_text,
        font,
        muted,
        Align2::RIGHT_CENTER,
    );

    // Position readout while something is loaded.
    if app.player.current.is_some() && app.ui.selection.is_empty() {
        let pos = format!(
            "{} / {}",
            format_duration(app.player.position()),
            format_duration(app.player.duration())
        );
        let width = widgets::measure(ui, &pos, &theme::mono(10.0));
        let origin = pos2(rect.right() - 420.0 - width - 12.0, rect.top());
        if origin.x > left_limit + 100.0 {
            widgets::text(
                ui.painter(),
                ui,
                Rect::from_min_max(origin, pos2(origin.x + width, rect.bottom())),
                &pos,
                theme::mono(10.0),
                muted,
                Align2::LEFT_CENTER,
            );
        }
    }
}

fn snapshot_bytes(snapshot: &crate::sync::SyncSnapshot) -> f32 {
    if snapshot.total_bytes == 0 {
        0.0
    } else {
        snapshot.done_bytes as f32 / snapshot.total_bytes as f32 * 100.0
    }
}
