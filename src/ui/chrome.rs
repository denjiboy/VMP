//! Window chrome: title bar with navigation and search, the task/command bar,
//! and invisible edge grips for resizing the borderless window.

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, PointerButton, Rect, Sense,
    Stroke, StrokeKind, TextEdit, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::types::{Dialog, MediaKind, Section, ToastKind, VisualizationKind};
use crate::ui::actions::Action;
use crate::ui::{area, row_area, with_alpha};
use crate::widgets;

pub fn top_bar(app: &mut VmpApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let mut bar = area(ui, rect);

    // Glass-style chrome.
    theme::vertical_gradient(bar.painter(), rect, p.chrome_top, p.chrome_bottom);
    bar.painter().rect_filled(
        Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.top() + 1.0)),
        0,
        with_alpha(Color32::WHITE, 0.65),
    );
    bar.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.right_bottom()),
        0,
        p.chrome_border,
    );
    // A soft sheen on the upper half.
    theme::vertical_gradient(
        bar.painter(),
        Rect::from_min_max(
            pos2(rect.left(), rect.top() + 1.0),
            pos2(rect.right(), rect.top() + rect.height() * 0.52),
        ),
        with_alpha(Color32::WHITE, 0.16),
        with_alpha(Color32::WHITE, 0.0),
    );

    let drag = bar.interact(rect, Id::unique("vmp-titlebar-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        actions.push(Action::StartDrag);
    }
    if drag.double_clicked() {
        actions.push(Action::ToggleMaximize);
    }

    // Logo.
    let logo = Rect::from_min_size(pos2(rect.left() + 11.0, rect.top() + 10.0), vec2(30.0, 30.0));
    let logo_resp = bar.interact(logo, Id::unique("vmp-logo"), Sense::click());
    let logo_gradient = if logo_resp.hovered() {
        (p.accent_hover, p.accent)
    } else {
        (p.accent, p.accent_pressed)
    };
    theme::vertical_gradient(bar.painter(), logo, logo_gradient.0, logo_gradient.1);
    bar.painter()
        .rect_stroke(logo, widgets::cr(7.0), Stroke::new(1.0, with_alpha(Color32::BLACK, 0.18)), StrokeKind::Inside);
    icons::paint(
        bar.painter(),
        Rect::from_center_size(logo.center(), vec2(17.0, 17.0)),
        Icon::Play,
        Color32::WHITE,
        1.7,
    );
    if logo_resp.clicked() {
        actions.push(Action::SetSection(Section::Library));
    }
    if logo_resp.hovered() {
        bar.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    // Back / forward.
    let mut nav = row_area(
        &mut bar,
        Rect::from_min_size(pos2(logo.right() + 10.0, rect.top() + 10.0), vec2(64.0, 30.0)),
    );
    nav.spacing_mut().item_spacing.x = 2.0;
    let back = widgets::icon_button(
        &mut nav,
        Icon::ArrowLeft,
        30.0,
        if app.can_go_back() { p.text_muted } else { p.text_faint },
        p.hover,
        false,
    );
    if back.clicked() && app.can_go_back() {
        app.go_back();
        app.mark_config_dirty();
    }
    let forward = widgets::icon_button(
        &mut nav,
        Icon::ArrowRight,
        30.0,
        if app.can_go_forward() { p.text_muted } else { p.text_faint },
        p.hover,
        false,
    );
    if forward.clicked() && app.can_go_forward() {
        app.go_forward();
        app.mark_config_dirty();
    }

    // Right-hand controls: search, settings, window buttons.
    const WINDOW_W: f32 = 126.0;
    let window_left = rect.right() - WINDOW_W - 4.0;
    let mut right = window_left - 8.0;
    let settings_rect = Rect::from_min_size(pos2(right - 32.0, rect.top() + 10.0), vec2(32.0, 30.0));
    right = settings_rect.left() - 8.0;
    let show_search = matches!(app.config.section, Section::Library);
    let search_width = if rect.width() < 1080.0 { 190.0 } else { 250.0 };
    let search_rect = if show_search {
        let r = Rect::from_min_size(pos2(right - search_width, rect.top() + 10.0), vec2(search_width, 30.0));
        right = r.left() - 12.0;
        Some(r)
    } else {
        None
    };

    // Breadcrumb.
    let crumb_left = nav.max_rect().right() + 12.0;
    let crumb_right = right - 4.0;
    paint_breadcrumb(app, &bar, Rect::from_min_max(pos2(crumb_left, rect.top()), pos2(crumb_right.max(crumb_left + 40.0), rect.bottom())));

    if let Some(search_rect) = search_rect {
        paint_search(app, &mut bar, search_rect, &p);
    }

    let mut gear = row_area(&mut bar, settings_rect);
    let gear_resp = widgets::icon_button(
        &mut gear,
        Icon::Gear,
        30.0,
        p.text_muted,
        p.hover,
        matches!(app.ui.dialog, Some(Dialog::Settings)),
    );
    if gear_resp.clicked() {
        actions.push(Action::OpenDialog(Dialog::Settings));
    }
    gear_resp.on_hover_text("Settings");

    let mut controls = row_area(
        &mut bar,
        Rect::from_min_size(pos2(window_left, rect.top() + 10.0), vec2(WINDOW_W, 30.0)),
    );
    controls.spacing_mut().item_spacing.x = 0.0;
    if widgets::window_button(&mut controls, Icon::Minimize, &p, false).clicked() {
        actions.push(Action::Minimize);
    }
    let maximized = bar
        .ctx()
        .input(|i| i.viewport().maximized.unwrap_or(false));
    if widgets::window_button(
        &mut controls,
        if maximized { Icon::Restore } else { Icon::Maximize },
        &p,
        false,
    )
    .clicked()
    {
        actions.push(Action::ToggleMaximize);
    }
    if widgets::window_button(&mut controls, Icon::Close, &p, true).clicked() {
        actions.push(Action::Quit);
    }
}

fn paint_breadcrumb(app: &VmpApp, ui: &Ui, rect: Rect) {
    let p = app.palette();
    let (bold, rest) = match app.config.section {
        Section::Library => {
            let mut rest = match app.config.library_view {
                crate::types::LibraryView::Songs => "All music".to_string(),
                crate::types::LibraryView::Albums => {
                    if let Some(key) = &app.ui.album {
                        app.library
                            .album(key)
                            .map(|a| a.title.clone())
                            .unwrap_or_else(|| "Albums".into())
                    } else {
                        "Albums".to_string()
                    }
                }
                crate::types::LibraryView::Artists => {
                    if let Some(key) = &app.ui.artist {
                        app.library
                            .artist(key)
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| "Artists".into())
                    } else {
                        "Artists".to_string()
                    }
                }
                crate::types::LibraryView::Genres => {
                    if let Some(key) = &app.ui.genre {
                        app.library
                            .genre(key)
                            .map(|g| g.name.clone())
                            .unwrap_or_else(|| "Genres".into())
                    } else {
                        "Genres".to_string()
                    }
                }
                crate::types::LibraryView::Videos => "All videos".to_string(),
                crate::types::LibraryView::Playlist(id) => app
                    .library
                    .playlist(id)
                    .map(|pl| pl.name.clone())
                    .unwrap_or_else(|| "Playlist".into()),
                crate::types::LibraryView::Folder => app
                    .ui
                    .folder
                    .as_ref()
                    .and_then(|f| f.file_name())
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "Folders".into()),
            };
            if !app.ui.search.trim().is_empty() {
                rest.push_str(&format!("  ·  “{}”", app.ui.search.trim()));
            }
            ("Library", rest)
        }
        Section::NowPlaying => (
            "Now Playing",
            app.player
                .current
                .as_ref()
                .map(|t| t.display_title().to_string())
                .unwrap_or_else(|| "Nothing playing".into()),
        ),
        Section::Rip => ("Rip", "Audio CD".into()),
        Section::Burn => ("Burn", "Disc burning".into()),
        Section::Sync => ("Sync", "Portable devices".into()),
        Section::Stream => ("Stream", "Media sharing".into()),
    };

    let font = theme::bold(13.0);
    let bold_w = widgets::measure(ui, bold, &font);
    let y = rect.center().y;
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(rect.left_top(), pos2(rect.left() + bold_w + 2.0, rect.bottom())),
        bold,
        font,
        p.text,
        Align2::LEFT_CENTER,
    );
    let x = rect.left() + bold_w + 10.0;
    if x < rect.right() - 20.0 {
        widgets::text(
            ui.painter(),
            ui,
            Rect::from_min_max(pos2(x, rect.top()), rect.right_bottom()),
            &format!("›  {rest}"),
            theme::regular(12.5),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
    }
    let _ = y;
}

