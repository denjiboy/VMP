//! Library browser: header, scanning banner, details table and cover grid.

use std::path::PathBuf;

use egui::{
    Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::VmpApp;
use crate::icons::{self, Icon};
use crate::theme::{self};
use crate::types::{
    Dialog, LayoutMode, LibraryView, MediaKind, Section, SortKey, ToastKind,
};
use crate::ui::actions::Action;
use crate::ui::visualizer;
use crate::ui::{area, with_alpha};
use crate::util::{
    format_count, format_duration, format_long_duration, stable_id_str,
};
use crate::widgets;

pub fn show(app: &mut VmpApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let p = app.palette();
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0, p.content_bg);

    let ids = filtered_ids(app);
    let view = app.config.library_view;
    let overview = is_overview(app, view);
    let detail = detail_kind(app, view);
    let header = header_info(app, &ids, overview);

    let header_h = if detail.is_some() { 144.0 } else { 90.0 };
    let header_rect = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
    paint_header(app, ui, header_rect, &header, &ids, overview, detail, actions);

    let mut top = header_rect.bottom();
    if scan_banner(app, ui, Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), 40.0)), actions) {
        top += 40.0;
    }

    let content = Rect::from_min_max(pos2(rect.left(), top), rect.right_bottom());
    if overview {
        show_overview(app, ui, content, view, actions);
        return;
    }
    show_tracks(app, ui, content, &ids, view, actions);
}

// ---------------------------------------------------------------- header data

struct HeaderData {
    eyebrow: String,
    title: String,
    subtitle: String,
    art: Option<PathBuf>,
    seed: u64,
    back: Option<Action>,
    playlist: Option<u64>,
}

#[derive(Clone, Copy)]
enum DetailKind {
    Album,
    Artist,
    Genre,
    Playlist,
    Folder,
}

fn is_overview(app: &VmpApp, view: LibraryView) -> bool {
    match view {
        LibraryView::Albums => app.ui.album.is_none(),
        LibraryView::Artists => app.ui.artist.is_none(),
        LibraryView::Genres => app.ui.genre.is_none(),
        _ => false,
    }
}

fn detail_kind(app: &VmpApp, view: LibraryView) -> Option<DetailKind> {
    match view {
        LibraryView::Albums if app.ui.album.is_some() => Some(DetailKind::Album),
        LibraryView::Artists if app.ui.artist.is_some() => Some(DetailKind::Artist),
        LibraryView::Genres if app.ui.genre.is_some() => Some(DetailKind::Genre),
        LibraryView::Playlist(id) if app.library.playlist(id).is_some() => Some(DetailKind::Playlist),
        LibraryView::Folder if app.ui.folder.is_some() => Some(DetailKind::Folder),
        _ => None,
    }
}

fn header_info(
    app: &VmpApp,
    ids: &[u64],
    overview: bool,
) -> HeaderData {
    let duration = ids
        .iter()
        .filter_map(|id| app.library.track(*id))
        .map(|t| t.duration)
        .sum::<f64>();
    let search_suffix = if app.ui.search.trim().is_empty() {
        String::new()
    } else {
        format!(" · {} for “{}”", format_count(ids.len(), "result", "results"), app.ui.search.trim())
    };

    match app.config.library_view {
        LibraryView::Songs => HeaderData {
            eyebrow: "LIBRARY · MUSIC".into(),
            title: "All music".into(),
            subtitle: format!(
                "{} · {}{}",
                format_count(ids.len(), "song", "songs"),
                format_long_duration(duration),
                search_suffix
            ),
            art: None,
            seed: 11,
            back: None,
            playlist: None,
        },
        LibraryView::Videos => HeaderData {
            eyebrow: "LIBRARY · VIDEOS".into(),
            title: "All videos".into(),
            subtitle: format!(
                "{} · {}{}",
                format_count(ids.len(), "video", "videos"),
                format_long_duration(duration),
                search_suffix
            ),
            art: None,
            seed: 23,
            back: None,
            playlist: None,
        },
        LibraryView::Albums => {
            if let Some(key) = &app.ui.album {
                if let Some(album) = app.library.album(key) {
                    let year = album.year.map(|y| format!(" · {y}")).unwrap_or_default();
                    return HeaderData {
                        eyebrow: "ALBUMS".into(),
                        title: album.title.clone(),
                        subtitle: format!(
                            "{} · {} track{}{}{}",
                            album.artist,
                            album.track_ids.len(),
                            if album.track_ids.len() == 1 { "" } else { "s" },
                            year,
                            search_suffix
                        ),
                        art: album.art.clone(),
                        seed: stable_id_str(&album.key),
                        back: Some(Action::SelectAlbum(None)),
                        playlist: None,
                    };
                }
            }
            HeaderData {
                eyebrow: "LIBRARY · MUSIC".into(),
                title: "Albums".into(),
                subtitle: format!(
                    "{} · {} songs{}",
                    format_count(app.library.albums.len(), "album", "albums"),
                    ids.len(),
                    search_suffix
                ),
                art: None,
                seed: 5,
                back: None,
                playlist: None,
            }
        }
        LibraryView::Artists => {
            if let Some(key) = &app.ui.artist {
                if let Some(artist) = app.library.artist(key) {
                    return HeaderData {
                        eyebrow: "ARTISTS".into(),
                        title: artist.name.clone(),
                        subtitle: format!(
                            "{} · {} track{}{}",
                            format_count(artist.album_keys.len(), "album", "albums"),
                            artist.track_ids.len(),
                            if artist.track_ids.len() == 1 { "" } else { "s" },
                            search_suffix
                        ),
                        art: artist.art.clone(),
                        seed: stable_id_str(&artist.key),
                        back: Some(Action::SelectArtist(None)),
                        playlist: None,
                    };
                }
            }
            HeaderData {
                eyebrow: "LIBRARY · MUSIC".into(),
                title: "Artists".into(),
                subtitle: format!(
                    "{} · {} songs{}",
                    format_count(app.library.artists.len(), "artist", "artists"),
                    ids.len(),
                    search_suffix
                ),
                art: None,
                seed: 7,
                back: None,
                playlist: None,
            }
        }
        LibraryView::Genres => {
            if let Some(key) = &app.ui.genre {
                if let Some(genre) = app.library.genre(key) {
                    return HeaderData {
                        eyebrow: "GENRES".into(),
                        title: genre.name.clone(),
                        subtitle: format!(
                            "{} · {}{}",
                            format_count(genre.track_ids.len(), "track", "tracks"),
                            format_long_duration(duration),
                            search_suffix
                        ),
                        art: None,
                        seed: stable_id_str(&genre.key),
                        back: Some(Action::SelectGenre(None)),
                        playlist: None,
                    };
                }
            }
            HeaderData {
                eyebrow: "LIBRARY · MUSIC".into(),
                title: "Genres".into(),
                subtitle: format!(
                    "{} · {} songs{}",
                    format_count(app.library.genres.len(), "genre", "genres"),
                    ids.len(),
                    search_suffix
                ),
                art: None,
                seed: 9,
                back: None,
                playlist: None,
            }
        }
        LibraryView::Playlist(id) => {
            let playlist = app.library.playlist(id);
            HeaderData {
                eyebrow: "PLAYLISTS".into(),
                title: playlist
                    .map(|pl| pl.name.clone())
                    .unwrap_or_else(|| "Playlist".into()),
                subtitle: format!(
                    "{} · {}{}",
                    format_count(ids.len(), "track", "tracks"),
                    format_long_duration(duration),
                    search_suffix
                ),
                art: None,
                seed: id,
                back: None,
                playlist: Some(id),
            }
        }
        LibraryView::Folder => {
            let title = app
                .ui
                .folder
                .as_ref()
                .and_then(|f| f.file_name())
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Folders".into());
            HeaderData {
                eyebrow: "FOLDERS".into(),
                title,
                subtitle: format!(
                    "{} · {}{}",
                    format_count(ids.len(), "item", "items"),
                    format_long_duration(duration),
                    search_suffix
                ),
                art: None,
                seed: 3,
                back: app.ui.folder.as_ref().map(|_| Action::SelectFolder(None)),
                playlist: None,
            }
        }
    }
    .tap(|_| {
        let _ = overview;
    })
}

