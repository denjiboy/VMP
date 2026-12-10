//! Task pages shown by the command-bar tabs: Rip, Burn, Sync and Stream.

use egui::{
    Align2, Id, Painter, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::types::{Dialog, MediaKind, ToastKind};
use crate::ui::actions::Action;
use crate::ui::{area, row_area, with_alpha};
use crate::util::{format_count, format_long_duration, format_size};
use crate::widgets;

pub fn show_rip(app: &mut VmpApp, ui: &mut Ui, body: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let content = page_header(
        app,
        ui,
        body,
        Icon::Disc,
        "RIP",
        "Rip an audio CD",
        "Copy the tracks from a CD into your library, with tags and artwork.",
    );

    let left = Rect::from_min_size(
        content.min,
        vec2(content.width() * 0.58 - 8.0, content.height()),
    );
    let right = Rect::from_min_max(
        pos2(left.right() + 16.0, content.top()),
        content.right_bottom(),
    );

    let body_left = paint_card(&ui.painter().clone(), ui, left, &p, "Disc drive", Icon::Disc);
    let drive_present = std::path::Path::new("/dev/cdrom").exists();
    icons::paint(
        ui.painter(),
        Rect::from_center_size(
            pos2(body_left.center().x, body_left.top() + 72.0),
            vec2(58.0, 58.0),
        ),
        Icon::Disc,
        with_alpha(p.text_faint, 0.6),
        1.6,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_center_size(
            pos2(body_left.center().x, body_left.top() + 128.0),
            vec2(body_left.width() - 40.0, 24.0),
        ),
        if drive_present {
            "Audio CD detected"
        } else {
            "No audio CD detected"
        },
        theme::bold(15.0),
        if drive_present { p.success } else { p.text },
        Align2::CENTER_CENTER,
    );
    widgets::text_wrapped(
        ui.painter(),
        ui,
        Rect::from_center_size(
            pos2(body_left.center().x, body_left.top() + 152.0),
            vec2(body_left.width() - 50.0, 36.0),
        ),
        if drive_present {
            "CD ripping is not enabled in this build yet. The disc can still be played from the library once mounted."
        } else {
            "Insert an audio CD, or add music files from disk to build your library. Optical drives are detected automatically on Linux."
        },
        theme::regular(11.0),
        p.text_muted,
        Align2::CENTER_CENTER,
    );

    let buttons = Rect::from_center_size(
        pos2(body_left.center().x, body_left.bottom() - 30.0),
        vec2(300.0, 32.0),
    );
    let mut row = row_area(ui, buttons);
    row.spacing_mut().item_spacing.x = 8.0;
    if widgets::secondary_button(&mut row, "Add music files", Some(Icon::Plus), &p).clicked() {
        app.request_add_files();
    }
    if widgets::accent_button(&mut row, "Open library", Some(Icon::Library), &p).clicked() {
        actions.push(Action::SetSection(crate::types::Section::Library));
    }

    let body_right = paint_card(&ui.painter().clone(), ui, right, &p, "Rip settings", Icon::Equalizer);
    let mut y = body_right.top() + 4.0;
    for (label, value) in [
        ("Format", "FLAC (lossless)"),
        ("Quality", "Automatic"),
        ("Destination", "Music library folder"),
        ("Tag source", "Embedded metadata"),
        ("Artwork", "Save alongside file"),
    ] {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left(), y),
                pos2(body_right.left() + 98.0, y + 30.0),
            ),
            label,
            theme::regular(11.0),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left() + 100.0, y),
                pos2(body_right.right(), y + 30.0),
            ),
            value,
            theme::bold(11.0),
            p.text,
            Align2::LEFT_CENTER,
        );
        y += 30.0;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(body_right.left(), y - 1.0),
                pos2(body_right.right(), y),
            ),
            0,
            with_alpha(p.border, 0.55),
        );
    }

    let note = Rect::from_min_max(
        pos2(body_right.left(), body_right.bottom() - 76.0),
        body_right.right_bottom(),
    );
    ui.painter().rect_filled(note, widgets::cr(5.0), p.accent_softer);
    widgets::text_wrapped(
        ui.painter(),
        ui,
        note.shrink2(vec2(10.0, 8.0)),
        "Ripping and encoder integration are planned for a later release. The UI and library pipeline are already prepared for them.",
        theme::regular(10.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );
}

