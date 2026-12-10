//! Modal dialogs: settings, library management, playlists, equalizer, sharing,
//! sync setup, track information and confirmations.

use egui::{
    Align, Color32, Context, Id, Layout, Margin, Rect, RichText, ScrollArea, Stroke, Ui,
};

use crate::app::VmpApp;
use crate::audio::eq::{BAND_LABELS, EqPreset, EqSettings};
use crate::icons::Icon;
use crate::theme::{self, Palette};
use crate::types::{
    Dialog, LayoutMode, LibraryView, MediaKind, Section, ThemeId, ToastKind, VisualizationKind,
};
use crate::ui::actions::Action;
use crate::ui::state::SettingsTab;
use crate::ui::with_alpha;
use crate::util::{format_duration, format_long_duration, format_size};
use crate::widgets;

pub fn show(app: &mut VmpApp, ctx: &Context, actions: &mut Vec<Action>) {
    let Some(dialog) = app.ui.dialog.clone() else {
        return;
    };
    let p = app.palette();
    let (title, subtitle, width) = dialog_meta(&dialog);
    let mut close = false;

    let modal = egui::Modal::new(Id::unique("vmp-dialog"))
        .backdrop_color(with_alpha(Color32::BLACK, 0.45))
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(egui::CornerRadius::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 36,
                    spread: 2,
                    color: p.shadow,
                }),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            paint_header(ui, &p, title, subtitle, &mut close);
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    close |= match &dialog {
                        Dialog::Settings => settings(app, ui, &p, actions),
                        Dialog::ManageLibrary => manage_library(app, ui, &p, actions),
                        Dialog::AddFolder(kind) => add_folder(ui, &p, actions, *kind),
                        Dialog::CreatePlaylist => create_playlist(app, ui, &p, actions),
                        Dialog::RenamePlaylist(id) => rename_playlist(app, ui, &p, actions, *id),
                        Dialog::About => about(app, ui, &p, actions),
                        Dialog::Shortcuts => shortcuts(ui, &p),
                        Dialog::Equalizer => equalizer(app, ui, &p, actions),
                        Dialog::MediaSharing => media_sharing(app, ui, &p, actions),
                        Dialog::SyncSetup => sync_setup(app, ui, &p, actions),
                        Dialog::Skins => skins(app, ui, &p, actions),
                        Dialog::ConfirmDeletePlaylist(id) => {
                            confirm_delete_playlist(app, ui, &p, actions, *id)
                        }
                        Dialog::ConfirmClearLibrary => confirm_clear_library(ui, &p, actions),
                        Dialog::TrackInfo(id) => track_info(app, ui, &p, actions, *id, &mut close),
                    };
                });
        });

    if close || modal.should_close() {
        app.ui.close_dialog();
    }
}

fn dialog_meta(dialog: &Dialog) -> (&'static str, &'static str, f32) {
    match dialog {
        Dialog::Settings => ("Settings", "Changes are saved automatically.", 600.0),
        Dialog::ManageLibrary => ("Manage library", "Folders VMP scans for music and video.", 620.0),
        Dialog::AddFolder(MediaKind::Audio) => {
            ("Add a music folder", "VMP will scan this folder for audio files.", 480.0)
        }
        Dialog::AddFolder(MediaKind::Video) => {
            ("Add a video folder", "VMP will scan this folder for video files.", 480.0)
        }
        Dialog::CreatePlaylist => ("New playlist", "Give the playlist a name.", 440.0),
        Dialog::RenamePlaylist(_) => ("Rename playlist", "Choose a new name.", 440.0),
        Dialog::About => ("About VMP", "A clean-room media player for Linux.", 500.0),
        Dialog::Shortcuts => ("Keyboard shortcuts", "Playback works without leaving the keyboard.", 540.0),
        Dialog::Equalizer => ("Equalizer", "Shape the sound with a ten-band graphic EQ.", 620.0),
        Dialog::MediaSharing => ("Media sharing", "Stream this library to browsers on your network.", 560.0),
        Dialog::SyncSetup => ("Sync setup", "Copy media to a mounted device or folder.", 540.0),
        Dialog::Skins => ("Skins", "Classic Windows Media Player skins and the open .vmps format.", 640.0),
        Dialog::ConfirmDeletePlaylist(_) => ("Delete playlist", "This cannot be undone.", 440.0),
        Dialog::ConfirmClearLibrary => ("Clear library", "This cannot be undone.", 460.0),
        Dialog::TrackInfo(_) => ("Track information", "Metadata read from the file.", 620.0),
    }
}