fn paint_header(
    app: &mut VmpApp,
    ui: &mut Ui,
    rect: Rect,
    header: &HeaderData,
    ids: &[u64],
    overview: bool,
    detail: Option<DetailKind>,
    actions: &mut Vec<Action>,
) {
    let p = app.palette();
    let mut head = area(ui, rect);
    theme::vertical_gradient(
        head.painter(),
        rect,
        p.content_bg,
        theme::mix(p.content_bg, p.panel_alt, 0.55),
    );
    head.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.right_bottom()),
        0,
        p.border,
    );

    let art_size = 92.0;
    let has_art = detail.is_some();
    let art_rect = Rect::from_min_size(pos2(rect.left() + 18.0, rect.top() + 35.0), vec2(art_size, art_size));
    let text_left = if has_art { art_rect.right() + 20.0 } else { rect.left() + 20.0 };

    // Eyebrow / back link.
    let eyebrow_rect = Rect::from_min_max(
        pos2(rect.left() + 20.0, rect.top() + 10.0),
        pos2(rect.left() + 380.0, rect.top() + 28.0),
    );
    if let Some(back) = &header.back {
        let resp = head.interact(eyebrow_rect, Id::unique("vmp-back-crumb"), Sense::click());
        let color = if resp.hovered() { p.accent } else { p.text_faint };
        icons::paint(
            head.painter(),
            Rect::from_center_size(pos2(eyebrow_rect.left() + 5.0, eyebrow_rect.center().y), vec2(8.0, 8.0)),
            Icon::ChevronLeft,
            color,
            1.2,
        );
        widgets::text(
            head.painter(),
            &head,
            Rect::from_min_max(pos2(eyebrow_rect.left() + 13.0, eyebrow_rect.top()), eyebrow_rect.right_bottom()),
            &format!("Back to {}", header.eyebrow.to_lowercase()),
            theme::bold(9.5),
            color,
            Align2::LEFT_CENTER,
        );
        if resp.clicked() {
            actions.push(back.clone());
        }
        if resp.hovered() {
            head.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    } else {
        widgets::text(
            head.painter(),
            &head,
            eyebrow_rect,
            &header.eyebrow,
            theme::bold(9.5),
            p.text_faint,
            Align2::LEFT_CENTER,
        );
    }

    // Title and subtitle.
    if has_art {
        widgets::text(
            head.painter(),
            &head,
            Rect::from_min_max(pos2(text_left, rect.top() + 32.0), pos2(rect.right() - 300.0, rect.top() + 64.0)),
            &header.title,
            theme::bold(24.0),
            p.text,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            head.painter(),
            &head,
            Rect::from_min_max(pos2(text_left, rect.top() + 64.0), pos2(rect.right() - 300.0, rect.top() + 84.0)),
            &header.subtitle,
            theme::regular(11.5),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
        let texture = app.ui.art_handle(ui.ctx(), header.art.as_deref());
        widgets::shadow_rect(&head, art_rect, 5.0, p.shadow);
        widgets::paint_art(&mut head, art_rect, texture.as_ref(), header.seed, 5.0, &p);
    } else {
        widgets::text(
            head.painter(),
            &head,
            Rect::from_min_max(pos2(text_left, rect.top() + 29.0), pos2(rect.right() - 330.0, rect.top() + 58.0)),
            &header.title,
            theme::bold(23.0),
            p.text,
            Align2::LEFT_CENTER,
        );
        widgets::text(
            head.painter(),
            &head,
            Rect::from_min_max(pos2(text_left, rect.top() + 57.0), pos2(rect.right() - 330.0, rect.top() + 76.0)),
            &header.subtitle,
            theme::regular(11.5),
            p.text_muted,
            Align2::LEFT_CENTER,
        );
    }

    // Buttons, right aligned.
    let buttons_rect = Rect::from_min_max(
        pos2((rect.right() - 372.0).max(text_left + 120.0), rect.top() + 20.0),
        pos2(rect.right() - 14.0, rect.top() + 58.0),
    );
    let mut right = head.new_child(
        egui::UiBuilder::new()
            .max_rect(buttons_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right.spacing_mut().item_spacing.x = 6.0;
    let compact = rect.width() < 820.0;

    if let Some(id) = header.playlist {
        let kebab = widgets::icon_button(&mut right, Icon::Sort, 30.0, p.text_muted, p.hover, false);
        let kebab = kebab.on_hover_text("Playlist options");
        egui::Popup::menu(&kebab).show(|ui| {
            ui.set_min_width(190.0);
            if ui.button("Play playlist").clicked() {
                let queue = app
                    .library
                    .playlist(id)
                    .map(|pl| pl.track_ids.clone())
                    .unwrap_or_default();
                if !queue.is_empty() {
                    actions.push(Action::Play(queue, 0));
                }
                ui.close();
            }
            if ui.button("Add playlist to queue").clicked() {
                let queue = app
                    .library
                    .playlist(id)
                    .map(|pl| pl.track_ids.clone())
                    .unwrap_or_default();
                actions.push(Action::Enqueue(queue));
                ui.close();
            }
            ui.separator();
            if ui.button("Export as .m3u…").clicked() {
                actions.push(Action::ExportPlaylist(id));
                ui.close();
            }
            if ui.button("Rename…").clicked() {
                actions.push(Action::OpenDialog(Dialog::RenamePlaylist(id)));
                ui.close();
            }
            if ui.button("Delete…").clicked() {
                actions.push(Action::OpenDialog(Dialog::ConfirmDeletePlaylist(id)));
                ui.close();
            }
        });
    }

    if !compact && !overview {
        let layout = app.config.layout;
        if widgets::icon_button(&mut right, Icon::Grid, 30.0, p.text_muted, p.hover, layout == LayoutMode::Tiles).clicked() {
            actions.push(Action::SetLayout(LayoutMode::Tiles));
        }
        if widgets::icon_button(&mut right, Icon::List, 30.0, p.text_muted, p.hover, layout == LayoutMode::Details).clicked() {
            actions.push(Action::SetLayout(LayoutMode::Details));
        }
        let sort = widgets::secondary_button(&mut right, "Sort", Some(Icon::Sort), &p);
        egui::Popup::menu(&sort).show(|ui| {
            ui.set_min_width(170.0);
            for (key, label) in [
                (SortKey::Title, "Title"),
                (SortKey::Artist, "Artist"),
                (SortKey::Album, "Album"),
                (SortKey::Genre, "Genre"),
                (SortKey::Year, "Year"),
                (SortKey::Length, "Length"),
                (SortKey::Added, "Date added"),
                (SortKey::TrackNo, "Track number"),
            ] {
                let selected = app.config.sort.key == key;
                let text = if selected {
                    format!(
                        "{}  {}",
                        label,
                        if app.config.sort.ascending { "↑" } else { "↓" }
                    )
                } else {
                    label.to_string()
                };
                if ui.selectable_label(selected, text).clicked() {
                    actions.push(Action::SetSort(key));
                    ui.close();
                }
            }
        });
    }

    if !compact {
        let target = target_ids(app, ids);
        if widgets::secondary_button(&mut right, "Add to queue", Some(Icon::Playlist), &p).clicked() {
            if target.is_empty() {
                actions.push(Action::Toast("There is nothing to add.".into(), ToastKind::Info));
            } else {
                actions.push(Action::Enqueue(target));
            }
        }
    }

    let target = target_ids(app, ids);
    if widgets::accent_button(&mut right, "Play", Some(Icon::Play), &p).clicked() {
        if target.is_empty() {
            actions.push(Action::Toast("There is nothing to play yet.".into(), ToastKind::Info));
        } else {
            actions.push(Action::Play(target, 0));
        }
    }

    let _ = detail;
}

fn target_ids(app: &VmpApp, ids: &[u64]) -> Vec<u64> {
    if app.ui.selection.is_empty() {
        ids.to_vec()
    } else {
        ids.iter()
            .copied()
            .filter(|id| app.ui.selection.contains(id))
            .collect()
    }
}

fn filtered_ids(app: &VmpApp) -> Vec<u64> {
    let mut ids = app.visible_ids();
    if app.config.library_view == LibraryView::Folder {
        if let Some(folder) = &app.ui.folder {
            ids.retain(|id| {
                app.library
                    .track(*id)
                    .map(|track| track.path.starts_with(folder))
                    .unwrap_or(false)
            });
        }
    }
    ids
}

// ----------------------------------------------------------------- scan banner

fn scan_banner(app: &mut VmpApp, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) -> bool {
    let Some(scan) = &app.scan else {
        return false;
    };
    if !scan.running || app.ui.scan_banner_dismissed {
        return false;
    }
    let done = scan.done;
    let total = scan.total;
    let added = scan.added;
    let updated = scan.updated;
    let failed = scan.failed;
    let p = app.palette();
    let banner = area(ui, rect);
    banner.painter().rect_filled(rect, 0, p.accent_softer);
    banner.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.right_bottom()),
        0,
        p.border,
    );
    let progress = if total > 0 {
        done as f32 / total as f32
    } else {
        0.0
    };
    icons::paint(
        banner.painter(),
        Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(15.0, 15.0)),
        Icon::Sync,
        p.accent,
        1.4,
    );
    widgets::text(
        banner.painter(),
        &banner,
        Rect::from_min_max(pos2(rect.left() + 38.0, rect.top()), pos2(rect.left() + 340.0, rect.bottom())),
        &if total > 0 {
            format!("Scanning library · {} of {} files", done, total)
        } else {
            "Preparing library scan…".to_string()
        },
        theme::bold(11.5),
        p.accent,
        Align2::LEFT_CENTER,
    );
    widgets::text(
        banner.painter(),
        &banner,
        Rect::from_min_max(pos2(rect.left() + 345.0, rect.top()), pos2(rect.right() - 160.0, rect.bottom())),
        &format!("{added} added · {updated} updated · {failed} unreadable"),
        theme::regular(10.5),
        p.text_muted,
        Align2::LEFT_CENTER,
    );
    let bar = Rect::from_min_max(
        pos2(rect.left() + 38.0, rect.bottom() - 4.0),
        pos2(rect.right() - 160.0, rect.bottom() - 2.0),
    );
    banner.painter().rect_filled(bar, 1, with_alpha(p.border, 0.7));
    banner.painter().rect_filled(
        Rect::from_min_max(bar.left_top(), pos2(bar.left() + bar.width() * progress, bar.bottom())),
        1,
        p.accent,
    );
    let cancel_rect = Rect::from_center_size(pos2(rect.right() - 88.0, rect.center().y), vec2(58.0, 24.0));
    let cancel = banner.interact(cancel_rect, Id::unique("vmp-scan-cancel"), Sense::click());
    widgets::text(
        banner.painter(),
        &banner,
        cancel_rect,
        "Cancel",
        theme::regular(10.5),
        if cancel.hovered() { p.danger } else { p.text_muted },
        Align2::CENTER_CENTER,
    );
    if cancel.clicked() {
        actions.push(Action::CancelScan);
    }
    let close_rect = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(22.0, 22.0));
    let close = banner.interact(close_rect, Id::unique("vmp-scan-dismiss"), Sense::click());
    icons::paint(
        banner.painter(),
        close_rect.shrink(6.0),
        Icon::Close,
        if close.hovered() { p.text } else { p.text_faint },
        1.2,
    );
    if close.clicked() {
        app.ui.scan_banner_dismissed = true;
    }
    true
}

