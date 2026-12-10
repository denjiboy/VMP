//! Queue / up-next pane, reused in the library and the Now Playing page.

use egui::{Align2, Color32, CursorIcon, Id, Rect, Sense, Ui, pos2, vec2};

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::ui::actions::Action;
use crate::ui::{area, with_alpha};
use crate::util::format_duration;
use crate::widgets;

struct QueueRow {
    id: u64,
    title: String,
    artist: String,
    duration: f64,
    art: Option<std::path::PathBuf>,
}

pub fn show_pane(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>, dark: bool) {
    let p = app.palette();
    let rect = ui.max_rect();
    if rect.width() < 40.0 || rect.height() < 40.0 {
        return;
    }
    let mut pane = area(ui, rect);
    let bg = if dark { p.np_panel } else { p.panel };
    pane.painter().rect_filled(rect, 0, bg);
    if dark {
        pane.painter().rect_filled(
            Rect::from_min_max(rect.left_top(), pos2(rect.left() + 1.0, rect.bottom())),
            0,
            p.np_border,
        );
    } else {
        pane.painter().rect_filled(
            Rect::from_min_max(rect.left_top(), pos2(rect.left() + 1.0, rect.bottom())),
            0,
            p.border,
        );
    }

    let fg = if dark { p.np_text } else { p.text };
    let muted = if dark { p.np_muted } else { p.text_muted };
    let border = if dark { p.np_border } else { p.border };
    let stripe = if dark {
        with_alpha(Color32::WHITE, 0.035)
    } else {
        p.table_stripe
    };

    let queue = app.player.queue.clone();
    let current = app.player.current_id();
    let rows: Vec<QueueRow> = queue
        .iter()
        .filter_map(|id| {
            let track = app.library.track(*id)?;
            Some(QueueRow {
                id: *id,
                title: track.display_title().to_string(),
                artist: track.display_artist().to_string(),
                duration: track.duration,
                art: track.art.clone(),
            })
        })
        .collect();
    let total: f64 = rows.iter().map(|row| row.duration).sum();

    // Header.
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), 40.0));
    pane.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), header.bottom() - 1.0), pos2(rect.right(), header.bottom())),
        0,
        border,
    );
    widgets::text(
        pane.painter(),
        &pane,
        Rect::from_min_max(
            pos2(header.left() + 13.0, header.top()),
            pos2(header.right() - 40.0, header.bottom()),
        ),
        if dark { "PLAYING NEXT" } else { "UP NEXT" },
        theme::bold(9.5),
        muted,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        pane.painter(),
        &pane,
        Rect::from_min_max(
            pos2(header.left() + 13.0, header.top() + 12.0),
            pos2(header.right() - 40.0, header.bottom()),
        ),
        &format!(
            "{} · {}",
            crate::util::format_count(rows.len(), "track", "tracks"),
            format_duration(total)
        ),
        theme::regular(10.5),
        if dark { p.np_text } else { p.text },
        Align2::LEFT_BOTTOM,
    );
    let close = Rect::from_center_size(pos2(header.right() - 20.0, header.center().y), vec2(24.0, 24.0));
    let close_resp = pane.interact(close, Id::unique("vmp-queue-close"), Sense::click());
    let close_tint = if close_resp.hovered() { fg } else { muted };
    icons::paint(pane.painter(), close.shrink(6.0), Icon::Close, close_tint, 1.3);
    if close_resp.clicked() {
        actions.push(Action::TogglePlaylistPane);
    }

    // Footer.
    let footer = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - 38.0),
        rect.right_bottom(),
    );
    pane.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), footer.top()), pos2(rect.right(), footer.top() + 1.0)),
        0,
        border,
    );
    let clear = Rect::from_min_max(
        pos2(footer.left() + 12.0, footer.top()),
        pos2(footer.right() - 10.0, footer.bottom()),
    );
    let clear_resp = pane.interact(clear, Id::unique("vmp-queue-clear"), Sense::click());
    widgets::text(
        pane.painter(),
        &pane,
        clear,
        if clear_resp.hovered() { "Clear queue" } else { "Playback order" },
        theme::regular(10.5),
        if clear_resp.hovered() { fg } else { muted },
        Align2::LEFT_CENTER,
    );
    if clear_resp.clicked() && !rows.is_empty() {
        actions.push(Action::ClearQueue);
    }

    if rows.is_empty() {
        icons::paint(
            pane.painter(),
            Rect::from_center_size(
                pos2(rect.center().x, rect.center().y - 30.0),
                vec2(38.0, 38.0),
            ),
            Icon::Playlist,
            with_alpha(muted, 0.5),
            1.5,
        );
        widgets::text(
            pane.painter(),
            &pane,
            Rect::from_center_size(pos2(rect.center().x, rect.center().y + 12.0), vec2(rect.width() - 40.0, 20.0)),
            "The queue is empty",
            theme::bold(12.0),
            fg,
            Align2::CENTER_CENTER,
        );
        widgets::text(
            pane.painter(),
            &pane,
            Rect::from_center_size(pos2(rect.center().x, rect.center().y + 32.0), vec2(rect.width() - 30.0, 20.0)),
            "Double-click a song, or use Add to queue.",
            theme::regular(10.5),
            muted,
            Align2::CENTER_CENTER,
        );
        return;
    }

    let list_rect = Rect::from_min_max(
        pos2(rect.left(), header.bottom()),
        pos2(rect.right(), footer.top()),
    );
    let mut list = area(&mut pane, list_rect);
    egui::ScrollArea::vertical()
        .id_salt("vmp-queue-scroll")
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            ui.set_width(list_rect.width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (index, row) in rows.iter().enumerate() {
                let width = ui.available_width();
                let (row_rect, row_resp) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click());
                let hover = ui.ctx().animate_bool(row_resp.id, row_resp.hovered());
                let is_current = current == Some(row.id);
                if is_current {
                    ui.painter().rect_filled(
                        row_rect,
                        0,
                        if dark { with_alpha(p.accent, 0.18) } else { p.accent_softer },
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_max(row_rect.left_top(), pos2(row_rect.left() + 2.0, row_rect.bottom())),
                        0,
                        p.accent,
                    );
                } else if index % 2 == 1 {
                    ui.painter().rect_filled(row_rect, 0, stripe);
                }
                if hover > 0.0 && !is_current {
                    ui.painter()
                        .rect_filled(row_rect, 0, with_alpha(if dark { p.np_text } else { p.hover }, hover * 0.07));
                }
                let art_rect = Rect::from_min_size(
                    pos2(row_rect.left() + 10.0, row_rect.top() + 7.0),
                    vec2(30.0, 30.0),
                );
                let texture = app.ui.art_handle(ui.ctx(), row.art.as_deref());
                widgets::paint_art(ui, art_rect, texture.as_ref(), row.id, 2.0, &p);
                let text_left = art_rect.right() + 9.0;
                let remove_rect = Rect::from_center_size(
                    pos2(row_rect.right() - 18.0, row_rect.center().y),
                    vec2(22.0, 22.0),
                );
                widgets::text(
                    ui.painter(),
                    ui,
                    Rect::from_min_max(
                        pos2(text_left, row_rect.top() + 4.0),
                        pos2(row_rect.right() - 48.0, row_rect.center().y + 2.0),
                    ),
                    &row.title,
                    if is_current { theme::bold(11.5) } else { theme::regular(11.5) },
                    if is_current { if dark { p.accent_hover } else { p.accent } } else { fg },
                    Align2::LEFT_CENTER,
                );
                widgets::text(
                    ui.painter(),
                    ui,
                    Rect::from_min_max(
                        pos2(text_left, row_rect.center().y + 1.0),
                        pos2(row_rect.right() - 48.0, row_rect.bottom() - 3.0),
                    ),
                    &row.artist,
                    theme::regular(10.0),
                    muted,
                    Align2::LEFT_CENTER,
                );
                widgets::text(
                    ui.painter(),
                    ui,
                    Rect::from_min_max(
                        pos2(row_rect.right() - 48.0, row_rect.top()),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    ),
                    &format_duration(row.duration),
                    theme::mono(9.5),
                    muted,
                    Align2::RIGHT_CENTER,
                );

                let pointer = row_resp.interact_pointer_pos();
                let over_remove = pointer
                    .map(|p| remove_rect.contains(p))
                    .unwrap_or(false);
                if hover > 0.5 && app.ui.hover_track == Some(row.id) {
                    // Keep the last hovered row for tooltips; nothing else needed.
                }
                if hover > 0.5 {
                    let remove_resp = ui.interact(
                        remove_rect,
                        Id::unique(("vmp-queue-remove", row.id)),
                        Sense::click(),
                    );
                    let color = if remove_resp.hovered() { p.danger } else { muted };
                    icons::paint(ui.painter(), remove_rect.shrink(5.0), Icon::Close, color, 1.3);
                    if remove_resp.clicked() {
                        actions.push(Action::RemoveFromQueue(row.id));
                    }
                    if remove_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                }

                if row_resp.clicked() && !over_remove {
                    actions.push(Action::Play(queue.clone(), index));
                }
                let row_id = row.id;
                row_resp.context_menu(|ui| {
                    ui.set_min_width(178.0);
                    if ui.button("Play now").clicked() {
                        actions.push(Action::Play(queue.clone(), index));
                        ui.close();
                    }
                    if ui.button("Play next").clicked() {
                        actions.push(Action::PlayNext(vec![row_id]));
                        ui.close();
                    }
                    if ui.button("Add to queue").clicked() {
                        actions.push(Action::Enqueue(vec![row_id]));
                        ui.close();
                    }
                    if ui.button("Track information").clicked() {
                        actions.push(Action::TrackInfo(row_id));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Remove from queue").clicked() {
                        actions.push(Action::RemoveFromQueue(row_id));
                        ui.close();
                    }
                    if ui.button("Show in library").clicked() {
                        actions.push(Action::PlayOne(row_id));
                        ui.close();
                    }
                });
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        pos2(row_rect.left() + 10.0, row_rect.bottom() - 1.0),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    ),
                    0,
                    with_alpha(border, 0.5),
                );
            }
        });
}