pub fn show_burn(app: &mut VmpApp, ui: &mut Ui, body: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let content = page_header(
        app,
        ui,
        body,
        Icon::Disc,
        "BURN",
        "Burn a disc",
        "Assemble a burn list from your library, then write it to a CD or DVD.",
    );

    let left = Rect::from_min_size(
        content.min,
        vec2(content.width() * 0.64 - 8.0, content.height()),
    );
    let right = Rect::from_min_max(
        pos2(left.right() + 16.0, content.top()),
        content.right_bottom(),
    );

    // A stable snapshot of the burn list before interactive widgets.
    let rows: Vec<(u64, String, String, u64)> = app
        .ui
        .burn_ids
        .iter()
        .filter_map(|id| {
            app.library.track(*id).map(|track| {
                (
                    *id,
                    track.display_title().to_string(),
                    track.display_artist().to_string(),
                    track.size,
                )
            })
        })
        .collect();
    let total_bytes: u64 = rows.iter().map(|row| row.3).sum();
    let total_seconds: f64 = app
        .ui
        .burn_ids
        .iter()
        .filter_map(|id| app.library.track(*id))
        .map(|track| track.duration)
        .sum();
    let queue_ids = app.player.queue.clone();
    let selection_ids: Vec<u64> = app.ui.selection.iter().copied().collect();

    let card = paint_card(
        &ui.painter().clone(),
        ui,
        left,
        &p,
        &format!("Burn list · {}", format_count(rows.len(), "item", "items")),
        Icon::Disc,
    );
    let mut header_actions = row_area(
        ui,
        Rect::from_min_max(pos2(card.right() - 218.0, card.top() - 36.0), card.right_top()),
    );
    header_actions.spacing_mut().item_spacing.x = 6.0;
    let add_queue = widgets::secondary_button(
        &mut header_actions,
        "Use queue",
        Some(Icon::Playlist),
        &p,
    )
    .clicked();
    let add_selection = !selection_ids.is_empty()
        && widgets::secondary_button(&mut header_actions, "Use selection", Some(Icon::Check), &p)
            .clicked();
    let clear = !rows.is_empty()
        && widgets::secondary_button(&mut header_actions, "Clear", Some(Icon::Trash), &p).clicked();
    if add_queue {
        for id in &queue_ids {
            if !app.ui.burn_ids.contains(id) {
                app.ui.burn_ids.push(*id);
            }
        }
        if queue_ids.is_empty() {
            actions.push(Action::Toast("The playback queue is empty.".into(), ToastKind::Info));
        }
    }
    if add_selection {
        for id in selection_ids {
            if !app.ui.burn_ids.contains(&id) {
                app.ui.burn_ids.push(id);
            }
        }
    }
    if clear {
        app.ui.burn_ids.clear();
    }

    if rows.is_empty() {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(
                pos2(card.center().x, card.center().y - 36.0),
                vec2(54.0, 54.0),
            ),
            Icon::Disc,
            with_alpha(p.text_faint, 0.55),
            1.5,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_center_size(
                pos2(card.center().x, card.center().y + 4.0),
                vec2(card.width() - 40.0, 22.0),
            ),
            "The burn list is empty",
            theme::bold(15.0),
            p.text,
            Align2::CENTER_CENTER,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_center_size(
                pos2(card.center().x, card.center().y + 28.0),
                vec2(card.width() - 60.0, 20.0),
            ),
            "Use the buttons above to pull in the queue or your current selection.",
            theme::regular(10.5),
            p.text_muted,
            Align2::CENTER_CENTER,
        );
    } else {
        let list_rect = Rect::from_min_max(card.min, pos2(card.right(), card.bottom() - 58.0));
        let mut list = area(ui, list_rect);
        let mut remove: Vec<u64> = Vec::new();
        egui::ScrollArea::vertical()
            .id_salt("vmp-burn-scroll")
            .auto_shrink([false, false])
            .show(&mut list, |ui| {
                ui.set_width(list_rect.width());
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for (index, (id, title, artist, size)) in rows.iter().enumerate() {
                    let (row_rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                    if index % 2 == 1 {
                        ui.painter().rect_filled(row_rect, 0, p.table_stripe);
                    }
                    if response.hovered() {
                        ui.painter().rect_filled(row_rect, 0, with_alpha(p.hover, 0.6));
                    }
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(
                            pos2(row_rect.left() + 8.0, row_rect.top()),
                            pos2(row_rect.right() - 100.0, row_rect.bottom()),
                        ),
                        title,
                        theme::regular(11.5),
                        p.text,
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(
                            pos2(row_rect.left() + 170.0, row_rect.top()),
                            pos2(row_rect.right() - 100.0, row_rect.bottom()),
                        ),
                        artist,
                        theme::regular(10.5),
                        p.text_muted,
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(
                            pos2(row_rect.right() - 92.0, row_rect.top()),
                            pos2(row_rect.right() - 32.0, row_rect.bottom()),
                        ),
                        &format_size(*size),
                        theme::mono(9.5),
                        p.text_faint,
                        Align2::RIGHT_CENTER,
                    );
                    let remove_rect = Rect::from_center_size(
                        pos2(row_rect.right() - 15.0, row_rect.center().y),
                        vec2(22.0, 22.0),
                    );
                    let remove_resp =
                        ui.interact(remove_rect, Id::unique(("vmp-burn-remove", *id)), Sense::click());
                    icons::paint(
                        ui.painter(),
                        remove_rect.shrink(5.0),
                        Icon::Close,
                        if remove_resp.hovered() { p.danger } else { p.text_faint },
                        1.2,
                    );
                    if remove_resp.clicked() {
                        remove.push(*id);
                    }
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            pos2(row_rect.left() + 8.0, row_rect.bottom() - 1.0),
                            pos2(row_rect.right() - 8.0, row_rect.bottom()),
                        ),
                        0,
                        with_alpha(p.border, 0.5),
                    );
                }
            });
        app.ui.burn_ids.retain(|id| !remove.contains(id));
    }

    let footer = Rect::from_min_max(
        pos2(card.left(), card.bottom() - 54.0),
        card.right_bottom(),
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(footer.left(), footer.top()),
            pos2(footer.right() - 130.0, footer.top() + 22.0),
        ),
        &format!(
            "{} · {}",
            format_size(total_bytes),
            format_long_duration(total_seconds)
        ),
        theme::regular(10.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );
    let capacity = 700.0 * 1024.0 * 1024.0;
    let fraction = (total_bytes as f32 / capacity).clamp(0.0, 1.0);
    let bar_rect = Rect::from_min_max(
        pos2(footer.left(), footer.top() + 26.0),
        pos2(footer.right() - 130.0, footer.top() + 34.0),
    );
    ui.painter()
        .rect_filled(bar_rect, widgets::cr(4.0), p.panel_alt);
    ui.painter().rect_filled(
        Rect::from_min_max(
            bar_rect.left_top(),
            pos2(bar_rect.left() + bar_rect.width() * fraction, bar_rect.bottom()),
        ),
        widgets::cr(4.0),
        if fraction >= 1.0 { p.warning } else { p.accent },
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(footer.right() - 126.0, footer.top()),
            footer.right_bottom(),
        ),
        if fraction >= 1.0 {
            "Needs a DVD"
        } else {
            "Fits on a CD"
        },
        theme::bold(10.5),
        if fraction >= 1.0 { p.warning } else { p.success },
        Align2::RIGHT_CENTER,
    );
    let burn_rect = Rect::from_min_max(
        pos2(footer.right() - 118.0, footer.bottom() - 30.0),
        footer.right_bottom(),
    );
    let mut burn_row = row_area(ui, burn_rect);
    if widgets::accent_button(&mut burn_row, "Burn", Some(Icon::Disc), &p).clicked() {
        if rows.is_empty() {
            actions.push(Action::Toast("Add something to the burn list first.".into(), ToastKind::Info));
        } else {
            actions.push(Action::Toast(
                "Optical disc burning is not available in this build.".into(),
                ToastKind::Info,
            ));
        }
    }

    let body_right = paint_card(&ui.painter().clone(), ui, right, &p, "Disc settings", Icon::Gear);
    let mut y = body_right.top() + 4.0;
    for (label, value) in [
        ("Disc type", "Audio CD"),
        ("Drive", "No optical drive"),
        ("Write speed", "Maximum"),
        ("Verify after burn", "On"),
    ] {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left(), y),
                pos2(body_right.left() + 110.0, y + 30.0),
            ),
            label,
            theme::regular(11.0),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left() + 112.0, y),
                pos2(body_right.right(), y + 30.0),
            ),
            value,
            theme::bold(11.0),
            p.text,
            Align2::LEFT_CENTER,
        );
        y += 30.0;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(body_right.left(), y - 1.0),
                pos2(body_right.right(), y),
            ),
            0,
            with_alpha(p.border, 0.55),
        );
    }
    let note = Rect::from_min_max(
        pos2(body_right.left(), body_right.bottom() - 90.0),
        body_right.right_bottom(),
    );
    ui.painter()
        .rect_filled(note, widgets::cr(5.0), with_alpha(p.warning, 0.12));
    widgets::text_wrapped(
        ui.painter(),
        ui,
        note.shrink2(vec2(10.0, 8.0)),
        "Disc writing is staged for a future release. The burn list, capacity checks and settings UI are fully functional.",
        theme::regular(10.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );
}