// --------------------------------------------------------------------- table

struct TableCols {
    num: Rect,
    title: Rect,
    artist: Rect,
    album: Rect,
    genre: Rect,
    rating: Rect,
    length: Rect,
}

impl TableCols {
    fn new(rect: Rect, video: bool) -> Self {
        let width = rect.width();
        let left = rect.left() + 10.0;
        let right = rect.right() - 8.0;
        let num_w = 30.0;
        let length_w = 52.0;
        let show_rating = width > 560.0;
        let show_genre = width > 820.0;
        let rating_w = if show_rating { 64.0 } else { 0.0 };
        let genre_w = if show_genre { 90.0 } else { 0.0 };
        let length = Rect::from_min_max(pos2(right - length_w, rect.top()), pos2(right, rect.bottom()));
        let rating = Rect::from_min_max(
            pos2(length.left() - 8.0 - rating_w, rect.top()),
            pos2(length.left() - 8.0, rect.bottom()),
        );
        let genre = Rect::from_min_max(
            pos2(rating.left() - 8.0 - genre_w, rect.top()),
            pos2(rating.left() - 8.0, rect.bottom()),
        );
        let main_left = left + num_w;
        let main_right = if show_genre { genre.left() - 8.0 } else { rating.left() - 8.0 };
        let main_w = (main_right - main_left).max(180.0);
        let show_album = width > 610.0;
        let (title_w, artist_w, album_w) = if show_album {
            (
                main_w * 0.40,
                main_w * 0.31,
                main_w * 0.29,
            )
        } else {
            (main_w * 0.62, main_w * 0.38, 0.0)
        };
        let num = Rect::from_min_max(pos2(left, rect.top()), pos2(left + num_w, rect.bottom()));
        let title = Rect::from_min_max(pos2(main_left, rect.top()), pos2(main_left + title_w, rect.bottom()));
        let artist = Rect::from_min_max(pos2(title.right(), rect.top()), pos2(title.right() + artist_w, rect.bottom()));
        let album = if show_album {
            Rect::from_min_max(pos2(artist.right(), rect.top()), pos2(artist.right() + album_w, rect.bottom()))
        } else {
            Rect::from_min_max(pos2(artist.right(), rect.top()), pos2(artist.right(), rect.bottom()))
        };
        let _ = video;
        Self {
            num,
            title,
            artist,
            album,
            genre,
            rating,
            length,
        }
    }
}