fn paint_header(ui: &mut Ui, p: &Palette, title: &str, subtitle: &str, close: &mut bool) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .font(theme::bold(20.0))
                    .color(p.text),
            );
            ui.label(
                RichText::new(subtitle)
                    .font(theme::regular(11.0))
                    .color(p.text_muted),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0);
            if widgets::icon_button(ui, Icon::Close, 28.0, p.text_muted, p.hover, false).clicked() {
                *close = true;
            }
        });
    });
    ui.add_space(10.0);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(ui.available_width(), 1.0),
        ),
        0,
        p.border,
    );
    ui.add_space(1.0);
}

// ------------------------------------------------------------------- settings

fn settings(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    let mut close = false;
    let tabs = [
        (SettingsTab::General, "General"),
        (SettingsTab::Library, "Library"),
        (SettingsTab::Playback, "Playback"),
        (SettingsTab::Sharing, "Sharing"),
        (SettingsTab::About, "About"),
    ];
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in tabs {
            if ui
                .selectable_label(app.ui.settings_tab == tab, label)
                .clicked()
            {
                app.ui.settings_tab = tab;
            }
        }
    });
    ui.add_space(8.0);
    ScrollArea::vertical()
        .id_salt("vmp-settings-scroll")
        .max_height(390.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match app.ui.settings_tab {
                SettingsTab::General => settings_general(app, ui, p, actions, &mut close),
                SettingsTab::Library => library_folders(app, ui, p, actions, true),
                SettingsTab::Playback => settings_playback(app, ui, p, actions),
                SettingsTab::Sharing => settings_sharing(app, ui, p, actions, &mut close),
                SettingsTab::About => about_body(app, ui, p, actions, &mut close),
            }
        });
    close
}

fn settings_general(
    app: &mut VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    close: &mut bool,
) {
    field_label(ui, "THEME", p);
    ui.horizontal(|ui| {
        for id in ThemeId::ALL {
            let swatch = Palette::for_theme(id);
            let selected = app.config.theme == id;
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(150.0, 52.0), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                widgets::cr(6.0),
                if selected { p.accent_soft } else { p.panel_alt },
            );
            ui.painter()
                .rect_filled(rect.shrink(6.0), widgets::cr(4.0), swatch.content_bg);
            ui.painter().rect_stroke(
                rect,
                widgets::cr(6.0),
                Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { p.accent } else { p.border }),
                egui::StrokeKind::Inside,
            );
            widgets::text(
                ui.painter(),
                ui,
                egui::Rect::from_min_max(
                    rect.left_top() + egui::vec2(12.0, 0.0),
                    rect.right_bottom() - egui::vec2(8.0, 6.0),
                ),
                id.label(),
                if selected { theme::bold(11.5) } else { theme::regular(11.5) },
                p.text,
                egui::Align2::LEFT_BOTTOM,
            );
            if response.clicked() {
                actions.push(Action::SetTheme(id));
            }
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    });
    ui.add_space(14.0);

    field_label(ui, "LAYOUT", p);
    let mut show_queue = app.ui.show_playlist;
    if widgets::toggle_switch(ui, &mut show_queue, p).clicked() {
        app.ui.show_playlist = show_queue;
        app.config.show_playlist = show_queue;
        app.mark_config_dirty();
    }
    ui.label("Show the queue pane next to the library");
    ui.add_space(10.0);
    if widgets::secondary_button(ui, "Switch to compact player", Some(Icon::Minimize), p).clicked() {
        actions.push(Action::ToggleCompact);
        *close = true;
    }
    ui.add_space(10.0);
    field_label(ui, "VISUALIZER", p);
    ui.horizontal_wrapped(|ui| {
        for kind in VisualizationKind::ALL {
            if widgets::chip(ui, kind.label(), app.config.visualization == kind, p).clicked() {
                actions.push(Action::SetVisualization(kind));
            }
        }
    });
    ui.add_space(14.0);
    field_label(ui, "SKIN", p);
    let current = app
        .ui
        .skin
        .as_ref()
        .map(|skin| skin.name.clone())
        .or_else(|| {
            app.config
                .skin
                .as_ref()
                .and_then(|path| path.file_stem())
                .and_then(|stem| stem.to_str())
                .map(str::to_string)
        });
    ui.label(
        RichText::new(
            current
                .map(|name| format!("Active skin: {name}"))
                .unwrap_or_else(|| "Standard VMP layout".into()),
        )
        .font(theme::regular(11.5))
        .color(p.text_muted),
    );
    if widgets::secondary_button(ui, "Browse skins…", Some(Icon::Grid), p).clicked() {
        actions.push(Action::OpenDialog(Dialog::Skins));
        *close = true;
    }
    ui.add_space(14.0);
    field_label(ui, "ABOUT", p);
    if widgets::link_button(ui, "Open About VMP", p).clicked() {
        actions.push(Action::OpenDialog(Dialog::About));
        *close = true;
    }
}