pub fn show_sync(app: &mut VmpApp, ui: &mut Ui, body: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let content = page_header(
        app,
        ui,
        body,
        Icon::Sync,
        "SYNC",
        "Sync to a device",
        "Copy music and videos to a USB stick, SD card or phone mounted as storage.",
    );

    let left = Rect::from_min_size(
        content.min,
        vec2(content.width() * 0.58 - 8.0, content.height()),
    );
    let right = Rect::from_min_max(
        pos2(left.right() + 16.0, content.top()),
        content.right_bottom(),
    );

    let destination = app.config.sync_destination.clone();
    let snapshot = app.sync.as_ref().map(|job| job.snapshot());
    let running = snapshot.as_ref().map(|s| !s.finished).unwrap_or(false);

    let body_left = paint_card(
        &ui.painter().clone(),
        ui,
        left,
        &p,
        "Sync destination",
        Icon::Folder,
    );
    icons::paint(
        ui.painter(),
        Rect::from_center_size(
            pos2(body_left.left() + 34.0, body_left.top() + 44.0),
            vec2(44.0, 44.0),
        ),
        Icon::Folder,
        if destination.is_some() { p.accent } else { p.text_faint },
        1.6,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(body_left.left() + 66.0, body_left.top() + 26.0),
            pos2(body_left.right(), body_left.top() + 46.0),
        ),
        destination
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("No device selected"),
        theme::bold(16.0),
        if destination.is_some() { p.text } else { p.text_muted },
        Align2::LEFT_CENTER,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(body_left.left() + 66.0, body_left.top() + 46.0),
            pos2(body_left.right(), body_left.top() + 66.0),
        ),
        &destination
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "Choose a mounted folder to enable sync.".into()),
        theme::mono(9.5),
        p.text_faint,
        Align2::LEFT_CENTER,
    );

    if let Some(snapshot) = &snapshot {
        if !snapshot.finished {
            let progress_rect = Rect::from_min_max(
                pos2(body_left.left(), body_left.top() + 84.0),
                pos2(body_left.right(), body_left.top() + 90.0),
            );
            ui.painter()
                .rect_filled(progress_rect, widgets::cr(3.0), p.panel_alt);
            let fraction = if snapshot.total_bytes > 0 {
                snapshot.done_bytes as f32 / snapshot.total_bytes as f32
            } else {
                snapshot.done_files as f32 / snapshot.total_files.max(1) as f32
            };
            ui.painter().rect_filled(
                Rect::from_min_max(
                    progress_rect.left_top(),
                    pos2(
                        progress_rect.left() + progress_rect.width() * fraction.clamp(0.0, 1.0),
                        progress_rect.bottom(),
                    ),
                ),
                widgets::cr(3.0),
                p.accent,
            );
            widgets::text(
                ui.painter(),
                ui,
                Rect::from_min_max(
                    pos2(body_left.left(), body_left.top() + 96.0),
                    pos2(body_left.right(), body_left.top() + 116.0),
                ),
                &format!(
                    "{} of {} files · {}",
                    snapshot.done_files,
                    snapshot.total_files,
                    snapshot.current
                ),
                theme::regular(10.5),
                p.text_muted,
                Align2::LEFT_CENTER,
            );
        }
    }

    let buttons = Rect::from_min_max(
        pos2(body_left.left(), body_left.bottom() - 44.0),
        body_left.right_bottom(),
    );
    let mut row = row_area(ui, buttons);
    row.spacing_mut().item_spacing.x = 8.0;
    if widgets::secondary_button(
        &mut row,
        if destination.is_some() {
            "Change folder"
        } else {
            "Choose folder"
        },
        Some(Icon::Folder),
        &p,
    )
    .clicked()
    {
        actions.push(Action::ChooseSyncDestination);
    }
    if running {
        if widgets::secondary_button(&mut row, "Cancel sync", Some(Icon::Close), &p).clicked() {
            actions.push(Action::CancelSync);
        }
    } else if widgets::accent_button(&mut row, "Sync now", Some(Icon::Sync), &p).clicked() {
        let ids: Vec<u64> = if !app.ui.selection.is_empty() {
            app.ui.selection.iter().copied().collect()
        } else {
            app.player.queue.clone()
        };
        actions.push(Action::StartSync(ids));
    }

    let body_right = paint_card(&ui.painter().clone(), ui, right, &p, "Sync summary", Icon::List);
    let selection_count = app.ui.selection.len();
    let queue_count = app.player.queue.len();
    let all_music = app
        .library
        .tracks()
        .iter()
        .filter(|track| track.kind == MediaKind::Audio)
        .count();
    let mut y = body_right.top() + 4.0;
    for (label, value) in [
        ("Selected items", selection_count.to_string()),
        ("Queue items", queue_count.to_string()),
        ("Music in library", all_music.to_string()),
    ] {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left(), y),
                pos2(body_right.left() + 140.0, y + 30.0),
            ),
            label,
            theme::regular(11.0),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left() + 142.0, y),
                pos2(body_right.right(), y + 30.0),
            ),
            &value,
            theme::bold(12.0),
            p.text,
            Align2::RIGHT_CENTER,
        );
        y += 30.0;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(body_right.left(), y - 1.0),
                pos2(body_right.right(), y),
            ),
            0,
            with_alpha(p.border, 0.55),
        );
    }

    let actions_rect = Rect::from_min_max(
        pos2(body_right.left(), body_right.top() + 106.0),
        pos2(body_right.right(), body_right.bottom() - 70.0),
    );
    let mut action_rows = area(ui, actions_rect);
    action_rows.spacing_mut().item_spacing.y = 7.0;
    if widgets::secondary_button(&mut action_rows, "Sync selection", Some(Icon::Check), &p)
        .clicked()
    {
        let ids: Vec<u64> = app.ui.selection.iter().copied().collect();
        actions.push(Action::StartSync(ids));
    }
    if widgets::secondary_button(&mut action_rows, "Sync queue", Some(Icon::Playlist), &p)
        .clicked()
    {
        actions.push(Action::StartSync(app.player.queue.clone()));
    }
    if widgets::secondary_button(&mut action_rows, "Sync all music", Some(Icon::MusicNote), &p)
        .clicked()
    {
        let ids: Vec<u64> = app
            .library
            .tracks()
            .iter()
            .filter(|track| track.kind == MediaKind::Audio)
            .map(|track| track.id)
            .collect();
        actions.push(Action::StartSync(ids));
    }

    widgets::text_wrapped(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(body_right.left(), body_right.bottom() - 62.0),
            pos2(body_right.right(), body_right.bottom() - 6.0),
        ),
        "Files are copied into Artist / Album folders. Existing files with the same name and size are skipped, so repeat syncs are fast.",
        theme::regular(10.0),
        p.text_faint,
        Align2::LEFT_CENTER,
    );
}

