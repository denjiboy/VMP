//! The application object: owns the library, player, configuration, background
//! jobs and the UI state, and applies deferred actions after each frame.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{Context, Rect, pos2, vec2};

use crate::config::{AppPaths, Config};
use crate::media::library::Library;
use crate::media::models::Track;
use crate::media::scan::{ScanEvent, ScanOptions, spawn_scan};
use crate::playback::{PlaybackState, Player, PlayerEvent};
use crate::platform;
use crate::share::ShareServer;
use crate::skin;
use crate::sync::SyncJob;
use crate::theme::{self, Palette};
use crate::types::{
    Dialog, LibraryView, MediaKind, Section, ToastKind,
};
use crate::ui::actions::Action;
use crate::ui::state::{NavSnapshot, UiState};
use crate::util::{
    canonical_or_original, is_audio_ext, is_video_ext, local_ip,
};

#[derive(Debug, Clone, Default)]
pub struct AppArgs {
    pub play: Option<PathBuf>,
    pub compact: bool,
    pub demo: bool,
    pub skins: bool,
}

pub struct ScanState {
    rx: Receiver<ScanEvent>,
    cancel: Arc<AtomicBool>,
    pub total: usize,
    pub done: usize,
    pub added: usize,
    pub updated: usize,
    pub failed: usize,
    pub running: bool,
    pub started_at: Instant,
    pub last_warning: Option<String>,
    pub pending_rebuild: bool,
}

#[derive(Debug, Clone, Copy)]
enum FolderPick {
    AddMusic,
    AddVideo,
    SyncDestination,
}

pub struct VmpApp {
    pub paths: AppPaths,
    pub config: Config,
    pub library: Library,
    pub player: Player,
    pub ui: UiState,
    pub scan: Option<ScanState>,
    pub share: Option<ShareServer>,
    pub share_error: Option<String>,
    pub sync: Option<SyncJob>,
    pub sync_error: Option<String>,
    folder_pick: Option<(FolderPick, Receiver<Option<PathBuf>>)>,
    media_pick: Option<Receiver<Vec<PathBuf>>>,
    playlist_pick: Option<Receiver<Option<PathBuf>>>,
    save_pick: Option<(u64, Receiver<Option<PathBuf>>)>,
    skin_pick: Option<Receiver<Option<PathBuf>>>,
    pending_play: Option<PathBuf>,
    last_save: Instant,
    last_viz: Instant,
    config_dirty: bool,
    /// Frames to ignore while the native window is being resized back from
    /// skin mode, so the skin dimensions are never stored as the normal size.
    skin_window_grace: u8,
    /// Set once the native window has been resized to the active skin.
    skin_window_ready: bool,
    pub demo: bool,
    pub started_at: Instant,
    title_cache: String,
}

impl VmpApp {
    pub fn new(ctx: &Context, paths: AppPaths, args: AppArgs) -> Self {
        let config = Config::load(&paths);
        let mut library = Library::load(&paths);
        library.rebuild_groups();
        let player = Player::new(
            config.volume,
            config.muted,
            config.shuffle,
            config.repeat,
            config.eq,
        );
        let mut ui = UiState::new(config.show_playlist, args.compact);
        ui.normal_size = vec2(config.window_size[0], config.window_size[1]);
        ui.last_theme = config.theme;
        ui.last_viz_kind = config.visualization;

        let mut app = Self {
            paths,
            config,
            library,
            player,
            ui,
            scan: None,
            share: None,
            share_error: None,
            sync: None,
            sync_error: None,
            folder_pick: None,
            media_pick: None,
            playlist_pick: None,
            save_pick: None,
            skin_pick: None,
            pending_play: args.play.clone(),
            last_save: Instant::now(),
            last_viz: Instant::now(),
            config_dirty: false,
            skin_window_grace: 0,
            skin_window_ready: false,
            demo: args.demo,
            started_at: Instant::now(),
            title_cache: String::new(),
        };

        if let Some(path) = &args.play {
            app.ensure_folder_for(path);
        }

        if app.demo {
            app.config.section = Section::NowPlaying;
            app.config.show_playlist = true;
            app.ui.show_playlist = true;
            app.config.first_run = false;
        }

        let snapshot = app.nav_snapshot();
        app.ui.history.push(snapshot);
        app.ui.history_index = 0;

        if app.config.all_folders().next().is_some() {
            app.start_scan(ctx);
        } else if app.config.first_run {
            app.ui.toast(
                "Welcome to VMP. Add a music folder to build your library.",
                ToastKind::Info,
            );
        }

        app.refresh_skins();
        app.load_configured_skin(ctx);
        if args.skins {
            app.ui.dialog = Some(Dialog::Skins);
        }

        app
    }

    fn load_configured_skin(&mut self, ctx: &Context) {
        if self.ui.compact || self.demo {
            return;
        }
        let Some(path) = self.config.skin.clone() else {
            return;
        };
        if !path.is_file() {
            self.config.skin = None;
            self.mark_config_dirty();
            return;
        }
        match skin::ActiveSkin::load(ctx, &path) {
            Ok(active) => {
                log::info!("loaded skin “{}” from {}", active.name, path.display());
                self.ui.skin = Some(active);
            }
            Err(err) => {
                log::warn!("could not load skin {}: {err}", path.display());
                self.ui.skin_error = Some(err.clone());
                self.ui.toast(
                    format!("Could not load skin: {err}"),
                    ToastKind::Error,
                );
                self.config.skin = None;
                self.mark_config_dirty();
            }
        }
    }