fn settings_playback(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
    field_label(ui, "VOLUME", p);
    let mut volume = app.config.volume;
    if ui
        .add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false))
        .changed()
    {
        app.config.volume = volume;
        app.player.set_volume(volume);
        app.mark_config_dirty();
    }
    ui.add_space(10.0);

    field_label(ui, "EQUALIZER", p);
    let mut eq = app.config.eq;
    let mut changed = false;
    if ui.checkbox(&mut eq.enabled, "Enable equalizer").changed() {
        changed = true;
    }
    ui.horizontal(|ui| {
        ui.label("Preset");
        egui::ComboBox::from_id_salt("vmp-eq-preset")
            .selected_text(eq.preset.label())
            .show_ui(ui, |ui| {
                for preset in EqPreset::ALL {
                    if ui
                        .selectable_label(eq.preset == preset, preset.label())
                        .clicked()
                    {
                        eq.set_preset(preset);
                        changed = true;
                    }
                }
            });
        if widgets::link_button(ui, "Open equalizer", p).clicked() {
            actions.push(Action::OpenDialog(Dialog::Equalizer));
        }
    });
    if changed {
        actions.push(Action::SetEq(eq));
    }
    ui.add_space(12.0);

    field_label(ui, "PLAYBACK", p);
    let mut shuffle = app.player.shuffle;
    if ui.checkbox(&mut shuffle, "Shuffle").changed() {
        app.player.shuffle = shuffle;
        app.config.shuffle = shuffle;
        app.mark_config_dirty();
    }
    ui.horizontal(|ui| {
        ui.label("Repeat");
        for mode in [
            crate::types::RepeatMode::Off,
            crate::types::RepeatMode::All,
            crate::types::RepeatMode::One,
        ] {
            let label = match mode {
                crate::types::RepeatMode::Off => "Off",
                crate::types::RepeatMode::All => "All",
                crate::types::RepeatMode::One => "One",
            };
            if ui
                .selectable_label(app.player.repeat == mode, label)
                .clicked()
            {
                app.player.repeat = mode;
                app.config.repeat = mode;
                app.mark_config_dirty();
            }
        }
    });
    ui.checkbox(&mut app.config.remember_queue, "Remember the queue between sessions");
    ui.add_space(12.0);
    field_label(ui, "LIBRARY VIEW", p);
    ui.horizontal(|ui| {
        for (mode, label) in [
            (LayoutMode::Details, "Details"),
            (LayoutMode::Tiles, "Tiles"),
        ] {
            if ui
                .selectable_label(app.config.layout == mode, label)
                .clicked()
            {
                actions.push(Action::SetLayout(mode));
            }
        }
    });
    if app.config.last_track.is_some() {
        ui.add_space(10.0);
        let position = app.config.last_position;
        ui.label(
            RichText::new(format!(
                "Last session: {} at {}",
                app.config
                    .last_track
                    .and_then(|id| app.library.track(id))
                    .map(|track| track.display_title().to_string())
                    .unwrap_or_else(|| "an item".into()),
                format_duration(position)
            ))
            .font(theme::regular(10.5))
            .color(p.text_faint),
        );
    }
}

fn settings_sharing(
    app: &mut VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    close: &mut bool,
) {
    let running = app.share.is_some();
    sharing_status(app, ui, p);
    ui.add_space(10.0);
    let row = ui.horizontal(|ui| {
        if running {
            if widgets::secondary_button(ui, "Stop sharing", Some(Icon::Close), p).clicked() {
                actions.push(Action::StopShare);
            }
        } else if widgets::accent_button(ui, "Start sharing", Some(Icon::Broadcast), p).clicked() {
            actions.push(Action::StartShare);
        }
        if widgets::secondary_button(ui, "Open sharing page", Some(Icon::External), p).clicked() {
            actions.push(Action::SetSection(Section::Stream));
            *close = true;
        }
    });
    row.response.on_hover_cursor(egui::CursorIcon::Default);
    ui.add_space(12.0);
    field_label(ui, "PORT", p);
    let mut port = app.config.sharing.port;
    if ui
        .add(egui::DragValue::new(&mut port).range(1024..=65535).speed(1.0))
        .changed()
    {
        app.config.sharing.port = port;
        app.mark_config_dirty();
    }
    if running {
        ui.label(
            RichText::new("Restart sharing to apply a new port.")
                .font(theme::regular(10.0))
                .color(p.warning),
        );
    }
    ui.add_space(8.0);
    if ui
        .checkbox(
            &mut app.config.sharing.allow_remote_control,
            "Allow remote playback control from the browser",
        )
        .changed()
    {
        app.mark_config_dirty();
    }
    ui.add_space(8.0);
    hint(
        ui,
        "Sharing uses a local HTTP server. Browser clients can stream and seek, and nothing is uploaded to a third party.",
        p,
    );
}

