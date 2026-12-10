//! Left navigation tree: playlists, music categories, videos and folders.

use egui::{
    Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::path::PathBuf;

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::theme::{self, Palette};
use crate::types::{Dialog, LibraryView, MediaKind, Section, ThemeId};
use crate::ui::actions::Action;
use crate::ui::{area, with_alpha};
use crate::widgets;

pub fn show(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let p = app.palette();
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0, p.nav_bg);
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(rect.right() - 1.0, rect.top()), rect.right_bottom()),
        0,
        p.border,
    );
    // Faint vertical sheen on the left edge.
    theme::vertical_gradient(
        ui.painter(),
        Rect::from_min_max(rect.left_top(), pos2(rect.left() + 4.0, rect.bottom())),
        with_alpha(p.accent, if p.dark { 0.10 } else { 0.05 }),
        Color32::TRANSPARENT,
    );

    let mut nav = area(ui, rect);
    widgets::text(
        nav.painter(),
        &nav,
        Rect::from_min_max(pos2(rect.left() + 16.0, rect.top() + 10.0), pos2(rect.right() - 10.0, rect.top() + 30.0)),
        "LIBRARY",
        theme::bold(9.5),
        p.text_faint,
        Align2::LEFT_CENTER,
    );

    let playlists: Vec<(u64, String, usize)> = app
        .library
        .data
        .playlists
        .iter()
        .map(|playlist| (playlist.id, playlist.name.clone(), playlist.track_ids.len()))
        .collect();
    let music_folders = app.config.music_folders.clone();
    let video_folders = app.config.video_folders.clone();
    let album_count = app.library.albums.len();
    let artist_count = app.library.artists.len();
    let genre_count = app.library.genres.len();
    let video_count = app
        .library
        .tracks()
        .iter()
        .filter(|t| t.kind == MediaKind::Video)
        .count();

    let section = app.config.section;
    let view = app.config.library_view;

    let scroll_rect = Rect::from_min_max(
        pos2(rect.left() + 4.0, rect.top() + 32.0),
        pos2(rect.right() - 5.0, rect.bottom() - 104.0),
    );
    let mut list = area(&mut nav, scroll_rect);
    egui::ScrollArea::vertical()
        .id_salt("vmp-nav-scroll")
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            ui.set_width(scroll_rect.width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // Playlists.
            let open = app.ui.nav_playlists_open;
            if heading(ui, Icon::Playlist, "PLAYLISTS", open, &p).clicked() {
                app.ui.nav_playlists_open = !open;
            }
            if open {
                if playlists.is_empty() {
                    hint_row(ui, "No playlists yet", &p);
                }
                for (id, name, count) in &playlists {
                    let selected = section == Section::Library
                        && matches!(view, LibraryView::Playlist(current) if current == *id);
                    let resp = nav_row(
                        ui,
                        Icon::List,
                        name,
                        Some(*count),
                        selected,
                        10.0,
                        &p,
                    );
                    if resp.clicked() {
                        actions.push(Action::SetSection(Section::Library));
                        actions.push(Action::SetView(LibraryView::Playlist(*id)));
                    }
                    resp.context_menu(|ui| {
                        ui.set_min_width(170.0);
                        if ui.button("Play playlist").clicked() {
                            if let Some(playlist) = app.library.playlist(*id) {
                                if !playlist.track_ids.is_empty() {
                                    actions.push(Action::Play(playlist.track_ids.clone(), 0));
                                }
                            }
                            ui.close();
                        }
                        if ui.button("Rename…").clicked() {
                            actions.push(Action::OpenDialog(Dialog::RenamePlaylist(*id)));
                            ui.close();
                        }
                        if ui.button("Export as .m3u…").clicked() {
                            actions.push(Action::ExportPlaylist(*id));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Delete playlist…").clicked() {
                            actions.push(Action::OpenDialog(Dialog::ConfirmDeletePlaylist(*id)));
                            ui.close();
                        }
                    });
                }
                let add = nav_row(ui, Icon::Plus, "New playlist", None, false, 10.0, &p);
                if add.clicked() {
                    actions.push(Action::OpenDialog(Dialog::CreatePlaylist));
                }
            }

            ui.add_space(6.0);

            // Music.
            let open = app.ui.nav_music_open;
            if heading(ui, Icon::MusicNote, "MUSIC", open, &p).clicked() {
                app.ui.nav_music_open = !open;
            }
            if open {
                let resp = nav_row(
                    ui,
                    Icon::MusicNote,
                    "All music",
                    None,
                    section == Section::Library && view == LibraryView::Songs,
                    0.0,
                    &p,
                );
                if resp.clicked() {
                    actions.push(Action::SetSection(Section::Library));
                    actions.push(Action::SetView(LibraryView::Songs));
                }
                let resp = nav_row(
                    ui,
                    Icon::Disc,
                    "Albums",
                    Some(album_count),
                    section == Section::Library && view == LibraryView::Albums,
                    0.0,
                    &p,
                );
                if resp.clicked() {
                    actions.push(Action::SetSection(Section::Library));
                    actions.push(Action::SetView(LibraryView::Albums));
                }
                let resp = nav_row(
                    ui,
                    Icon::Person,
                    "Artists",
                    Some(artist_count),
                    section == Section::Library && view == LibraryView::Artists,
                    0.0,
                    &p,
                );
                if resp.clicked() {
                    actions.push(Action::SetSection(Section::Library));
                    actions.push(Action::SetView(LibraryView::Artists));
                }
                let resp = nav_row(
                    ui,
                    Icon::Tag,
                    "Genres",
                    Some(genre_count),
                    section == Section::Library && view == LibraryView::Genres,
                    0.0,
                    &p,
                );
                if resp.clicked() {
                    actions.push(Action::SetSection(Section::Library));
                    actions.push(Action::SetView(LibraryView::Genres));
                }
            }

            ui.add_space(6.0);

            // Videos.
            let resp = nav_row(
                ui,
                Icon::Film,
                "Videos",
                Some(video_count),
                section == Section::Library && view == LibraryView::Videos,
                0.0,
                &p,
            );
            if resp.clicked() {
                actions.push(Action::SetSection(Section::Library));
                actions.push(Action::SetView(LibraryView::Videos));
            }

            ui.add_space(6.0);

            // Folders.
            let open = app.ui.nav_library_open;
            if heading(ui, Icon::Folder, "FOLDERS", open, &p).clicked() {
                app.ui.nav_library_open = !open;
            }
            if open {
                let all_selected = section == Section::Library
                    && view == LibraryView::Folder
                    && app.ui.folder.is_none();
                let resp = nav_row(ui, Icon::Folder, "All folders", None, all_selected, 0.0, &p);
                if resp.clicked() {
                    actions.push(Action::SetSection(Section::Library));
                    actions.push(Action::SetView(LibraryView::Folder));
                    actions.push(Action::SelectFolder(None));
                }
                for folder in music_folders.iter().chain(video_folders.iter()) {
                    let name = folder
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| folder.display().to_string());
                    let selected = section == Section::Library
                        && view == LibraryView::Folder
                        && app.ui.folder.as_ref() == Some(folder);
                    let resp = nav_row(ui, Icon::Folder, &name, None, selected, 0.0, &p);
                    if resp.clicked() {
                        actions.push(Action::SetSection(Section::Library));
                        actions.push(Action::SetView(LibraryView::Folder));
                        actions.push(Action::SelectFolder(Some(folder.clone())));
                    }
                    let folder = folder.clone();
                    resp.on_hover_text(folder.display().to_string())
                        .context_menu(|ui| {
                            ui.set_min_width(190.0);
                            if ui.button("Reveal folder").clicked() {
                                actions.push(Action::Reveal(folder.clone()));
                                ui.close();
                            }
                            if ui.button("Remove from library").clicked() {
                                actions.push(Action::RemoveFolder(folder.clone()));
                                ui.close();
                            }
                            if ui.button("Rescan library").clicked() {
                                actions.push(Action::Rescan);
                                ui.close();
                            }
                        });
                }
                let add = nav_row(ui, Icon::Plus, "Add folder…", None, false, 0.0, &p);
                if add.clicked() {
                    actions.push(Action::AddFolder(MediaKind::Audio));
                }
            }

            ui.add_space(18.0);
        });

    // Fixed footer: sharing status and theme picker.
    let footer_top = rect.bottom() - 100.0;
    nav.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), footer_top), pos2(rect.right() - 1.0, footer_top + 1.0)),
        0,
        p.border,
    );
    let share_row = Rect::from_min_max(
        pos2(rect.left() + 12.0, footer_top + 8.0),
        pos2(rect.right() - 12.0, footer_top + 34.0),
    );
    let share_resp = nav.interact(share_row, Id::unique("vmp-nav-share"), Sense::click());
    if share_resp.hovered() {
        nav.painter().rect_filled(share_row, widgets::cr(4.0), p.hover);
        nav.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let sharing = app.share.is_some();
    nav.painter().circle_filled(
        pos2(share_row.left() + 7.0, share_row.center().y),
        3.5,
        if sharing { p.success } else { p.text_faint },
    );
    widgets::text(
        nav.painter(),
        &nav,
        Rect::from_min_max(pos2(share_row.left() + 18.0, share_row.top()), share_row.right_bottom()),
        if sharing {
            format!(
                "Sharing · {} request{}",
                app.share.as_ref().map(|s| s.request_count()).unwrap_or(0),
                if app.share.as_ref().map(|s| s.request_count()).unwrap_or(0) == 1 { "" } else { "s" }
            )
        } else {
            "Media sharing is off".to_string()
        }
        .as_str(),
        theme::regular(11.0),
        if sharing { p.success } else { p.text_muted },
        Align2::LEFT_CENTER,
    );
    if share_resp.clicked() {
        actions.push(Action::SetSection(Section::Stream));
    }

    let themes_y = footer_top + 44.0;
    widgets::text(
        nav.painter(),
        &nav,
        Rect::from_min_max(
            pos2(rect.left() + 14.0, themes_y),
            pos2(rect.left() + 70.0, themes_y + 24.0),
        ),
        "THEME",
        theme::bold(9.0),
        p.text_faint,
        Align2::LEFT_CENTER,
    );
    let mut swatches = crate::ui::row_area(
        &mut nav,
        Rect::from_min_max(
            pos2(rect.left() + 62.0, themes_y + 2.0),
            pos2(rect.right() - 12.0, themes_y + 22.0),
        ),
    );
    swatches.spacing_mut().item_spacing.x = 6.0;
    for id in ThemeId::ALL {
        let palette = Palette::for_theme(id);
        let (r, resp) = swatches.allocate_exact_size(vec2(22.0, 18.0), Sense::click());
        let selected = app.config.theme == id;
        swatches.painter().rect_filled(
            r,
            widgets::cr(3.0),
            theme::mix(palette.content_bg, palette.accent, 0.22),
        );
        swatches.painter().rect_filled(
            Rect::from_min_max(r.left_top() + vec2(0.0, 0.0), pos2(r.right(), r.top() + 5.0)),
            widgets::cr(3.0),
            theme::mix(palette.accent, Color32::WHITE, 0.25),
        );
        swatches.painter().rect_stroke(
            r,
            widgets::cr(3.0),
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected { palette.accent } else { p.border },
            ),
            StrokeKind::Inside,
        );
        let resp = resp.on_hover_text(id.label());
        if resp.clicked() {
            actions.push(Action::SetTheme(id));
        }
    }
    widgets::text(
        nav.painter(),
        &nav,
        Rect::from_min_max(
            pos2(rect.left() + 14.0, rect.bottom() - 24.0),
            pos2(rect.right() - 12.0, rect.bottom() - 6.0),
        ),
        "VMP · clean-room media player",
        theme::regular(9.5),
        p.text_faint,
        Align2::LEFT_CENTER,
    );
}