pub fn show_stream(app: &mut VmpApp, ui: &mut Ui, body: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let content = page_header(
        app,
        ui,
        body,
        Icon::Broadcast,
        "STREAM",
        "Share over your network",
        "Open your library in any browser on the same Wi-Fi network, with no cloud account.",
    );

    let left = Rect::from_min_size(
        content.min,
        vec2(content.width() * 0.60 - 8.0, content.height() * 0.60),
    );
    let right = Rect::from_min_max(
        pos2(left.right() + 16.0, content.top()),
        pos2(content.right(), left.bottom()),
    );
    let info = Rect::from_min_max(
        pos2(content.left(), left.bottom() + 16.0),
        content.right_bottom(),
    );

    let sharing = app.share.as_ref().map(|server| {
        (
            server.url.clone(),
            server.track_count,
            server.request_count(),
            server.uptime_secs(),
        )
    });

    let body_left = paint_card(
        &ui.painter().clone(),
        ui,
        left,
        &p,
        "Media sharing",
        Icon::Broadcast,
    );
    let online = sharing.is_some();
    let status_rect = Rect::from_min_max(
        pos2(body_left.left(), body_left.top() + 6.0),
        pos2(body_left.left() + 160.0, body_left.top() + 30.0),
    );
    ui.painter().circle_filled(
        pos2(status_rect.left() + 5.0, status_rect.center().y),
        4.5,
        if online { p.success } else { p.text_faint },
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(status_rect.left() + 16.0, status_rect.top()),
            status_rect.right_bottom(),
        ),
        if online { "ONLINE" } else { "OFFLINE" },
        theme::bold(10.0),
        if online { p.success } else { p.text_muted },
        Align2::LEFT_CENTER,
    );

    if let Some((url, ..)) = &sharing {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_left.left(), body_left.top() + 40.0),
                pos2(body_left.right(), body_left.top() + 64.0),
            ),
            url,
            theme::mono(16.0),
            p.accent,
            Align2::LEFT_CENTER,
        );
        let buttons = Rect::from_min_max(
            pos2(body_left.left(), body_left.top() + 68.0),
            pos2(body_left.right(), body_left.top() + 104.0),
        );
        let mut row = row_area(ui, buttons);
        row.spacing_mut().item_spacing.x = 8.0;
        if widgets::secondary_button(&mut row, "Copy link", Some(Icon::Link), &p).clicked() {
            actions.push(Action::CopyText(url.clone()));
        }
        if widgets::secondary_button(&mut row, "Open in browser", Some(Icon::External), &p)
            .clicked()
        {
            actions.push(Action::OpenUrl(url.clone()));
        }
        if widgets::secondary_button(&mut row, "Stop sharing", Some(Icon::Close), &p).clicked() {
            actions.push(Action::StopShare);
        }
    } else {
        widgets::text_wrapped(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_left.left(), body_left.top() + 38.0),
                pos2(body_left.right(), body_left.top() + 98.0),
            ),
            "Start the built-in web server to browse and stream this library from a phone, tablet or another computer. Playback uses HTML5 and supports seeking.",
            theme::regular(11.5),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
        let buttons = Rect::from_min_max(
            pos2(body_left.left(), body_left.bottom() - 46.0),
            body_left.right_bottom(),
        );
        let mut row = row_area(ui, buttons);
        row.spacing_mut().item_spacing.x = 8.0;
        if widgets::accent_button(&mut row, "Start sharing", Some(Icon::Broadcast), &p).clicked() {
            actions.push(Action::StartShare);
        }
        if widgets::secondary_button(&mut row, "Sharing settings", Some(Icon::Gear), &p)
            .clicked()
        {
            actions.push(Action::OpenDialog(Dialog::MediaSharing));
        }
    }

    let body_right = paint_card(&ui.painter().clone(), ui, right, &p, "Server status", Icon::Sync);
    let (tracks, requests, uptime) = sharing
        .as_ref()
        .map(|(_, tracks, requests, uptime)| (*tracks, *requests, *uptime))
        .unwrap_or((0, 0, 0));
    let mut y = body_right.top() + 4.0;
    for (label, value) in [
        ("Shared items", tracks.to_string()),
        ("Requests", requests.to_string()),
        ("Uptime", format_long_duration(uptime as f64)),
        ("Port", app.config.sharing.port.to_string()),
    ] {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left(), y),
                pos2(body_right.left() + 112.0, y + 30.0),
            ),
            label,
            theme::regular(11.0),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left() + 114.0, y),
                pos2(body_right.right(), y + 30.0),
            ),
            &value,
            theme::bold(11.5),
            p.text,
            Align2::RIGHT_CENTER,
        );
        y += 30.0;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(body_right.left(), y - 1.0),
                pos2(body_right.right(), y),
            ),
            0,
            with_alpha(p.border, 0.55),
        );
    }
    if online {
        widgets::text_wrapped(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(body_right.left(), body_right.bottom() - 62.0),
                pos2(body_right.right(), body_right.bottom() - 6.0),
            ),
            "Keep VMP running while other devices stream. Sharing stops automatically when VMP exits.",
            theme::regular(10.0),
            p.text_faint,
            Align2::LEFT_CENTER,
        );
    }

    let body_info = paint_card(&ui.painter().clone(), ui, info, &p, "How sharing works", Icon::Info);
    let columns = [
        (
            Icon::Home,
            "Same network",
            "Devices on the same router can open the address in any modern browser.",
        ),
        (
            Icon::PlayCircle,
            "Seek anywhere",
            "The server supports HTTP range requests, so audio and video seek correctly.",
        ),
        (
            Icon::Link,
            "Nothing uploaded",
            "Files are streamed directly from this computer. No account or cloud service is involved.",
        ),
    ];
    let column_w = body_info.width() / 3.0;
    for (index, (icon, title, text)) in columns.iter().enumerate() {
        let x = body_info.left() + index as f32 * column_w;
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(x + 22.0, body_info.top() + 22.0), vec2(20.0, 20.0)),
            *icon,
            p.accent,
            1.4,
        );
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(x + 38.0, body_info.top() + 8.0),
                pos2(x + column_w - 18.0, body_info.top() + 36.0),
            ),
            title,
            theme::bold(11.5),
            p.text,
            Align2::LEFT_CENTER,
        );
        widgets::text_wrapped(
            ui.painter(),
            ui,
            Rect::from_min_max(
                pos2(x + 22.0, body_info.top() + 42.0),
                pos2(x + column_w - 18.0, body_info.bottom()),
            ),
            text,
            theme::regular(10.0),
            p.text_muted,
            Align2::LEFT_TOP,
        );
    }
}