fn show_tracks(
    app: &mut VmpApp,
    ui: &mut Ui,
    rect: Rect,
    ids: &[u64],
    view: LibraryView,
    actions: &mut Vec<Action>,
) {
    if app.config.layout == LayoutMode::Tiles && !matches!(view, LibraryView::Albums | LibraryView::Artists | LibraryView::Genres) {
        show_track_tiles(app, ui, rect, ids, actions);
        return;
    }
    let video = matches!(view, LibraryView::Videos);
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), 30.0));
    let cols = TableCols::new(header, video);
    paint_table_header(app, ui, header, &cols, actions);

    let list_rect = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.right_bottom());
    if ids.is_empty() {
        paint_empty(app, ui, list_rect, view, actions);
        return;
    }
    let p = app.palette();
    let current = app.player.current_id();
    let playlists: Vec<(u64, String)> = app
        .library
        .data
        .playlists
        .iter()
        .map(|pl| (pl.id, pl.name.clone()))
        .collect();
    let selection = app.ui.selection.clone();
    let last_selected = app.ui.last_selected;

    let mut list = area(ui, list_rect);
    egui::ScrollArea::vertical()
        .id_salt(("vmp-library-scroll", format!("{view:?}")))
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            ui.set_width(list_rect.width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (index, id) in ids.iter().enumerate() {
                let Some(track) = app.library.track(*id) else {
                    continue;
                };
                let selected = selection.contains(id);
                let is_current = current == Some(*id);
                let width = ui.available_width();
                let (row_rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
                let hover = ui.ctx().animate_bool(response.id, response.hovered());
                let row_cols = TableCols::new(row_rect, video);
                if selected {
                    ui.painter().rect_filled(row_rect, 0, p.selected);
                } else if index % 2 == 1 {
                    ui.painter().rect_filled(row_rect, 0, p.table_stripe);
                }
                if hover > 0.0 && !selected {
                    ui.painter()
                        .rect_filled(row_rect, 0, with_alpha(p.hover, hover));
                }
                if is_current {
                    ui.painter().rect_filled(
                        Rect::from_min_max(row_rect.left_top(), pos2(row_rect.left() + 2.0, row_rect.bottom())),
                        0,
                        p.accent,
                    );
                }

                let text_color = if selected { p.selected_text } else { p.text };
                let muted = if selected { p.selected_text } else { p.text_muted };
                let faint = p.text_faint;

                // Number / play affordance.
                if hover > 0.6 && !is_current {
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(row_cols.num.center(), vec2(12.0, 12.0)),
                        Icon::Play,
                        p.accent,
                        1.2,
                    );
                } else if is_current {
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(row_cols.num.center(), vec2(13.0, 13.0)),
                        if app.player.state == crate::playback::PlaybackState::Playing {
                            Icon::Volume
                        } else {
                            Icon::Pause
                        },
                        p.accent,
                        1.2,
                    );
                } else {
                    widgets::text(
                        ui.painter(),
                        ui,
                        row_cols.num,
                        &(index + 1).to_string(),
                        theme::mono(10.0),
                        faint,
                        Align2::CENTER_CENTER,
                    );
                }

                widgets::text(
                    ui.painter(),
                    ui,
                    row_cols.title,
                    track.display_title(),
                    if is_current { theme::bold(12.0) } else { theme::regular(12.0) },
                    if is_current && !selected { p.accent } else { text_color },
                    Align2::LEFT_CENTER,
                );
                if video {
                    widgets::text(
                        ui.painter(),
                        ui,
                        row_cols.artist,
                        &track
                            .path
                            .parent()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .unwrap_or("—")
                            .to_string(),
                        theme::regular(11.0),
                        muted,
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        row_cols.album,
                        &track.format_label(),
                        theme::regular(11.0),
                        muted,
                        Align2::LEFT_CENTER,
                    );
                } else {
                    widgets::text(
                        ui.painter(),
                        ui,
                        row_cols.artist,
                        track.display_artist(),
                        theme::regular(11.5),
                        muted,
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        row_cols.album,
                        track.display_album(),
                        theme::regular(11.5),
                        muted,
                        Align2::LEFT_CENTER,
                    );
                }
                if row_cols.genre.width() > 2.0 {
                    widgets::text(
                        ui.painter(),
                        ui,
                        row_cols.genre,
                        if video {
                            track.display_genre()
                        } else {
                            track.display_genre()
                        },
                        theme::regular(11.0),
                        muted,
                        Align2::LEFT_CENTER,
                    );
                }
                if row_cols.rating.width() > 2.0 {
                    widgets::star_rating(
                        ui.painter(),
                        Rect::from_center_size(row_cols.rating.center(), vec2(58.0, 12.0)),
                        track.rating,
                        p.warning,
                        with_alpha(faint, 0.65),
                    );
                }
                widgets::text(
                    ui.painter(),
                    ui,
                    row_cols.length,
                    &format_duration(track.duration),
                    theme::mono(10.0),
                    muted,
                    Align2::RIGHT_CENTER,
                );
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        pos2(row_rect.left() + 8.0, row_rect.bottom() - 1.0),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    ),
                    0,
                    with_alpha(p.border, 0.55),
                );

                let album_key = track.album_key();
                let path = track.path.clone();
                let rating = track.rating;
                let title = track.display_title().to_string();
                let artist_name = track.display_artist().to_string();
                let target: Vec<u64> = if selection.contains(id) {
                    selection.iter().copied().collect()
                } else {
                    vec![*id]
                };

                let star_rect = Rect::from_center_size(row_cols.rating.center(), vec2(58.0, 14.0));
                let pointer = response.interact_pointer_pos();
                let over_stars = pointer.map(|p| star_rect.contains(p)).unwrap_or(false);
                if response.clicked() {
                    if over_stars {
                        if let Some(pointer) = pointer {
                            let stars = (((pointer.x - star_rect.left()) / (star_rect.width() / 5.0)).floor() as i32 + 1).clamp(1, 5) as u8;
                            let new_rating = if rating == stars { 0 } else { stars };
                            actions.push(Action::SetRating(*id, new_rating));
                        }
                    } else if pointer.map(|p| row_cols.num.contains(p)).unwrap_or(false) {
                        actions.push(Action::Play(ids.to_vec(), index));
                    } else {
                        let modifiers = ui.input(|i| i.modifiers);
                        if modifiers.shift {
                            app.ui.select_range(ids, *id);
                        } else if modifiers.ctrl || modifiers.command {
                            app.ui.toggle_select(*id);
                        } else {
                            app.ui.select_only(*id);
                        }
                    }
                }
                if response.double_clicked() {
                    actions.push(Action::Play(ids.to_vec(), index));
                }
                if !over_stars {
                    response.clone().on_hover_cursor(CursorIcon::PointingHand);
                }

                response.context_menu(|ui| {
                    ui.set_min_width(190.0);
                    if ui.button("Play now").clicked() {
                        actions.push(Action::PlayOne(*id));
                        ui.close();
                    }
                    if ui.button("Play next").clicked() {
                        actions.push(Action::PlayNext(target.clone()));
                        ui.close();
                    }
                    if ui.button("Add to queue").clicked() {
                        actions.push(Action::Enqueue(target.clone()));
                        ui.close();
                    }
                    if !playlists.is_empty() {
                        ui.menu_button("Add to playlist", |ui| {
                            for (playlist_id, name) in &playlists {
                                if ui.button(name).clicked() {
                                    actions.push(Action::AddToPlaylist(*playlist_id, target.clone()));
                                    ui.close();
                                }
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("Go to album").clicked() {
                        actions.push(Action::SetSection(Section::Library));
                        actions.push(Action::SetView(LibraryView::Albums));
                        actions.push(Action::SelectAlbum(Some(album_key.clone())));
                        ui.close();
                    }
                    if ui.button("Go to artist").clicked() {
                        actions.push(Action::SetSection(Section::Library));
                        actions.push(Action::SetView(LibraryView::Artists));
                        actions.push(Action::SelectArtist(Some(crate::util::normalize_key(&artist_name))));
                        ui.close();
                    }
                    if ui.button("Track information").clicked() {
                        actions.push(Action::TrackInfo(*id));
                        ui.close();
                    }
                    if ui.button("Show in file manager").clicked() {
                        actions.push(Action::Reveal(path.clone()));
                        ui.close();
                    }
                    ui.separator();
                    if let LibraryView::Playlist(playlist_id) = view {
                        if ui.button("Remove from playlist").clicked() {
                            actions.push(Action::RemoveFromPlaylist(playlist_id, target.clone()));
                            ui.close();
                        }
                    }
                    if ui.button("Remove from library").clicked() {
                        actions.push(Action::RemoveTracks(target.clone()));
                        ui.close();
                    }
                });
                let _ = (&title, last_selected);
            }
        });
    let _ = p;
}