fn paint_search(app: &mut VmpApp, ui: &mut Ui, rect: Rect, p: &Palette) {
    let focused = ui.memory(|m| m.has_focus(Id::unique("vmp-search")));
    let fill = if p.dark {
        theme::mix(p.panel_alt, p.content_bg, 0.35)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    };
    ui.painter().rect_filled(rect, widgets::cr(15.0), fill);
    ui.painter().rect_stroke(
        rect,
        widgets::cr(15.0),
        Stroke::new(1.0, if focused { p.accent } else { p.border_strong }),
        StrokeKind::Inside,
    );
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(14.0, 14.0)),
        Icon::Search,
        if focused { p.accent } else { p.text_faint },
        1.3,
    );
    let clear = !app.ui.search.is_empty();
    let text_rect = Rect::from_min_max(
        pos2(rect.left() + 29.0, rect.top() + 5.0),
        pos2(rect.right() - if clear { 26.0 } else { 9.0 }, rect.bottom() - 5.0),
    );
    let mut field = row_area(ui, text_rect);
    let response = field.add_sized(
        [text_rect.width(), 20.0],
        TextEdit::singleline(&mut app.ui.search)
            .id(Id::unique("vmp-search"))
            .hint_text("Search library")
            .font(theme::regular(12.5))
            .text_color(p.text)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(0, 1)),
    );
    if response.has_focus() {
        // Leave the caret colour to the theme.
    }
    if clear {
        let clear_rect = Rect::from_center_size(
            pos2(rect.right() - 15.0, rect.center().y),
            vec2(16.0, 16.0),
        );
        let resp = ui.interact(clear_rect, Id::unique("vmp-search-clear"), Sense::click());
        let tint = if resp.hovered() { p.text } else { p.text_faint };
        icons::paint(ui.painter(), clear_rect.shrink(3.0), Icon::Close, tint, 1.3);
        if resp.clicked() {
            app.ui.search.clear();
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
}

pub fn command_bar(app: &mut VmpApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) {
    let p = app.palette();
    let mut bar = area(ui, rect);
    let bg_top = if p.dark {
        theme::mix(p.panel, p.panel_alt, 0.4)
    } else {
        theme::mix(p.chrome_bottom, p.panel, 0.25)
    };
    theme::vertical_gradient(bar.painter(), rect, bg_top, p.panel);
    bar.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.right_bottom()),
        0,
        p.border,
    );

    let tabs: [(Section, Icon); 6] = [
        (Section::NowPlaying, Icon::PlayCircle),
        (Section::Library, Icon::Library),
        (Section::Rip, Icon::Disc),
        (Section::Burn, Icon::Disc),
        (Section::Sync, Icon::Sync),
        (Section::Stream, Icon::Broadcast),
    ];
    let mut tab_area = row_area(
        &mut bar,
        Rect::from_min_max(
            pos2(rect.left() + 8.0, rect.top() + 1.0),
            pos2((rect.right() - 430.0).max(rect.left() + 560.0), rect.bottom() - 1.0),
        ),
    );
    tab_area.spacing_mut().item_spacing.x = 1.0;
    for (section, icon) in tabs {
        if widgets::tab_button(
            &mut tab_area,
            icon,
            section.label(),
            &p,
            app.config.section == section,
        )
        .clicked()
        {
            actions.push(Action::SetSection(section));
        }
    }

    let mut right = bar.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2((rect.right() - 424.0).max(rect.left() + 540.0), rect.top() + 1.0),
                pos2(rect.right() - 10.0, rect.bottom() - 1.0),
            ))
            .layout(Layout::right_to_left(Align::Center)),
    );
    right.spacing_mut().item_spacing.x = 6.0;

    match app.config.section {
        Section::Library => {
            let compact = rect.width() < 1120.0;
            if !compact
                && widgets::secondary_button(&mut right, "Organize", Some(Icon::Folder), &p).clicked()
            {
                actions.push(Action::OpenDialog(Dialog::ManageLibrary));
            }
            if !compact
                && widgets::secondary_button(&mut right, "New playlist", Some(Icon::Plus), &p)
                    .clicked()
            {
                actions.push(Action::OpenDialog(Dialog::CreatePlaylist));
            }
            if rect.width() > 980.0
                && widgets::secondary_button(&mut right, "Add media", Some(Icon::Plus), &p)
                    .clicked()
            {
                app.request_add_files();
            }
            if widgets::accent_button(&mut right, "Play", Some(Icon::Play), &p).clicked() {
                let visible = app.visible_ids();
                let selected = &app.ui.selection;
                let ids: Vec<u64> = if selected.is_empty() {
                    visible
                } else {
                    visible
                        .into_iter()
                        .filter(|id| selected.contains(id))
                        .collect()
                };
                if ids.is_empty() {
                    actions.push(Action::Toast("There is nothing to play yet.".into(), ToastKind::Info));
                } else {
                    actions.push(Action::Play(ids, 0));
                }
            }
        }
        Section::NowPlaying => {
            if widgets::secondary_button(&mut right, "Full screen", Some(Icon::Fullscreen), &p)
                .clicked()
            {
                actions.push(Action::ToggleFullscreen);
            }
            if widgets::secondary_button(&mut right, "Enhancements", Some(Icon::Equalizer), &p)
                .clicked()
            {
                actions.push(Action::OpenDialog(Dialog::Equalizer));
            }
            let viz = app.config.visualization;
            if widgets::secondary_button(
                &mut right,
                &format!("Visualizer · {}", viz.label()),
                Some(Icon::Equalizer),
                &p,
            )
            .clicked()
            {
                actions.push(Action::SetVisualization(viz.next()));
            }
        }
        Section::Rip => {
            if widgets::secondary_button(&mut right, "Add music files", Some(Icon::Plus), &p)
                .clicked()
            {
                app.request_add_files();
            }
            if widgets::accent_button(&mut right, "Rip CD", Some(Icon::Disc), &p).clicked() {
                actions.push(Action::Toast(
                    "Put an audio CD in the drive, then use the Rip page.".into(),
                    ToastKind::Info,
                ));
            }
        }
        Section::Burn => {
            if widgets::secondary_button(&mut right, "Add files", Some(Icon::Plus), &p).clicked() {
                app.request_add_files();
            }
            if widgets::accent_button(&mut right, "Burn options", Some(Icon::Disc), &p).clicked() {
                actions.push(Action::Toast(
                    "Choose a burn list on the Burn page first.".into(),
                    ToastKind::Info,
                ));
            }
        }
        Section::Sync => {
            if widgets::secondary_button(&mut right, "Choose device", Some(Icon::Folder), &p)
                .clicked()
            {
                actions.push(Action::ChooseSyncDestination);
            }
            if widgets::accent_button(&mut right, "Sync now", Some(Icon::Sync), &p).clicked() {
                let ids: Vec<u64> = if app.ui.selection.is_empty() {
                    app.player.queue.clone()
                } else {
                    app.ui.selection.iter().copied().collect()
                };
                actions.push(Action::StartSync(ids));
            }
        }
        Section::Stream => {
            if app.share.is_some() {
                if widgets::accent_button(&mut right, "Stop sharing", Some(Icon::Broadcast), &p)
                    .clicked()
                {
                    actions.push(Action::StopShare);
                }
            } else if widgets::accent_button(&mut right, "Start sharing", Some(Icon::Broadcast), &p)
                .clicked()
            {
                actions.push(Action::StartShare);
            }
            if widgets::secondary_button(&mut right, "Sharing settings", Some(Icon::Gear), &p)
                .clicked()
            {
                actions.push(Action::OpenDialog(Dialog::MediaSharing));
            }
        }
    }
    let _ = MediaKind::Audio;
    let _ = VisualizationKind::Bars;
}

pub fn resize_handles(ctx: &egui::Context, root: Rect) {
    let Some(pointer) = ctx.pointer_latest_pos() else {
        return;
    };
    const EDGE: f32 = 6.0;
    if !root.expand(EDGE).contains(pointer) {
        return;
    }
    let left = pointer.x <= root.left() + EDGE;
    let right = pointer.x >= root.right() - EDGE;
    let top = pointer.y <= root.top() + EDGE;
    let bottom = pointer.y >= root.bottom() - EDGE;
    if !(left || right || top || bottom) {
        return;
    }
    let (direction, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (egui::ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (egui::ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (egui::ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (egui::ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (egui::ResizeDirection::West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (egui::ResizeDirection::East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (egui::ResizeDirection::North, CursorIcon::ResizeVertical),
        (_, _, _, true) => (egui::ResizeDirection::South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

/// Utility used by other panels for consistent rounded rectangles.
pub fn rounded(_rect: Rect, radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)
}