fn heading(ui: &mut Ui, icon: Icon, label: &str, open: bool, p: &Palette) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    if hover > 0.0 {
        ui.painter()
            .rect_filled(rect, 0, with_alpha(p.hover, hover * 0.8));
    }
    let tint = p.text_faint;
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(13.0, 13.0)),
        icon,
        tint,
        1.25,
    );
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 30.0, rect.top()),
            pos2(rect.right() - 22.0, rect.bottom()),
        ),
        label,
        theme::bold(9.5),
        tint,
        Align2::LEFT_CENTER,
    );
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(10.0, 10.0)),
        if open { Icon::ChevronDown } else { Icon::ChevronRight },
        p.text_faint,
        1.1,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn hint_row(ui: &mut Ui, text: &str, p: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(pos2(rect.left() + 32.0, rect.top()), pos2(rect.right() - 6.0, rect.bottom())),
        text,
        theme::regular(11.0),
        p.text_faint,
        Align2::LEFT_CENTER,
    );
}

fn nav_row(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    count: Option<usize>,
    selected: bool,
    indent: f32,
    p: &Palette,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 29.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    if selected {
        ui.painter()
            .rect_filled(rect.shrink2(vec2(5.0, 1.0)), widgets::cr(4.0), p.accent_soft);
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(rect.left() + 5.0, rect.center().y - 7.0),
                pos2(rect.left() + 8.0, rect.center().y + 7.0),
            ),
            widgets::cr(2.0),
            p.accent,
        );
    } else if hover > 0.0 {
        ui.painter()
            .rect_filled(rect.shrink2(vec2(5.0, 1.0)), widgets::cr(4.0), with_alpha(p.hover, hover));
    }
    let tint = if selected { p.accent } else { p.text_muted };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(
            pos2(rect.left() + 22.0 + indent, rect.center().y),
            vec2(14.0, 14.0),
        ),
        icon,
        tint,
        1.3,
    );
    let count_text = count.map(|c| if c == 0 { String::new() } else { c.to_string() });
    let count_w = count_text
        .as_ref()
        .map(|c| widgets::measure(ui, c, &theme::mono(9.5)) + 10.0)
        .unwrap_or(0.0);
    widgets::text(
        ui.painter(),
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 33.0 + indent, rect.top()),
            pos2(rect.right() - count_w - 8.0, rect.bottom()),
        ),
        label,
        if selected { theme::bold(12.0) } else { theme::regular(12.0) },
        if selected { p.selected_text } else { p.text },
        Align2::LEFT_CENTER,
    );
    if let Some(count) = count_text {
        if !count.is_empty() {
            widgets::text(
                ui.painter(),
                ui,
                Rect::from_min_max(pos2(rect.right() - count_w, rect.top()), pos2(rect.right() - 9.0, rect.bottom())),
                &count,
                theme::mono(9.5),
                p.text_faint,
                Align2::RIGHT_CENTER,
            );
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Used by the library page to filter by a folder path.
pub fn folder_matches(path: &std::path::Path, folder: &PathBuf) -> bool {
    path.starts_with(folder)
}