fn paint_table_header(
    app: &mut VmpApp,
    ui: &mut Ui,
    rect: Rect,
    cols: &TableCols,
    actions: &mut Vec<Action>,
) {
    let p = app.palette();
    ui.painter().rect_filled(rect, 0, p.table_header);
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.right_bottom()),
        0,
        p.border,
    );
    let video = matches!(app.config.library_view, LibraryView::Videos);
    let entries: [(&Rect, &str, Option<SortKey>); 6] = [
        (&cols.title, "TITLE", Some(SortKey::Title)),
        (&cols.artist, if video { "FOLDER" } else { "ARTIST" }, Some(SortKey::Artist)),
        (&cols.album, if video { "FORMAT" } else { "ALBUM" }, Some(SortKey::Album)),
        (&cols.genre, if video { "GENRE" } else { "GENRE" }, Some(SortKey::Genre)),
        (&cols.length, "LENGTH", Some(SortKey::Length)),
        (&cols.num, "#", Some(SortKey::TrackNo)),
    ];
    for (cell, label, key) in entries {
        if cell.width() < 4.0 {
            continue;
        }
        let selected = key
            .map(|key| app.config.sort.key == key)
            .unwrap_or(false);
        let response = ui.interact(*cell, Id::unique(("vmp-th", label)), Sense::click());
        let mut tint = p.text_faint;
        if response.hovered() {
            tint = p.text_muted;
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let align = if *cell == cols.length || *cell == cols.num {
            Align2::CENTER_CENTER
        } else {
            Align2::LEFT_CENTER
        };
        let label_rect = if *cell == cols.length {
            *cell
        } else {
            Rect::from_min_max(cell.min, pos2(cell.right() - if selected { 14.0 } else { 0.0 }, cell.bottom()))
        };
        widgets::text(
            ui.painter(),
            ui,
            label_rect,
            label,
            theme::bold(9.5),
            if selected { p.accent } else { tint },
            align,
        );
        if selected {
            icons::paint(
                ui.painter(),
                Rect::from_center_size(pos2(cell.right() - 6.0, cell.center().y), vec2(8.0, 8.0)),
                if app.config.sort.ascending { Icon::ChevronUp } else { Icon::ChevronDown },
                p.accent,
                1.1,
            );
        }
        if response.clicked() {
            if let Some(key) = key {
                actions.push(Action::SetSort(key));
            }
        }
    }
}