fn sharing_status(app: &mut VmpApp, ui: &mut Ui, p: &Palette) {
    let sharing = app.share.as_ref().map(|server| {
        (
            server.url.clone(),
            server.track_count,
            server.request_count(),
        )
    });
    egui::Frame::NONE
        .fill(p.panel_alt)
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let online = sharing.is_some();
                ui.painter().circle_filled(
                    ui.cursor().min + egui::vec2(5.0, 9.0),
                    4.5,
                    if online { p.success } else { p.text_faint },
                );
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(if online { "Sharing is on" } else { "Sharing is off" })
                            .font(theme::bold(12.0))
                            .color(if online { p.success } else { p.text_muted }),
                    );
                    if let Some((url, tracks, requests)) = sharing {
                        ui.label(
                            RichText::new(format!("{url}  ·  {tracks} items  ·  {requests} requests"))
                                .font(theme::mono(10.0))
                                .color(p.text_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new("Nothing is being served right now.")
                                .font(theme::regular(10.5))
                                .color(p.text_faint),
                        );
                    }
                });
            });
        });
}

// -------------------------------------------------------------------- library

fn manage_library(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    let mut close = false;
    library_folders(app, ui, p, actions, false);
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if widgets::accent_button(ui, "Rescan library", Some(Icon::Sync), p).clicked() {
            actions.push(Action::Rescan);
            close = true;
        }
        if widgets::secondary_button(ui, "Clear library…", Some(Icon::Trash), p).clicked() {
            actions.push(Action::OpenDialog(Dialog::ConfirmClearLibrary));
        }
    });
    ui.add_space(8.0);
    hint(
        ui,
        "Removing a folder does not delete files. Clearing the library only forgets VMP's index and playlists.",
        p,
    );
    close
}

fn library_folders(
    app: &mut VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    embedded: bool,
) {
    let music = app.config.music_folders.clone();
    let video = app.config.video_folders.clone();
    field_label(ui, "MUSIC FOLDERS", p);
    folder_list(app, ui, p, actions, &music, MediaKind::Audio);
    ui.add_space(8.0);
    if widgets::secondary_button(ui, "Add music folder…", Some(Icon::Plus), p).clicked() {
        actions.push(Action::AddFolder(MediaKind::Audio));
    }
    ui.add_space(14.0);
    field_label(ui, "VIDEO FOLDERS", p);
    folder_list(app, ui, p, actions, &video, MediaKind::Video);
    ui.add_space(8.0);
    if widgets::secondary_button(ui, "Add video folder…", Some(Icon::Plus), p).clicked() {
        actions.push(Action::AddFolder(MediaKind::Video));
    }
    if embedded {
        ui.add_space(12.0);
        if widgets::secondary_button(ui, "Rescan library now", Some(Icon::Sync), p).clicked() {
            actions.push(Action::Rescan);
        }
        if widgets::secondary_button(ui, "Clear library…", Some(Icon::Trash), p).clicked() {
            actions.push(Action::OpenDialog(Dialog::ConfirmClearLibrary));
        }
    }
}

fn folder_list(
    app: &VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    folders: &[std::path::PathBuf],
    kind: MediaKind,
) {
    if folders.is_empty() {
        ui.label(
            RichText::new(match kind {
                MediaKind::Audio => "No music folders configured.",
                MediaKind::Video => "No video folders configured.",
            })
            .font(theme::regular(11.0))
            .color(p.text_faint),
        );
        return;
    }
    for folder in folders {
        egui::Frame::NONE
            .fill(p.panel_alt)
            .corner_radius(egui::CornerRadius::same(5))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            folder
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or("Folder"),
                        )
                        .font(theme::bold(11.0))
                        .color(p.text),
                    );
                    ui.label(
                        RichText::new(folder.display().to_string())
                            .font(theme::mono(9.0))
                            .color(p.text_faint),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, 22.0, p.text_muted, p.hover, false)
                            .on_hover_text("Remove folder")
                            .clicked()
                        {
                            actions.push(Action::RemoveFolder(folder.clone()));
                        }
                        if widgets::icon_button(ui, Icon::Folder, 22.0, p.text_muted, p.hover, false)
                            .on_hover_text("Reveal folder")
                            .clicked()
                        {
                            actions.push(Action::Reveal(folder.clone()));
                        }
                    });
                });
            });
        ui.add_space(4.0);
    }
    let _ = app;
}