    /// Loads a skin and switches the window into skin mode.
    pub fn apply_skin(&mut self, ctx: &Context, path: PathBuf) {
        match skin::ActiveSkin::load(ctx, &path) {
            Ok(active) => {
                let name = active.name.clone();
                self.ui.skin = Some(active);
                self.ui.skin_error = None;
                self.config.skin = Some(path);
                self.mark_config_dirty();
                self.enter_skin_window(ctx);
                self.ui.toast(
                    format!("Skin applied: {name}. Double-click the top of the skin to return."),
                    ToastKind::Success,
                );
            }
            Err(err) => {
                self.ui.skin_error = Some(err.clone());
                self.ui.toast(
                    format!("Could not load skin: {err}"),
                    ToastKind::Error,
                );
            }
        }
    }

    /// Leaves skin mode and returns to the standard player chrome.
    pub fn exit_skin(&mut self, ctx: &Context) {
        log::info!("leaving skin mode");
        self.ui.skin = None;
        if self.config.skin.take().is_some() {
            self.mark_config_dirty();
        }
        if !self.ui.compact {
            self.skin_window_grace = 2;
            ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(900.0, 560.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.ui.normal_size));
        }
    }

    /// A WMP skin is shown in its own borderless window: no standard chrome,
    /// no letterboxing. Keep the scale the skin had in the normal window so
    /// switching in and out is visually stable, then size the window to the
    /// artwork itself.
    fn enter_skin_window(&mut self, ctx: &Context) {
        if self.ui.compact || self.ui.fullscreen_video {
            return;
        }
        let Some(skin) = self.ui.skin.as_ref() else {
            return;
        };
        let reference = vec2(
            self.ui.normal_size.x.max(320.0),
            self.ui.normal_size.y.max(240.0),
        );
        let scale = (reference.x / skin.width.max(1.0))
            .min(reference.y / skin.height.max(1.0))
            .max(0.2);
        let target = vec2(
            (skin.width * scale).round().max(96.0),
            (skin.height * scale).round().max(64.0),
        );
        let centered = ctx
            .input(|i| i.viewport().inner_rect)
            .map(|rect| rect.center());
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        }
        if let Some(center) = centered {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                center - target * 0.5,
            ));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(1.0, 1.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
        self.skin_window_grace = 2;
        self.skin_window_ready = true;
    }

    pub fn refresh_skins(&mut self) {
        self.ui.skins = skin::discover(&self.paths);
    }

    pub fn palette(&self) -> Palette {
        Palette::for_theme(self.config.theme)
    }

    pub fn now_playing_dark(&self) -> bool {
        matches!(self.config.section, Section::NowPlaying)
    }

    pub fn nav_snapshot(&self) -> NavSnapshot {
        NavSnapshot {
            section: self.config.section,
            view: self.config.library_view,
            album: self.ui.album.clone(),
            artist: self.ui.artist.clone(),
            genre: self.ui.genre.clone(),
            folder: self.ui.folder.clone(),
        }
    }

    fn push_history(&mut self) {
        let snapshot = self.nav_snapshot();
        if self.ui.history.get(self.ui.history_index) == Some(&snapshot) {
            return;
        }
        self.ui.history.truncate(self.ui.history_index + 1);
        self.ui.history.push(snapshot);
        self.ui.history_index = self.ui.history.len().saturating_sub(1);
    }

    pub fn can_go_back(&self) -> bool {
        self.ui.history_index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.ui.history_index + 1 < self.ui.history.len()
    }

    pub fn go_back(&mut self) {
        if self.ui.history_index == 0 {
            return;
        }
        self.ui.history_index -= 1;
        self.restore_history();
    }

    pub fn go_forward(&mut self) {
        if self.ui.history_index + 1 >= self.ui.history.len() {
            return;
        }
        self.ui.history_index += 1;
        self.restore_history();
    }

    fn restore_history(&mut self) {
        let Some(snapshot) = self.ui.history.get(self.ui.history_index).cloned() else {
            return;
        };
        self.config.section = snapshot.section;
        self.config.library_view = snapshot.view;
        self.ui.album = snapshot.album;
        self.ui.artist = snapshot.artist;
        self.ui.genre = snapshot.genre;
        self.ui.folder = snapshot.folder;
        self.ui.selection.clear();
    }

    pub fn visible_ids(&self) -> Vec<u64> {
        self.library.ids_for_view(
            self.config.library_view,
            self.config.sort,
            &self.ui.search,
            self.ui.album.as_deref(),
            self.ui.artist.as_deref(),
            self.ui.genre.as_deref(),
        )
    }

    fn ensure_folder_for(&mut self, path: &Path) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let kind = if is_video_ext(&ext) {
            MediaKind::Video
        } else if is_audio_ext(&ext) {
            MediaKind::Audio
        } else {
            return;
        };
        if let Some(parent) = path.parent() {
            self.config
                .add_folder(kind, canonical_or_original(parent));
            self.config_dirty = true;
        }
    }

    // ----------------------------------------------------------------- scanning

    pub fn start_scan(&mut self, ctx: &Context) {
        if let Some(old) = &self.scan {
            old.cancel.store(true, Ordering::Relaxed);
        }
        let mut folders = Vec::new();
        for folder in &self.config.music_folders {
            folders.push((folder.clone(), MediaKind::Audio));
        }
        for folder in &self.config.video_folders {
            folders.push((folder.clone(), MediaKind::Video));
        }
        if folders.is_empty() {
            self.ui.toast("No media folders configured yet.", ToastKind::Info);
            return;
        }

        let existing = self
            .library
            .tracks()
            .iter()
            .map(|track| (track.id, track.clone()))
            .collect();
        let options = ScanOptions {
            folders,
            existing,
            art_dir: self.paths.art_dir.clone(),
            make_video_thumbnails: true,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        spawn_scan(options, tx, Arc::clone(&cancel));
        self.scan = Some(ScanState {
            rx,
            cancel,
            total: 0,
            done: 0,
            added: 0,
            updated: 0,
            failed: 0,
            running: true,
            started_at: Instant::now(),
            last_warning: None,
            pending_rebuild: false,
        });
        self.ui.scan_banner_dismissed = false;
        self.config.first_run = false;
        ctx.request_repaint();
    }

    pub fn cancel_scan(&mut self) {
        if let Some(scan) = &self.scan {
            scan.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn poll_scan(&mut self, ctx: &Context) {
        let Some(scan) = &mut self.scan else {
            return;
        };
        let mut finished = None;
        loop {
            match scan.rx.try_recv() {
                Ok(ScanEvent::Started { total }) => {
                    scan.total = total;
                }
                Ok(ScanEvent::Track { track, is_new }) => {
                    if is_new {
                        scan.added += 1;
                    }
                    self.library.upsert_track(*track);
                    scan.pending_rebuild = true;
                }
                Ok(ScanEvent::Progress {
                    done,
                    total,
                    added,
                    updated,
                    failed,
                }) => {
                    scan.done = done;
                    scan.total = total;
                    scan.added = added;
                    scan.updated = updated;
                    scan.failed = failed;
                }
                Ok(ScanEvent::Warning(message)) => {
                    scan.last_warning = Some(message);
                }
                Ok(ScanEvent::Finished {
                    added,
                    updated,
                    failed,
                    cancelled,
                    ..
                }) => {
                    scan.running = false;
                    finished = Some((added, updated, failed, cancelled));
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    scan.running = false;
                    finished = Some((scan.added, scan.updated, scan.failed, false));
                    break;
                }
            }
        }

        if scan.pending_rebuild {
            self.library.rebuild_groups();
            scan.pending_rebuild = false;
        }

        if let Some((added, updated, failed, cancelled)) = finished {
            let removed = self.library.remove_missing_on_disk();
            self.library.rebuild_groups();
            let _ = self.library.save();
            let message = if cancelled {
                "Library scan cancelled.".to_string()
            } else if added == 0 && updated == 0 && removed == 0 {
                format!("Library is up to date ({} items).", self.library.tracks().len())
            } else {
                let mut parts = Vec::new();
                if added > 0 {
                    parts.push(format!("{added} added"));
                }
                if updated > 0 {
                    parts.push(format!("{updated} updated"));
                }
                if removed > 0 {
                    parts.push(format!("{removed} removed"));
                }
                if failed > 0 {
                    parts.push(format!("{failed} unreadable"));
                }
                format!("Library updated: {}", parts.join(", "))
            };
            self.ui.toast(
                message,
                if failed > 0 {
                    ToastKind::Info
                } else {
                    ToastKind::Success
                },
            );
            self.try_pending_play(ctx);
            // The sender is dropped when the scanner thread exits, so the
            // receiver would report `Disconnected` on every later tick. Drop
            // the finished scan state to avoid re-emitting the summary toast.
            self.scan = None;
        }

        if let Some(scan) = &self.scan {
            if scan.running {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
    }

    fn try_pending_play(&mut self, ctx: &Context) {
        let Some(path) = self.pending_play.clone() else {
            return;
        };
        if self
            .scan
            .as_ref()
            .map(|scan| scan.running)
            .unwrap_or(false)
        {
            return;
        }
        let canonical = canonical_or_original(&path);
        let Some(track) = self
            .library
            .track_by_path(&canonical)
            .or_else(|| self.library.track_by_path(&path))
            .cloned()
        else {
            return;
        };
        self.pending_play = None;
        let ids: Vec<u64> = self
            .library
            .tracks()
            .iter()
            .filter(|t| t.kind == track.kind)
            .map(|t| t.id)
            .collect();
        if let Some(index) = ids.iter().position(|id| *id == track.id) {
            self.player.set_queue(ctx, ids, index, &self.library);
            self.config.last_track = Some(track.id);
        }
    }

    // ------------------------------------------------------------------ actions

    pub fn apply_actions(&mut self, ctx: &Context, actions: Vec<Action>) {
        for action in actions {
            self.apply_action(ctx, action);
        }
    }

    pub fn apply_action(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::SetSection(section) => {
                if self.config.section != section {
                    self.config.section = section;
                    self.ui.album = None;
                    self.ui.artist = None;
                    self.ui.genre = None;
                    self.ui.selection.clear();
                    self.push_history();
                    self.config_dirty = true;
                }
            }
            Action::SetView(view) => {
                if self.config.library_view != view {
                    self.config.library_view = view;
                    self.ui.album = None;
                    self.ui.artist = None;
                    self.ui.genre = None;
                    self.ui.folder = None;
                    self.ui.selection.clear();
                    self.ui.search.clear();
                    self.push_history();
                    self.config_dirty = true;
                }
            }
            Action::SelectAlbum(key) => {
                self.ui.album = key;
                self.ui.selection.clear();
                self.push_history();
            }
            Action::SelectArtist(key) => {
                self.ui.artist = key;
                self.ui.selection.clear();
                self.push_history();
            }
            Action::SelectGenre(key) => {
                self.ui.genre = key;
                self.ui.selection.clear();
                self.push_history();
            }
            Action::SelectFolder(folder) => {
                self.ui.folder = folder;
                self.ui.selection.clear();
                self.push_history();
            }
            Action::Play(ids, index) => {
                if !ids.is_empty() {
                    self.player.set_queue(ctx, ids, index, &self.library);
                    self.ui.seek_preview = None;
                    self.ui.pending_scroll_playing = true;
                    self.config.last_track = self.player.current_id();
                    self.config_dirty = true;
                }
            }
            Action::PlayOne(id) => {
                self.player.set_queue(ctx, vec![id], 0, &self.library);
                self.ui.seek_preview = None;
                self.config.last_track = Some(id);
            }
            Action::Enqueue(ids) => {
                let count = ids.len();
                self.player.enqueue(ids);
                self.ui.toast(
                    format!("Added {count} to the queue."),
                    ToastKind::Success,
                );
            }
            Action::PlayNext(ids) => {
                for id in ids.into_iter().rev() {
                    self.player.play_next(id);
                }
                self.ui.toast("Queued to play next.", ToastKind::Success);
            }
            Action::TogglePlay => self.player.toggle(ctx, &self.library),
            Action::Stop => {
                self.player.stop();
                self.config.last_position = 0.0;
            }
            Action::Next => self.player.next(ctx, &self.library),
            Action::Previous => self.player.previous(ctx, &self.library),
            Action::Seek(position) => {
                self.player.seek(ctx, position, &self.library);
                self.config.last_position = position;
            }
            Action::SeekRelative(delta) => {
                self.player.seek_relative(ctx, delta, &self.library);
            }
            Action::SetVolume(volume) => {
                self.player.set_volume(volume);
                self.config.volume = volume;
                self.config.muted = false;
                self.player.muted = false;
                self.config_dirty = true;
            }
            Action::ToggleMute => {
                self.player.toggle_mute();
                self.config.muted = self.player.muted;
                self.config_dirty = true;
            }
            Action::ToggleShuffle => {
                self.player.shuffle = !self.player.shuffle;
                self.config.shuffle = self.player.shuffle;
                self.ui.toast(
                    if self.player.shuffle {
                        "Shuffle on"
                    } else {
                        "Shuffle off"
                    },
                    ToastKind::Info,
                );
                self.config_dirty = true;
            }
            Action::CycleRepeat => {
                self.player.repeat = self.player.repeat.next();
                self.config.repeat = self.player.repeat;
                let label = match self.player.repeat {
                    crate::types::RepeatMode::Off => "Repeat off",
                    crate::types::RepeatMode::All => "Repeat all",
                    crate::types::RepeatMode::One => "Repeat one",
                };
                self.ui.toast(label, ToastKind::Info);
                self.config_dirty = true;
            }
            Action::SetSort(key) => {
                self.config.sort.toggle(key);
                self.config_dirty = true;
            }
            Action::SetLayout(layout) => {
                self.config.layout = layout;
                self.config_dirty = true;
            }
            Action::SetVisualization(kind) => {
                self.config.visualization = kind;
                self.ui.last_viz_kind = kind;
                self.config_dirty = true;
            }
            Action::SetTheme(theme_id) => {
                self.config.theme = theme_id;
                self.ui.last_theme = theme_id;
                theme::apply(ctx, theme_id);
                self.config_dirty = true;
            }
            Action::OpenDialog(dialog) => {
                let prefill = match &dialog {
                    Dialog::RenamePlaylist(id) => self
                        .library
                        .playlist(*id)
                        .map(|playlist| playlist.name.clone()),
                    Dialog::TrackInfo(id) => self
                        .library
                        .track(*id)
                        .map(|track| track.display_title().to_string()),
                    _ => None,
                };
                self.ui.open_dialog(dialog, prefill.as_deref());
            }
            Action::CreatePlaylist(name) => {
                let id = self.library.create_playlist(&name);
                self.config.library_view = LibraryView::Playlist(id);
                self.ui.album = None;
                self.ui.selection.clear();
                self.push_history();
                self.ui.close_dialog();
                self.ui.toast("Playlist created.", ToastKind::Success);
                let _ = self.library.save();
            }
            Action::RenamePlaylist(id, name) => {
                self.library.rename_playlist(id, &name);
                self.ui.close_dialog();
                let _ = self.library.save();
            }
            Action::DeletePlaylist(id) => {
                self.library.delete_playlist(id);
                if self.config.library_view == LibraryView::Playlist(id) {
                    self.config.library_view = LibraryView::Songs;
                }
                self.ui.close_dialog();
                self.ui.toast("Playlist deleted.", ToastKind::Info);
                let _ = self.library.save();
            }
            Action::AddToPlaylist(id, ids) => {
                let count = ids.len();
                self.library.add_to_playlist(id, &ids);
                self.ui.close_dialog();
                self.ui.toast(
                    format!("Added {count} track(s) to the playlist."),
                    ToastKind::Success,
                );
                let _ = self.library.save();
            }
            Action::RemoveFromPlaylist(id, ids) => {
                self.library.remove_from_playlist(id, &ids);
                self.ui.selection.clear();
                self.ui.toast("Removed from playlist.", ToastKind::Info);
                let _ = self.library.save();
            }
            Action::ImportPlaylist => {
                self.playlist_pick = Some(platform::spawn_playlist_pick());
            }
            Action::ExportPlaylist(id) => {
                if let Some(playlist) = self.library.playlist(id) {
                    let name = playlist.name.clone();
                    self.save_pick = Some((id, platform::spawn_save_playlist(&name)));
                }
            }
            Action::ApplySkin(path) => self.apply_skin(ctx, path),
            Action::ExitSkin => self.exit_skin(ctx),
            Action::ImportSkin => {
                self.skin_pick = Some(platform::spawn_skin_pick());
            }
            Action::ReloadSkins => self.refresh_skins(),
            Action::RemoveTracks(ids) => {
                if let Some(current) = self.player.current_id() {
                    if ids.contains(&current) {
                        self.player.stop();
                    }
                }
                for id in &ids {
                    self.library.remove_track(*id);
                }
                self.ui.selection.clear();
                self.ui.toast(
                    format!("Removed {} item(s) from the library.", ids.len()),
                    ToastKind::Info,
                );
                let _ = self.library.save();
            }
            Action::ClearLibrary => {
                self.player.stop();
                self.library.clear();
                self.ui.selection.clear();
                self.ui.close_dialog();
                self.ui.toast("Library cleared. Files were not deleted.", ToastKind::Info);
                let _ = self.library.save();
            }
            Action::AddFolder(kind) => {
                let purpose = match kind {
                    MediaKind::Audio => FolderPick::AddMusic,
                    MediaKind::Video => FolderPick::AddVideo,
                };
                let title = match kind {
                    MediaKind::Audio => "Add a music folder",
                    MediaKind::Video => "Add a video folder",
                };
                self.folder_pick = Some((purpose, platform::spawn_folder_pick(title)));
            }
            Action::RemoveFolder(folder) => {
                self.config.remove_folder(&folder);
                self.config_dirty = true;
                self.start_scan(ctx);
            }
            Action::Rescan => self.start_scan(ctx),
            Action::CancelScan => {
                self.cancel_scan();
                self.ui.toast("Cancelling scan…", ToastKind::Info);
            }
            Action::SetEq(eq) => {
                self.config.eq = eq;
                self.player.set_eq(eq);
                self.config_dirty = true;
            }
            Action::StartShare => self.start_sharing(),
            Action::StopShare => self.stop_sharing(),
            Action::ChooseSyncDestination => {
                self.folder_pick = Some((
                    FolderPick::SyncDestination,
                    platform::spawn_destination_pick(),
                ));
            }
            Action::StartSync(ids) => self.start_sync(ids),
            Action::CancelSync => {
                if let Some(sync) = &self.sync {
                    sync.cancel();
                }
            }
            Action::ToggleCompact => self.toggle_compact(ctx),
            Action::ToggleFullscreen => self.toggle_fullscreen(ctx),
            Action::TogglePlaylistPane => {
                self.ui.show_playlist = !self.ui.show_playlist;
                self.config.show_playlist = self.ui.show_playlist;
                self.config_dirty = true;
            }
            Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Action::ToggleMaximize => {
                let maximized = ctx
                    .input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                self.ui.window_maximized = !maximized;
            }
            Action::StartDrag => ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag),
            Action::BeginResize(direction) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction))
            }
            Action::Reveal(path) => crate::util::reveal_in_file_manager(&path),
            Action::OpenExternally(path) => crate::util::open_externally(&path),
            Action::OpenUrl(url) => {
                let _ = std::process::Command::new("xdg-open")
                    .arg(&url)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
            Action::CopyText(text) => {
                if platform::copy_to_clipboard(&text) {
                    self.ui.toast("Copied to clipboard.", ToastKind::Success);
                } else {
                    self.ui.toast("Could not access the clipboard.", ToastKind::Error);
                }
            }
            Action::Toast(message, kind) => self.ui.toast(message, kind),
            Action::SetRating(id, rating) => {
                self.library.set_rating(id, rating);
                let _ = self.library.save();
            }
            Action::PlayFile(path) => {
                let canonical = canonical_or_original(&path);
                if let Some(track) = self
                    .library
                    .track_by_path(&canonical)
                    .or_else(|| self.library.track_by_path(&path))
                    .cloned()
                {
                    let ids: Vec<u64> = self
                        .library
                        .tracks()
                        .iter()
                        .filter(|t| t.kind == track.kind)
                        .map(|t| t.id)
                        .collect();
                    if let Some(index) = ids.iter().position(|id| *id == track.id) {
                        self.player.set_queue(ctx, ids, index, &self.library);
                    }
                } else {
                    self.ensure_folder_for(&path);
                    self.pending_play = Some(path);
                    self.start_scan(ctx);
                }
            }
            Action::AddFiles(paths) => {
                if paths.is_empty() {
                    return;
                }
                let first = paths[0].clone();
                for path in &paths {
                    self.ensure_folder_for(path);
                }
                self.pending_play = Some(first);
                self.ui.toast(
                    format!("Adding {} file(s) to the library…", paths.len()),
                    ToastKind::Info,
                );
                self.start_scan(ctx);
            }
            Action::TrackInfo(id) => {
                self.ui.open_dialog(Dialog::TrackInfo(id), None);
            }
            Action::ClearSelection => {
                self.ui.selection.clear();
            }
            Action::SelectAll(ids) => {
                self.ui.selection = ids.into_iter().collect();
            }
            Action::ScrollToPlaying => {
                self.ui.list_scroll_to = self.player.current_id();
            }
            Action::RemoveFromQueue(id) => {
                let Some(remove_at) = self.player.queue.iter().position(|queued| *queued == id) else {
                    return;
                };
                self.player.queue.remove(remove_at);
                match self.player.index {
                    Some(current) if current == remove_at => {
                        if self.player.queue.is_empty() {
                            self.player.stop();
                            self.player.index = None;
                        } else {
                            let next = remove_at.min(self.player.queue.len() - 1);
                            self.player.play_index(ctx, next, &self.library);
                        }
                    }
                    Some(current) if current > remove_at => {
                        self.player.index = Some(current - 1);
                    }
                    _ => {}
                }
            }
            Action::ClearQueue => {
                self.player.stop();
                self.player.queue.clear();
                self.player.index = None;
                self.ui.toast("Playback queue cleared.", ToastKind::Info);
            }
        }
    }

    /// Lets UI code flag configuration for the next autosave.
    pub fn mark_config_dirty(&mut self) {
        self.config_dirty = true;
    }

    fn toggle_compact(&mut self, ctx: &Context) {
        self.ui.compact = !self.ui.compact;
        if self.ui.compact {
            self.ui.normal_size = ctx
                .input(|i| i.viewport().inner_rect.map(|r| r.size()))
                .unwrap_or(self.ui.normal_size);
            ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(256.0, 130.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(256.0, 130.0)));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(900.0, 560.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.ui.normal_size));
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &Context) {
        self.ui.fullscreen_video = !self.ui.fullscreen_video;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.ui.fullscreen_video));
    }

    fn start_sharing(&mut self) {
        if self.share.is_some() {
            self.ui.toast("Media sharing is already running.", ToastKind::Info);
            return;
        }
        let port = self.config.sharing.port;
        match ShareServer::start(self.library.tracks(), port) {
            Ok(server) => {
                self.ui.toast(
                    format!("Sharing {} tracks at {}", server.track_count, server.url),
                    ToastKind::Success,
                );
                self.share = Some(server);
                self.share_error = None;
                self.config.sharing.enabled = true;
                self.config_dirty = true;
            }
            Err(err) => {
                self.share_error = Some(err.to_string());
                self.ui.toast(
                    format!("Could not start media sharing: {err}"),
                    ToastKind::Error,
                );
                self.config.sharing.enabled = false;
            }
        }
    }

    fn stop_sharing(&mut self) {
        if let Some(mut server) = self.share.take() {
            server.stop();
            self.ui.toast("Media sharing stopped.", ToastKind::Info);
        }
        self.config.sharing.enabled = false;
        self.config_dirty = true;
    }

    fn start_sync(&mut self, ids: Vec<u64>) {
        let Some(destination) = self.config.sync_destination.clone() else {
            self.ui.toast(
                "Choose a sync destination first.",
                ToastKind::Error,
            );
            self.ui.open_dialog(Dialog::SyncSetup, None);
            return;
        };
        if ids.is_empty() {
            self.ui.toast("Nothing selected to sync.", ToastKind::Info);
            return;
        }
        let tracks: Vec<Track> = ids
            .iter()
            .filter_map(|id| self.library.track(*id).cloned())
            .collect();
        if tracks.is_empty() {
            return;
        }
        if let Some(sync) = &self.sync {
            if sync.is_running() {
                self.ui.toast("A sync is already running.", ToastKind::Info);
                return;
            }
        }
        let count = tracks.len();
        self.sync = Some(SyncJob::start(tracks, destination));
        self.ui.toast(
            format!("Syncing {count} item(s)…"),
            ToastKind::Info,
        );
    }

    // --------------------------------------------------------------------- tick

    pub fn tick(&mut self, ctx: &Context) {
        self.poll_scan(ctx);
        self.poll_sync();
        self.poll_picks(ctx);
        self.poll_player(ctx);
        if self.ui.skin.is_some() && !self.skin_window_ready {
            self.enter_skin_window(ctx);
        }
        self.prune_state(ctx);
        self.handle_keys(ctx);
        self.autosave();
    }

    fn poll_player(&mut self, ctx: &Context) {
        self.player.tick(ctx, &self.library);
        for event in self.player.drain_events() {
            match event {
                PlayerEvent::Started(id) => {
                    if let Some(track) = self.library.track(id) {
                        let title = format!(
                            "{} — {} · VMP",
                            track.display_title(),
                            track.display_artist()
                        );
                        if title != self.title_cache {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
                            self.title_cache = title;
                        }
                        self.config.last_track = Some(id);
                        self.config_dirty = true;
                    }
                }
                PlayerEvent::Finished => {}
                PlayerEvent::Error(message) => {
                    self.ui.toast(message, ToastKind::Error);
                }
            }
        }

        let playing = self.player.state == PlaybackState::Playing;
        let samples = self.player.engine.visualizer();
        let dt = self.last_viz.elapsed().as_secs_f32().min(0.1);
        self.last_viz = Instant::now();
        self.ui.visualizer.update(&samples, playing, dt);

        if let Some(error) = self.player.last_error.take() {
            self.ui.toast(error, ToastKind::Error);
        }

        if playing {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.player.video.is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn poll_sync(&mut self) {
        let Some(sync) = &self.sync else {
            return;
        };
        let snapshot = sync.snapshot();
        if snapshot.finished && !snapshot.cancelled {
            // Toast once, using a marker in the UI to avoid repeats.
            if !self
                .ui
                .toasts
                .iter()
                .any(|toast| toast.message.starts_with("Sync complete"))
            {
                let message = if snapshot.failed > 0 {
                    format!(
                        "Sync complete with {} error(s). {} copied, {} skipped.",
                        snapshot.failed, snapshot.done_files, snapshot.skipped
                    )
                } else {
                    format!(
                        "Sync complete. {} copied, {} skipped.",
                        snapshot.done_files, snapshot.skipped
                    )
                };
                self.ui.toast(message, ToastKind::Success);
            }
        }
    }

    fn poll_picks(&mut self, ctx: &Context) {
        if let Some((purpose, rx)) = &self.folder_pick {
            if let Ok(result) = rx.try_recv() {
                let purpose = *purpose;
                self.folder_pick = None;
                if let Some(path) = result {
                    match purpose {
                        FolderPick::AddMusic => {
                            self.config.add_folder(MediaKind::Audio, path);
                            self.config_dirty = true;
                            self.start_scan(ctx);
                        }
                        FolderPick::AddVideo => {
                            self.config.add_folder(MediaKind::Video, path);
                            self.config_dirty = true;
                            self.start_scan(ctx);
                        }
                        FolderPick::SyncDestination => {
                            self.config.sync_destination = Some(path.clone());
                            self.config_dirty = true;
                            self.ui.toast(
                                format!("Sync destination: {}", path.display()),
                                ToastKind::Success,
                            );
                        }
                    }
                }
            }
        }

        if let Some(rx) = &self.media_pick {
            if let Ok(paths) = rx.try_recv() {
                self.media_pick = None;
                if !paths.is_empty() {
                    self.apply_action(ctx, Action::AddFiles(paths));
                }
            }
        }

        if let Some(rx) = &self.playlist_pick {
            if let Ok(path) = rx.try_recv() {
                self.playlist_pick = None;
                if let Some(path) = path {
                    match self.library.import_m3u(&path) {
                        Ok(id) => {
                            self.config.library_view = LibraryView::Playlist(id);
                            self.ui.album = None;
                            self.push_history();
                            self.ui.toast("Playlist imported.", ToastKind::Success);
                            let _ = self.library.save();
                        }
                        Err(err) => self
                            .ui
                            .toast(format!("Could not import playlist: {err}"), ToastKind::Error),
                    }
                }
            }
        }

        if let Some((id, rx)) = &self.save_pick {
            if let Ok(path) = rx.try_recv() {
                let id = *id;
                self.save_pick = None;
                if let Some(path) = path {
                    match self.library.export_m3u(id, &path) {
                        Ok(count) => self.ui.toast(
                            format!("Exported {count} tracks."),
                            ToastKind::Success,
                        ),
                        Err(err) => self
                            .ui
                            .toast(format!("Could not export playlist: {err}"), ToastKind::Error),
                    }
                }
            }
        }

        if let Some(rx) = &self.skin_pick {
            if let Ok(path) = rx.try_recv() {
                self.skin_pick = None;
                if let Some(path) = path {
                    let dir = skin::ensure_skins_dir(&self.paths);
                    let file_name = path
                        .file_name()
                        .map(|name| name.to_os_string())
                        .unwrap_or_else(|| "skin.wmz".into());
                    let target = dir.join(file_name);
                    match std::fs::copy(&path, &target) {
                        Ok(_) => {
                            self.refresh_skins();
                            self.apply_skin(ctx, target);
                        }
                        Err(err) => self.ui.toast(
                            format!("Could not import skin: {err}"),
                            ToastKind::Error,
                        ),
                    }
                }
            }
        }
    }

    fn prune_state(&mut self, ctx: &Context) {
        self.ui.prune_toasts();
        if !self.ui.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if !self.ui.compact && self.ui.skin.is_none() {
            if self.skin_window_grace > 0 {
                self.skin_window_grace -= 1;
            } else if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
                self.ui.normal_size = rect.size();
                self.config.window_size = [rect.width(), rect.height()];
            }
        }
        if self.player.state == PlaybackState::Playing {
            self.config.last_position = self.player.position();
        }
    }

    fn handle_keys(&mut self, ctx: &Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let mut actions = Vec::new();
        ctx.input(|input| {
            if input.key_pressed(egui::Key::Escape) {
                if self.ui.dialog.is_some() {
                    self.ui.close_dialog();
                } else if self.ui.fullscreen_video {
                    self.ui.fullscreen_video = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                } else if self.ui.compact {
                    self.ui.compact = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(900.0, 560.0)));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.ui.normal_size));
                } else if self.ui.skin.is_some() {
                    actions.push(Action::ExitSkin);
                } else {
                    self.ui.selection.clear();
                }
                return;
            }
            if self.ui.dialog.is_some() {
                return;
            }
            if input.key_pressed(egui::Key::Space) {
                actions.push(Action::TogglePlay);
            }
            if input.key_pressed(egui::Key::ArrowRight) {
                if input.modifiers.ctrl {
                    actions.push(Action::Next);
                } else {
                    actions.push(Action::SeekRelative(5.0));
                }
            }
            if input.key_pressed(egui::Key::ArrowLeft) {
                if input.modifiers.ctrl {
                    actions.push(Action::Previous);
                } else {
                    actions.push(Action::SeekRelative(-5.0));
                }
            }
            if input.key_pressed(egui::Key::ArrowUp) {
                actions.push(Action::SetVolume((self.config.volume + 0.05).min(1.0)));
            }
            if input.key_pressed(egui::Key::ArrowDown) {
                actions.push(Action::SetVolume((self.config.volume - 0.05).max(0.0)));
            }
            if input.key_pressed(egui::Key::M) {
                actions.push(Action::ToggleMute);
            }
            if input.key_pressed(egui::Key::S) {
                actions.push(Action::ToggleShuffle);
            }
            if input.key_pressed(egui::Key::R) {
                actions.push(Action::CycleRepeat);
            }
            if input.key_pressed(egui::Key::F) || input.key_pressed(egui::Key::F11) {
                actions.push(Action::ToggleFullscreen);
            }
            if input.key_pressed(egui::Key::O) && input.modifiers.ctrl {
                self.media_pick = Some(platform::spawn_media_pick());
            }
            if input.key_pressed(egui::Key::Delete) {
                if let LibraryView::Playlist(id) = self.config.library_view {
                    if !self.ui.selection.is_empty() {
                        actions.push(Action::RemoveFromPlaylist(
                            id,
                            self.ui.selection.iter().copied().collect(),
                        ));
                    }
                }
            }
            if input.key_pressed(egui::Key::A) && input.modifiers.ctrl {
                actions.push(Action::SelectAll(self.visible_ids()));
            }
        });
        self.apply_actions(ctx, actions);
    }

    fn autosave(&mut self) {
        if self.last_save.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_save = Instant::now();
        self.config.last_track = self.player.current_id();
        self.config.show_playlist = self.ui.show_playlist;
        self.config.resume_queue = self.player.queue.clone();
        if self.library.dirty {
            let _ = self.library.save();
        }
        if self.config_dirty {
            let _ = self.config.save(&self.paths);
            self.config_dirty = false;
        }
    }

    pub fn save_now(&mut self) {
        self.config.last_track = self.player.current_id();
        self.config.last_position = self.player.position();
        self.config.show_playlist = self.ui.show_playlist;
        self.config.resume_queue = self.player.queue.clone();
        self.config.window_size = [
            self.ui.normal_size.x.max(900.0),
            self.ui.normal_size.y.max(560.0),
        ];
        let _ = self.config.save(&self.paths);
        let _ = self.library.save();
    }

    pub fn request_add_files(&mut self) {
        self.media_pick = Some(platform::spawn_media_pick());
    }

    pub fn local_url(&self) -> String {
        let port = self.config.sharing.port;
        local_ip()
            .map(|ip| format!("http://{ip}:{port}/"))
            .unwrap_or_else(|| format!("http://127.0.0.1:{port}/"))
    }

    pub fn library_summary(&self) -> (usize, usize, f64) {
        let songs = self
            .library
            .tracks()
            .iter()
            .filter(|t| t.kind == MediaKind::Audio)
            .count();
        let videos = self.library.tracks().len() - songs;
        let duration = self.library.data.total_duration();
        (songs, videos, duration)
    }

    // ----------------------------------------------------------------------- ui

    pub fn ui_root(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        let root = ui.max_rect();

        if self.ui.compact {
            crate::ui::compact::show(self, ui, &mut actions);
            self.apply_actions(&ctx, actions);
            crate::ui::toasts::show(&ctx, &mut self.ui);
            return;
        }

        if self.ui.fullscreen_video {
            crate::ui::now_playing::show_fullscreen(self, ui, &mut actions);
            self.apply_actions(&ctx, actions);
            return;
        }

        if self.ui.skin.is_some() {
            crate::ui::skin::show(self, ui, &mut actions);
            crate::ui::toasts::show(&ctx, &mut self.ui);
            crate::ui::dialogs::show(self, &ctx, &mut actions);
            self.apply_actions(&ctx, actions);
            return;
        }

        let p = self.palette();
        let painter = ui.painter();
        painter.rect_filled(root, 0, p.window_bg);

        const CHROME_H: f32 = 50.0;
        const COMMAND_H: f32 = 46.0;
        const STATUS_H: f32 = 22.0;

        let top_rect = Rect::from_min_size(root.min, vec2(root.width(), CHROME_H));
        crate::ui::chrome::top_bar(self, ui, top_rect, &mut actions);

        let command_rect = Rect::from_min_size(
            pos2(root.left(), top_rect.bottom()),
            vec2(root.width(), COMMAND_H),
        );
        crate::ui::chrome::command_bar(self, ui, command_rect, &mut actions);

        // Now Playing's album-art layout uses a shorter transport bar.
        let transport_h = crate::ui::transport::height(self);
        let body_bottom = (root.bottom() - transport_h - STATUS_H).max(command_rect.bottom() + 40.0);
        let body_rect = Rect::from_min_max(
            pos2(root.left(), command_rect.bottom()),
            pos2(root.right(), body_bottom),
        );

        match self.config.section {
            Section::Library => {
                let nav_w = if root.width() < 1040.0 { 196.0 } else { 216.0 };
                let nav_rect = Rect::from_min_max(
                    body_rect.left_top(),
                    pos2(body_rect.left() + nav_w, body_rect.bottom()),
                );
                let show_queue = self.ui.show_playlist && root.width() > 1080.0;
                let queue_w = 296.0;
                let content_right = if show_queue {
                    body_rect.right() - queue_w
                } else {
                    body_rect.right()
                };
                let content_rect = Rect::from_min_max(
                    pos2(nav_rect.right(), body_rect.top()),
                    pos2(content_right, body_rect.bottom()),
                );
                let mut nav_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(nav_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                nav_ui.set_clip_rect(nav_rect);
                crate::ui::nav::show(self, &mut nav_ui, &mut actions);

                let mut content_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                content_ui.set_clip_rect(content_rect);
                crate::ui::library::show(self, &mut content_ui, &mut actions);

                if show_queue {
                    let queue_rect = Rect::from_min_max(
                        pos2(content_right, body_rect.top()),
                        body_rect.right_bottom(),
                    );
                    let mut queue_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(queue_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    queue_ui.set_clip_rect(queue_rect);
                    crate::ui::playlist::show_pane(self, &mut queue_ui, &mut actions, false);
                }
            }
            Section::NowPlaying => {
                let mut body_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(body_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                body_ui.set_clip_rect(body_rect);
                crate::ui::now_playing::show(self, &mut body_ui, &mut actions);
            }
            Section::Rip => crate::ui::pages::show_rip(self, ui, body_rect, &mut actions),
            Section::Burn => crate::ui::pages::show_burn(self, ui, body_rect, &mut actions),
            Section::Sync => crate::ui::pages::show_sync(self, ui, body_rect, &mut actions),
            Section::Stream => crate::ui::pages::show_stream(self, ui, body_rect, &mut actions),
        }

        let transport_rect = Rect::from_min_size(
            pos2(root.left(), body_bottom),
            vec2(root.width(), transport_h),
        );
        crate::ui::transport::show(self, ui, transport_rect, &mut actions);

        let status_rect = Rect::from_min_size(
            pos2(root.left(), transport_rect.bottom()),
            vec2(root.width(), STATUS_H),
        );
        crate::ui::status::show(self, ui, status_rect);

        crate::ui::chrome::resize_handles(&ctx, root);

        let pending = std::mem::take(&mut actions);
        self.apply_actions(&ctx, pending);

        crate::ui::toasts::show(&ctx, &mut self.ui);
        crate::ui::dialogs::show(self, &ctx, &mut actions);
        self.apply_actions(&ctx, actions);
    }
}