// ----------------------------------------------------------------------- grid

struct CardData {
    title: String,
    subtitle: String,
    art: Option<PathBuf>,
    seed: u64,
    ids: Vec<u64>,
    open: Action,
}

fn show_overview(app: &mut VmpApp, ui: &mut Ui, rect: Rect, view: LibraryView, actions: &mut Vec<Action>) {
    let mut cards = Vec::new();
    match view {
        LibraryView::Albums => {
            for album in &app.library.albums {
                cards.push(CardData {
                    title: album.title.clone(),
                    subtitle: format!(
                        "{} · {} track{}",
                        album.artist,
                        album.track_ids.len(),
                        if album.track_ids.len() == 1 { "" } else { "s" }
                    ),
                    art: album.art.clone(),
                    seed: stable_id_str(&album.key),
                    ids: album.track_ids.clone(),
                    open: Action::SelectAlbum(Some(album.key.clone())),
                });
            }
        }
        LibraryView::Artists => {
            for artist in &app.library.artists {
                cards.push(CardData {
                    title: artist.name.clone(),
                    subtitle: format!(
                        "{} · {} track{}",
                        format_count(artist.album_keys.len(), "album", "albums"),
                        artist.track_ids.len(),
                        if artist.track_ids.len() == 1 { "" } else { "s" }
                    ),
                    art: artist.art.clone(),
                    seed: stable_id_str(&artist.key),
                    ids: artist.track_ids.clone(),
                    open: Action::SelectArtist(Some(artist.key.clone())),
                });
            }
        }
        LibraryView::Genres => {
            for genre in &app.library.genres {
                cards.push(CardData {
                    title: genre.name.clone(),
                    subtitle: format!(
                        "{} track{}",
                        genre.track_ids.len(),
                        if genre.track_ids.len() == 1 { "" } else { "s" }
                    ),
                    art: None,
                    seed: stable_id_str(&genre.key),
                    ids: genre.track_ids.clone(),
                    open: Action::SelectGenre(Some(genre.key.clone())),
                });
            }
        }
        _ => {}
    }

    if cards.is_empty() {
        paint_empty(app, ui, rect, view, actions);
        return;
    }
    paint_card_grid(app, ui, rect, &cards, actions);
}