fn add_folder(
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    kind: MediaKind,
) -> bool {
    let mut close = false;
    ui.label(
        RichText::new(match kind {
            MediaKind::Audio => {
                "Choose a folder containing music. Subfolders are scanned automatically."
            }
            MediaKind::Video => {
                "Choose a folder containing video files. Subfolders are scanned automatically."
            }
        })
        .font(theme::regular(11.5))
        .color(p.text_muted),
    );
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if widgets::accent_button(ui, "Choose folder…", Some(Icon::Folder), p).clicked() {
            actions.push(Action::AddFolder(kind));
            close = true;
        }
        if widgets::secondary_button(ui, "Cancel", None, p).clicked() {
            close = true;
        }
    });
    close
}

// ------------------------------------------------------------------ playlists

fn create_playlist(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    field_label(ui, "PLAYLIST NAME", p);
    let response = ui.add(
        egui::TextEdit::singleline(&mut app.ui.dialog_input)
            .hint_text("Road trip")
            .desired_width(f32::INFINITY)
            .font(theme::regular(13.0)),
    );
    response.request_focus();
    ui.add_space(14.0);
    let mut close = false;
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, "Cancel", None, p).clicked() {
            close = true;
        }
        let submit = widgets::accent_button(ui, "Create playlist", Some(Icon::Plus), p).clicked()
            || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if submit {
            let name = app.ui.dialog_input.trim().to_string();
            if name.is_empty() {
                actions.push(Action::Toast(
                    "Give the playlist a name first.".into(),
                    ToastKind::Info,
                ));
            } else {
                actions.push(Action::CreatePlaylist(name));
                close = true;
            }
        }
    });
    close
}

fn rename_playlist(
    app: &mut VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    id: u64,
) -> bool {
    field_label(ui, "PLAYLIST NAME", p);
    let response = ui.add(
        egui::TextEdit::singleline(&mut app.ui.dialog_input)
            .desired_width(f32::INFINITY)
            .font(theme::regular(13.0)),
    );
    response.request_focus();
    ui.add_space(14.0);
    let mut close = false;
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, "Cancel", None, p).clicked() {
            close = true;
        }
        let submit = widgets::accent_button(ui, "Rename", Some(Icon::Pencil), p).clicked()
            || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if submit {
            let name = app.ui.dialog_input.trim().to_string();
            if name.is_empty() {
                actions.push(Action::Toast(
                    "The playlist name cannot be empty.".into(),
                    ToastKind::Info,
                ));
            } else {
                actions.push(Action::RenamePlaylist(id, name));
                close = true;
            }
        }
    });
    close
}

fn confirm_delete_playlist(
    app: &VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    id: u64,
) -> bool {
    let name = app
        .library
        .playlist(id)
        .map(|playlist| playlist.name.clone())
        .unwrap_or_else(|| "this playlist".into());
    ui.label(
        RichText::new(format!("Delete “{name}”?"))
            .font(theme::bold(12.5))
            .color(p.text),
    );
    ui.add_space(4.0);
    hint(ui, "The playlist is removed, but the songs stay in your library.", p);
    ui.add_space(16.0);
    let mut close = false;
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, "Cancel", None, p).clicked() {
            close = true;
        }
        if widgets::accent_button(ui, "Delete playlist", Some(Icon::Trash), p).clicked() {
            actions.push(Action::DeletePlaylist(id));
            close = true;
        }
    });
    close
}

fn confirm_clear_library(ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    ui.label(
        RichText::new("Remove every item from the library?")
            .font(theme::bold(12.5))
            .color(p.text),
    );
    ui.add_space(4.0);
    hint(
        ui,
        "VMP forgets its index, ratings and playlists. Files on disk are never deleted.",
        p,
    );
    ui.add_space(16.0);
    let mut close = false;
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, "Cancel", None, p).clicked() {
            close = true;
        }
        if widgets::accent_button(ui, "Clear library", Some(Icon::Trash), p).clicked() {
            actions.push(Action::ClearLibrary);
            close = true;
        }
    });
    close
}

// ------------------------------------------------------------------ equalizer