/// Paints the shared page header and returns the content rectangle below it.
fn page_header(
    app: &VmpApp,
    ui: &mut Ui,
    rect: Rect,
    icon: Icon,
    eyebrow: &str,
    title: &str,
    subtitle: &str,
) -> Rect {
    let p = app.palette();
    ui.painter().rect_filled(rect, 0, p.content_bg);
    theme::vertical_gradient(
        ui.painter(),
        Rect::from_min_size(rect.min, vec2(rect.width(), 116.0)),
        p.content_bg,
        theme::mix(p.content_bg, p.panel_alt, 0.7),
    );
    ui.painter().rect_filled(
        Rect::from_min_max(
            pos2(rect.left(), rect.top() + 115.0),
            pos2(rect.right(), rect.top() + 116.0),
        ),
        0,
        p.border,
    );
    let icon_rect = Rect::from_min_size(
        pos2(rect.left() + 24.0, rect.top() + 26.0),
        vec2(52.0, 52.0),
    );
    ui.painter()
        .rect_filled(icon_rect, widgets::cr(10.0), p.accent_softer);
    ui.painter().rect_stroke(
        icon_rect,
        widgets::cr(10.0),
        Stroke::new(1.0, with_alpha(p.accent, 0.35)),
        StrokeKind::Inside,
    );
    icons::paint(
        ui.painter(),
        icon_rect.shrink(14.0),
        icon,
        p.accent,
        1.6,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(icon_rect.right() + 16.0, rect.top() + 24.0),
            pos2(rect.right() - 24.0, rect.top() + 42.0),
        ),
        eyebrow,
        theme::bold(9.5),
        p.text_faint,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(icon_rect.right() + 16.0, rect.top() + 40.0),
            pos2(rect.right() - 24.0, rect.top() + 70.0),
        ),
        title,
        theme::bold(25.0),
        p.text,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(icon_rect.right() + 16.0, rect.top() + 69.0),
            pos2(rect.right() - 24.0, rect.top() + 90.0),
        ),
        subtitle,
        theme::regular(11.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );

    Rect::from_min_max(
        pos2(rect.left() + 24.0, rect.top() + 132.0),
        pos2(rect.right() - 24.0, rect.bottom() - 18.0),
    )
}

fn paint_card(
    painter: &Painter,
    ui: &Ui,
    rect: Rect,
    p: &Palette,
    title: &str,
    icon: Icon,
) -> Rect {
    painter.rect_filled(rect, widgets::cr(8.0), p.card);
    painter.rect_stroke(
        rect,
        widgets::cr(8.0),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    icons::paint(
        painter,
        Rect::from_center_size(
            pos2(rect.left() + 20.0, rect.top() + 22.0),
            vec2(14.0, 14.0),
        ),
        icon,
        p.text_faint,
        1.3,
    );
    widgets::text(
        painter,
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 34.0, rect.top() + 8.0),
            pos2(rect.right() - 16.0, rect.top() + 38.0),
        ),
        title,
        theme::bold(11.5),
        p.text,
        Align2::LEFT_CENTER,
    );
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.left(), rect.top() + 44.0),
            pos2(rect.right(), rect.top() + 45.0),
        ),
        0,
        p.border,
    );
    Rect::from_min_max(
        pos2(rect.left() + 18.0, rect.top() + 56.0),
        pos2(rect.right() - 18.0, rect.bottom() - 16.0),
    )
}