fn paint_card_grid(app: &mut VmpApp, ui: &mut Ui, rect: Rect, cards: &[CardData], actions: &mut Vec<Action>) {
    let p = app.palette();
    let mut list = area(ui, rect);
    egui::ScrollArea::vertical()
        .id_salt("vmp-cover-grid")
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let card_w = ((width - 44.0) / 4.0).clamp(118.0, 178.0);
            let gap = 14.0;
            let cols = (((width - 32.0 + gap) / (card_w + gap)).floor() as usize).max(1);
            let art_h = card_w;
            let card_h = art_h + 52.0;
            let row_h = card_h + gap;
            let rows = cards.len().div_ceil(cols);
            let start_x = rect.left() + 18.0;
            let start_y = rect.top() + 14.0;
            for row in 0..rows {
                let (row_rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
                for col in 0..cols {
                    let index = row * cols + col;
                    let Some(card) = cards.get(index) else {
                        break;
                    };
                    let x = start_x + col as f32 * (card_w + gap);
                    let y = row_rect.top() + (start_y - rect.top());
                    let card_rect = Rect::from_min_size(pos2(x, y), vec2(card_w, card_h));
                    let response = ui.interact(card_rect, Id::unique(("vmp-card", index, &card.title)), Sense::click());
                    let hover = ui.ctx().animate_bool(response.id, response.hovered());
                    if hover > 0.0 {
                        ui.painter().rect_filled(
                            card_rect.expand(4.0),
                            widgets::cr(7.0),
                            with_alpha(p.hover, hover * 0.8),
                        );
                    }
                    let art_rect = Rect::from_min_size(card_rect.min, vec2(card_w, art_h));
                    widgets::shadow_rect(ui, art_rect, 5.0, with_alpha(p.shadow, 0.4 + hover * 0.3));
                    let texture = app.ui.art_handle(ui.ctx(), card.art.as_deref());
                    widgets::paint_art(ui, art_rect, texture.as_ref(), card.seed, 5.0, &p);
                    let text_top = art_rect.bottom() + 7.0;
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(pos2(card_rect.left(), text_top), pos2(card_rect.right(), text_top + 17.0)),
                        &card.title,
                        theme::bold(12.0),
                        p.text,
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(pos2(card_rect.left(), text_top + 15.0), pos2(card_rect.right(), text_top + 32.0)),
                        &card.subtitle,
                        theme::regular(10.5),
                        p.text_muted,
                        Align2::LEFT_CENTER,
                    );
                    let play_center = pos2(art_rect.center().x, art_rect.center().y);
                    if hover > 0.05 {
                        ui.painter().circle_filled(
                            play_center,
                            21.0,
                            with_alpha(Color32::BLACK, 0.36 * hover),
                        );
                        ui.painter().circle_filled(
                            play_center,
                            17.0 * hover.max(0.4),
                            with_alpha(p.accent, 0.92 * hover),
                        );
                        icons::paint(
                            ui.painter(),
                            Rect::from_center_size(play_center, vec2(15.0, 15.0)),
                            Icon::Play,
                            with_alpha(Color32::WHITE, hover),
                            1.4,
                        );
                    }
                    let over_play = response
                        .hover_pos()
                        .map(|pos| (pos - play_center).length() < 22.0)
                        .unwrap_or(false);
                    if response.clicked() {
                        if over_play {
                            actions.push(Action::Play(card.ids.clone(), 0));
                        } else {
                            actions.push(card.open.clone());
                        }
                    }
                    if response.double_clicked() {
                        actions.push(Action::Play(card.ids.clone(), 0));
                    }
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let ids = card.ids.clone();
                    let title = card.title.clone();
                    response.context_menu(|ui| {
                        ui.set_min_width(170.0);
                        if ui.button("Play").clicked() {
                            actions.push(Action::Play(ids.clone(), 0));
                            ui.close();
                        }
                        if ui.button("Add to queue").clicked() {
                            actions.push(Action::Enqueue(ids.clone()));
                            ui.close();
                        }
                        if ui.button("Play next").clicked() {
                            actions.push(Action::PlayNext(ids.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(format!("Open {title}")).clicked() {
                            actions.push(card.open.clone());
                            ui.close();
                        }
                    });
                }
            }
            ui.add_space(14.0);
        });
}

fn show_track_tiles(app: &mut VmpApp, ui: &mut Ui, rect: Rect, ids: &[u64], actions: &mut Vec<Action>) {
    let p = app.palette();
    let current = app.player.current_id();
    let mut tiles: Vec<(u64, String, String, PathBuf, Option<PathBuf>, f64)> = Vec::new();
    for id in ids {
        if let Some(track) = app.library.track(*id) {
            tiles.push((
                *id,
                track.display_title().to_string(),
                track.display_artist().to_string(),
                track.path.clone(),
                track.art.clone(),
                track.duration,
            ));
        }
    }
    if tiles.is_empty() {
        paint_empty(app, ui, rect, app.config.library_view, actions);
        return;
    }
    let mut list = area(ui, rect);
    egui::ScrollArea::vertical()
        .id_salt("vmp-track-tiles")
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let card_w = ((width - 44.0) / 4.0).clamp(118.0, 178.0);
            let gap = 14.0;
            let cols = (((width - 32.0 + gap) / (card_w + gap)).floor() as usize).max(1);
            let card_h = card_w + 52.0;
            let row_h = card_h + gap;
            let rows = tiles.len().div_ceil(cols);
            let start_x = rect.left() + 18.0;
            let start_y = rect.top() + 14.0;
            for row in 0..rows {
                let (row_rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
                for col in 0..cols {
                    let index = row * cols + col;
                    let Some((id, title, artist, path, art, duration)) = tiles.get(index) else {
                        break;
                    };
                    let x = start_x + col as f32 * (card_w + gap);
                    let y = row_rect.top() + (start_y - rect.top());
                    let card_rect = Rect::from_min_size(pos2(x, y), vec2(card_w, card_h));
                    let selected = app.ui.selection.contains(id);
                    let response = ui.interact(card_rect, Id::unique(("vmp-tile", id)), Sense::click());
                    let hover = ui.ctx().animate_bool(response.id, response.hovered());
                    if selected {
                        ui.painter().rect_filled(card_rect.expand(4.0), widgets::cr(7.0), p.accent_soft);
                        ui.painter().rect_stroke(
                            card_rect.expand(4.0),
                            widgets::cr(7.0),
                            Stroke::new(1.0, p.accent),
                            StrokeKind::Inside,
                        );
                    } else if hover > 0.0 {
                        ui.painter().rect_filled(
                            card_rect.expand(4.0),
                            widgets::cr(7.0),
                            with_alpha(p.hover, hover * 0.8),
                        );
                    }
                    let art_rect = Rect::from_min_size(card_rect.min, vec2(card_w, card_w));
                    widgets::shadow_rect(ui, art_rect, 5.0, with_alpha(p.shadow, 0.4));
                    let texture = app.ui.art_handle(ui.ctx(), art.as_deref());
                    widgets::paint_art(ui, art_rect, texture.as_ref(), *id, 5.0, &p);
                    if current == Some(*id) {
                        ui.painter().rect_stroke(
                            art_rect,
                            widgets::cr(5.0),
                            Stroke::new(2.0, p.accent),
                            StrokeKind::Inside,
                        );
                    }
                    let text_top = art_rect.bottom() + 7.0;
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(pos2(card_rect.left(), text_top), pos2(card_rect.right() - 26.0, text_top + 17.0)),
                        title,
                        if current == Some(*id) { theme::bold(12.0) } else { theme::regular(12.0) },
                        if current == Some(*id) { p.accent } else { p.text },
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(pos2(card_rect.left(), text_top + 15.0), pos2(card_rect.right() - 26.0, text_top + 32.0)),
                        artist,
                        theme::regular(10.5),
                        p.text_muted,
                        Align2::LEFT_CENTER,
                    );
                    widgets::text(
                        ui.painter(),
                        ui,
                        Rect::from_min_max(pos2(card_rect.right() - 28.0, text_top), card_rect.max),
                        &format_duration(*duration),
                        theme::mono(9.0),
                        p.text_faint,
                        Align2::RIGHT_TOP,
                    );
                    let play_center = pos2(art_rect.center().x, art_rect.center().y);
                    if hover > 0.05 {
                        ui.painter().circle_filled(play_center, 19.0, with_alpha(Color32::BLACK, 0.35 * hover));
                        ui.painter().circle_filled(play_center, 16.0, with_alpha(p.accent, 0.94 * hover));
                        icons::paint(
                            ui.painter(),
                            Rect::from_center_size(play_center, vec2(14.0, 14.0)),
                            Icon::Play,
                            with_alpha(Color32::WHITE, hover),
                            1.4,
                        );
                    }
                    let over_play = response
                        .hover_pos()
                        .map(|pos| (pos - play_center).length() < 21.0)
                        .unwrap_or(false);
                    if response.clicked() {
                        if over_play {
                            actions.push(Action::Play(ids.to_vec(), index));
                        } else {
                            let modifiers = ui.input(|i| i.modifiers);
                            if modifiers.shift {
                                app.ui.select_range(ids, *id);
                            } else if modifiers.ctrl || modifiers.command {
                                app.ui.toggle_select(*id);
                            } else {
                                app.ui.select_only(*id);
                            }
                        }
                    }
                    if response.double_clicked() {
                        actions.push(Action::Play(ids.to_vec(), index));
                    }
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let track_id = *id;
                    let path = path.clone();
                    response.context_menu(|ui| {
                        ui.set_min_width(180.0);
                        if ui.button("Play now").clicked() {
                            actions.push(Action::PlayOne(track_id));
                            ui.close();
                        }
                        if ui.button("Add to queue").clicked() {
                            actions.push(Action::Enqueue(vec![track_id]));
                            ui.close();
                        }
                        if ui.button("Track information").clicked() {
                            actions.push(Action::TrackInfo(track_id));
                            ui.close();
                        }
                        if ui.button("Show in file manager").clicked() {
                            actions.push(Action::Reveal(path.clone()));
                            ui.close();
                        }
                    });
                }
            }
            ui.add_space(14.0);
        });
}