fn equalizer(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    let mut eq = app.config.eq;
    let mut changed = false;
    ui.horizontal(|ui| {
        if ui.checkbox(&mut eq.enabled, "Enabled").changed() {
            changed = true;
        }
        ui.add_space(8.0);
        ui.label("Preset");
        egui::ComboBox::from_id_salt("vmp-eq-preset-dialog")
            .selected_text(eq.preset.label())
            .show_ui(ui, |ui| {
                for preset in EqPreset::ALL {
                    if ui
                        .selectable_label(eq.preset == preset, preset.label())
                        .clicked()
                    {
                        eq.set_preset(preset);
                        changed = true;
                    }
                }
            });
        if widgets::secondary_button(ui, "Flat", None, p).clicked() {
            eq.set_preset(EqPreset::Flat);
            changed = true;
        }
    });
    ui.add_space(10.0);
    for (index, label) in BAND_LABELS.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{label} Hz"))
                    .font(theme::mono(9.5))
                    .color(p.text_muted),
            );
            let slider = ui.add(
                egui::Slider::new(&mut eq.gains[index], -12.0..=12.0)
                    .show_value(false)
                    .trailing_fill(true),
            );
            if slider.changed() {
                eq.preset = EqPreset::Custom;
                changed = true;
            }
            ui.label(
                RichText::new(format!("{:+.1} dB", eq.gains[index]))
                    .font(theme::mono(9.5))
                    .color(if eq.gains[index].abs() < 0.05 { p.text_faint } else { p.accent }),
            );
        });
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Preamp")
                .font(theme::regular(10.5))
                .color(p.text_muted),
        );
        if ui
            .add(egui::Slider::new(&mut eq.preamp, -12.0..=12.0).suffix(" dB"))
            .changed()
        {
            changed = true;
        }
    });
    if changed {
        actions.push(Action::SetEq(eq));
    }
    ui.add_space(12.0);
    hint(
        ui,
        "The equalizer is applied inside VMP's audio pipeline for every supported format.",
        p,
    );
    false
}

// ------------------------------------------------------------------- sharing

fn media_sharing(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    let mut close = false;
    settings_sharing(app, ui, p, actions, &mut close);
    close
}

// ---------------------------------------------------------------------- sync

fn sync_setup(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    field_label(ui, "DESTINATION", p);
    let destination = app.config.sync_destination.clone();
    egui::Frame::NONE
        .fill(p.panel_alt)
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        destination
                            .as_ref()
                            .map(|path| path.display().to_string())
                            .unwrap_or_else(|| "No folder selected".into()),
                    )
                    .font(theme::mono(10.0))
                    .color(if destination.is_some() { p.text } else { p.text_faint }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::secondary_button(ui, "Choose…", Some(Icon::Folder), p).clicked() {
                        actions.push(Action::ChooseSyncDestination);
                    }
                });
            });
        });
    ui.add_space(12.0);
    let queue = app.player.queue.clone();
    let selection: Vec<u64> = app.ui.selection.iter().copied().collect();
    let all_music: Vec<u64> = app
        .library
        .tracks()
        .iter()
        .filter(|track| track.kind == MediaKind::Audio)
        .map(|track| track.id)
        .collect();
    ui.horizontal_wrapped(|ui| {
        if widgets::accent_button(ui, "Sync selection", Some(Icon::Check), p).clicked() {
            actions.push(Action::StartSync(selection));
        }
        if widgets::secondary_button(ui, "Sync queue", Some(Icon::Playlist), p).clicked() {
            actions.push(Action::StartSync(queue));
        }
        if widgets::secondary_button(ui, "Sync all music", Some(Icon::MusicNote), p).clicked() {
            actions.push(Action::StartSync(all_music));
        }
    });
    ui.add_space(12.0);
    hint(
        ui,
        "Pick a mounted folder such as /run/media/<user>/<device>. Files are copied into Artist/Album folders and identical files are skipped.",
        p,
    );
    false
}

// ---------------------------------------------------------------- track info

fn track_info(
    app: &mut VmpApp,
    ui: &mut Ui,
    p: &Palette,
    actions: &mut Vec<Action>,
    id: u64,
    close: &mut bool,
) -> bool {
    let Some(track) = app.library.track(id).cloned() else {
        ui.label("This item is no longer in the library.");
        *close = true;
        return true;
    };
    let texture = app.ui.art_handle(ui.ctx(), track.art.as_deref());
    let average = app
        .ui
        .average_color(ui.ctx(), track.art.as_deref())
        .unwrap_or(p.accent);

    ui.horizontal(|ui| {
        let art_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(118.0, 118.0));
        theme::glow(ui.painter(), art_rect.center(), 92.0, average, 0.20);
        widgets::shadow_rect(ui, art_rect, 5.0, p.shadow);
        widgets::paint_art(ui, art_rect, texture.as_ref(), track.id, 5.0, p);
        ui.add_space(128.0 - ui.cursor().min.x + ui.cursor().min.x);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(track.display_title())
                    .font(theme::bold(17.0))
                    .color(p.text),
            );
            ui.label(
                RichText::new(format!(
                    "{}  ·  {}",
                    track.display_artist(),
                    track.display_album()
                ))
                .font(theme::regular(11.5))
                .color(p.text_muted),
            );
            widgets::star_rating(
                ui.painter(),
                egui::Rect::from_min_size(ui.cursor().min, egui::vec2(80.0, 14.0)),
                track.rating,
                p.warning,
                with_alpha(p.text_faint, 0.5),
            );
            ui.add_space(18.0);
            ui.label(
                RichText::new(track.format_label())
                    .font(theme::mono(10.0))
                    .color(p.text_faint),
            );
        });
    });
    ui.add_space(12.0);

    egui::Grid::new("vmp-track-info-grid")
        .num_columns(4)
        .spacing([14.0, 6.0])
        .show(ui, |ui| {
            info_row(ui, p, "Album artist", track.album_artist_name());
            info_row(ui, p, "Genre", track.display_genre());
            ui.end_row();
            info_row(ui, p, "Year", &track.year.map(|y| y.to_string()).unwrap_or_else(|| "—".into()));
            info_row(ui, p, "Track", &track.track_no.map(|n| n.to_string()).unwrap_or_else(|| "—".into()));
            ui.end_row();
            info_row(ui, p, "Disc", &track.disc_no.map(|n| n.to_string()).unwrap_or_else(|| "—".into()));
            info_row(ui, p, "Duration", &format_long_duration(track.duration));
            ui.end_row();
            info_row(ui, p, "Bitrate", &track.bitrate.map(|b| format!("{b} kbps")).unwrap_or_else(|| "—".into()));
            info_row(ui, p, "Channels", &track.channels.map(|c| c.to_string()).unwrap_or_else(|| "—".into()));
            ui.end_row();
            info_row(ui, p, "Sample rate", &track.sample_rate.map(|r| format!("{:.1} kHz", r as f32 / 1000.0)).unwrap_or_else(|| "—".into()));
            info_row(ui, p, "File size", &format_size(track.size));
            ui.end_row();
        });
    ui.add_space(10.0);
    field_label(ui, "PATH", p);
    ui.add(
        egui::Label::new(
            RichText::new(track.path.display().to_string())
                .font(theme::mono(9.5))
                .color(p.text_muted),
        )
        .wrap(),
    );
    ui.add_space(14.0);

    ui.horizontal_wrapped(|ui| {
        if widgets::accent_button(ui, "Play now", Some(Icon::Play), p).clicked() {
            actions.push(Action::PlayOne(track.id));
        }
        if widgets::secondary_button(ui, "Show in library", Some(Icon::Library), p).clicked() {
            actions.push(Action::SetSection(Section::Library));
            actions.push(Action::SetView(LibraryView::Albums));
            actions.push(Action::SelectAlbum(Some(track.album_key())));
            *close = true;
        }
        if widgets::secondary_button(ui, "Reveal file", Some(Icon::Folder), p).clicked() {
            actions.push(Action::Reveal(track.path.clone()));
        }
        if widgets::secondary_button(ui, "Copy path", Some(Icon::Link), p).clicked() {
            actions.push(Action::CopyText(track.path.display().to_string()));
        }
    });
    false
}

fn info_row(ui: &mut Ui, p: &Palette, label: &str, value: &str) {
    ui.label(
        RichText::new(label)
            .font(theme::bold(9.5))
            .color(p.text_faint),
    );
    ui.label(
        RichText::new(value)
            .font(theme::regular(10.5))
            .color(p.text),
    );
}

// ---------------------------------------------------------------------- about

fn about(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    let mut close = false;
    about_body(app, ui, p, actions, &mut close);
    close
}

fn about_body(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>, close: &mut bool) {
    let _ = app;
    ui.horizontal(|ui| {
        let logo = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(64.0, 64.0));
        theme::vertical_gradient(ui.painter(), logo, p.accent_hover, p.accent_pressed);
        ui.painter().rect_stroke(
            logo,
            widgets::cr(12.0),
            Stroke::new(1.0, with_alpha(Color32::BLACK, 0.2)),
            egui::StrokeKind::Inside,
        );
        crate::icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(logo.center(), egui::vec2(34.0, 34.0)),
            Icon::Play,
            Color32::WHITE,
            1.8,
        );
        ui.add_space(70.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new("VMP")
                    .font(theme::bold(22.0))
                    .color(p.text),
            );
            ui.label(
                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .font(theme::regular(11.0))
                    .color(p.text_muted),
            );
            ui.label(
                RichText::new("A clean-room, Windows Media Player inspired media player for Linux.")
                    .font(theme::regular(10.5))
                    .color(p.text_faint),
            );
        });
    });
    ui.add_space(16.0);
    field_label(ui, "BUILT WITH", p);
    hint(
        ui,
        "Rust, egui/eframe, Symphonia, Lofty, rustfft and tiny_http. No Microsoft binaries or artwork are bundled.",
        p,
    );
    ui.add_space(12.0);
    field_label(ui, "PROJECT", p);
    hint(
        ui,
        "VMP is organised as a normal Cargo project. See README.md and docs/ARCHITECTURE.md for the layout and contribution notes.",
        p,
    );
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, "Keyboard shortcuts", Some(Icon::Info), p).clicked() {
            actions.push(Action::OpenDialog(Dialog::Shortcuts));
            *close = true;
        }
        if widgets::accent_button(ui, "Close", None, p).clicked() {
            *close = true;
        }
    });
}