// ----------------------------------------------------------------- empty state

fn paint_empty(app: &mut VmpApp, ui: &mut Ui, rect: Rect, view: LibraryView, actions: &mut Vec<Action>) {
    let p = app.palette();
    let mut empty = area(ui, rect);
    let center = pos2(rect.center().x, rect.top() + rect.height() * 0.40);
    let time = ui.ctx().input(|i| i.time) as f32;
    let width = rect.width().min(420.0);
    visualizer::idle_wave(
        empty.painter(),
        Rect::from_center_size(pos2(center.x, center.y + 54.0), vec2(width, 46.0)),
        time,
        with_alpha(p.accent, 0.22),
    );
    icons::paint(
        empty.painter(),
        Rect::from_center_size(pos2(center.x, center.y - 28.0), vec2(48.0, 48.0)),
        match view {
            LibraryView::Videos => Icon::Film,
            LibraryView::Albums => Icon::Disc,
            LibraryView::Artists => Icon::Person,
            LibraryView::Genres => Icon::Tag,
            LibraryView::Playlist(_) => Icon::Playlist,
            LibraryView::Folder => Icon::Folder,
            LibraryView::Songs => Icon::MusicNote,
        },
        with_alpha(p.accent, 0.55),
        1.8,
    );
    let library_empty = app.library.tracks().is_empty();
    let (title, subtitle) = if !app.ui.search.trim().is_empty() {
        (
            format!("No results for “{}”", app.ui.search.trim()),
            "Try a different title, artist, album or genre.".to_string(),
        )
    } else if library_empty {
        (
            "Your library is empty".to_string(),
            "Add a music folder or drop files here to get started.".to_string(),
        )
    } else if let LibraryView::Playlist(_) = view {
        (
            "This playlist is empty".to_string(),
            "Add songs from your library with the right-click menu.".to_string(),
        )
    } else {
        (
            "Nothing to show".to_string(),
            "Choose another category or add media to your library.".to_string(),
        )
    };
    widgets::text(
        empty.painter(),
        &empty,
        Rect::from_center_size(pos2(center.x, center.y + 20.0), vec2(rect.width() - 60.0, 26.0)),
        &title,
        theme::bold(18.0),
        p.text,
        Align2::CENTER_CENTER,
    );
    widgets::text_wrapped(
        empty.painter(),
        &empty,
        Rect::from_center_size(pos2(center.x, center.y + 80.0), vec2(420.0f32.min(rect.width() - 80.0), 40.0)),
        &subtitle,
        theme::regular(11.5),
        p.text_muted,
        Align2::CENTER_CENTER,
    );

    let buttons = if !app.ui.search.trim().is_empty() {
        vec![("Clear search", Icon::Close, 0u8)]
    } else if library_empty {
        vec![("Add music folder", Icon::Plus, 1u8), ("Add files", Icon::MusicNote, 2u8)]
    } else {
        vec![("Add music folder", Icon::Plus, 1u8), ("Open all music", Icon::MusicNote, 3u8)]
    };
    let total_w = buttons.len() as f32 * 145.0;
    let mut row = crate::ui::row_area(
        &mut empty,
        Rect::from_center_size(pos2(center.x, center.y + 136.0), vec2(total_w, 32.0)),
    );
    row.spacing_mut().item_spacing.x = 8.0;
    for (label, icon, kind) in buttons {
        let clicked = if kind == 0 {
            widgets::secondary_button(&mut row, label, Some(icon), &p).clicked()
        } else {
            widgets::accent_button(&mut row, label, Some(icon), &p).clicked()
        };
        if clicked {
            match kind {
                0 => app.ui.search.clear(),
                1 => actions.push(Action::AddFolder(MediaKind::Audio)),
                2 => app.request_add_files(),
                3 => actions.push(Action::SetView(LibraryView::Songs)),
                _ => {}
            }
        }
    }
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl<T> Tap for T {}