fn shortcuts(ui: &mut Ui, p: &Palette) -> bool {
    let rows = [
        ("Space", "Play or pause"),
        ("← / →", "Seek 5 seconds"),
        ("Ctrl + ← / →", "Previous / next track"),
        ("↑ / ↓", "Volume up / down"),
        ("M", "Mute"),
        ("S", "Shuffle"),
        ("R", "Cycle repeat mode"),
        ("F or F11", "Full screen"),
        ("Ctrl + O", "Open media files"),
        ("Ctrl + A", "Select all visible items"),
        ("Delete", "Remove from the current playlist"),
        ("Esc", "Close a dialog, or leave full screen"),
    ];
    egui::Grid::new("vmp-shortcuts")
        .num_columns(2)
        .spacing([24.0, 7.0])
        .show(ui, |ui| {
            for (key, action) in rows {
                ui.label(
                    RichText::new(key)
                        .font(theme::mono(10.5))
                        .color(p.accent),
                );
                ui.label(
                    RichText::new(action)
                        .font(theme::regular(11.0))
                        .color(p.text),
                );
                ui.end_row();
            }
        });
    ui.add_space(16.0);
    hint(ui, "Shortcuts are ignored while a text field has focus.", p);
    false
}

// --------------------------------------------------------------------- helpers

fn skins(app: &mut VmpApp, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        if widgets::accent_button(ui, "Import skin…", Some(Icon::Plus), p).clicked() {
            actions.push(Action::ImportSkin);
        }
        if widgets::secondary_button(ui, "Refresh", Some(Icon::Sync), p).clicked() {
            actions.push(Action::ReloadSkins);
        }
        if app.ui.skin.is_some()
            && widgets::secondary_button(ui, "Standard player", Some(Icon::Restore), p).clicked()
        {
            actions.push(Action::ExitSkin);
            close = true;
        }
    });
    ui.add_space(10.0);

    if let Some(err) = &app.ui.skin_error {
        ui.label(
            RichText::new(err)
                .font(theme::regular(11.0))
                .color(p.warning),
        );
        ui.add_space(6.0);
    }

    if app.ui.skins.is_empty() {
        hint(
            ui,
            "No skins found yet. Import a .wmz (Windows Media Player) or .vmps (VMP) file.",
            p,
        );
    } else {
        let current = app.ui.skin.as_ref().map(|skin| skin.source.clone());
        let entries = app.ui.skins.clone();
        ScrollArea::vertical()
            .id_salt("vmp-skin-browser")
            .max_height(330.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for entry in entries {
                    let active = current.as_deref() == Some(entry.path.as_path());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&entry.name)
                                .font(theme::bold(12.5))
                                .color(p.text),
                        );
                        widgets::badge(
                            ui,
                            entry.format.label(),
                            if active { p.accent_soft } else { p.panel_alt },
                            if active { p.accent } else { p.text_muted },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if active {
                                ui.label(
                                    RichText::new("Applied")
                                        .font(theme::bold(11.0))
                                        .color(p.accent),
                                );
                            } else if widgets::secondary_button(ui, "Apply", None, p).clicked() {
                                actions.push(Action::ApplySkin(entry.path.clone()));
                            }
                        });
                    });
                    ui.label(
                        RichText::new(entry.path.display().to_string())
                            .font(theme::mono(9.5))
                            .color(p.text_faint),
                    );
                    ui.add_space(8.0);
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(ui.available_width(), 1.0),
                        ),
                        0,
                        p.border,
                    );
                    ui.add_space(8.0);
                }
            });
    }

    ui.add_space(10.0);
    let dir = crate::skin::skins_dir(&app.paths);
    hint(
        ui,
        &format!(
            "Skins are stored in {}. WMP skins are rendered declaratively: layout, bitmaps, buttons and sliders work; embedded JavaScript is not executed.",
            dir.display()
        ),
        p,
    );
    close
}

fn field_label(ui: &mut Ui, text: &str, p: &Palette) {
    ui.label(
        RichText::new(text)
            .font(theme::bold(9.5))
            .color(p.text_faint),
    );
    ui.add_space(3.0);
}

fn hint(ui: &mut Ui, text: &str, p: &Palette) {
    ui.label(
        RichText::new(text)
            .font(theme::regular(10.5))
            .color(p.text_faint),
    );
}

#[allow(dead_code)]
fn unused_eq_helpers() {
    let _ = EqSettings::default();
    let _ = MediaKind::Audio;
    let _ = ToastKind::Info;
}
