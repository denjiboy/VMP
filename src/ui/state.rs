//! UI-only state that is not persisted (selection, dialogs, artwork cache,
//! navigation history, visualiser analyser, toasts).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use egui::{Color32, Context, TextureHandle, TextureOptions, Vec2};

use crate::skin::{ActiveSkin, SkinEntry};
use crate::types::{
    Dialog, LibraryView, Section, ThemeId, Toast, ToastKind, VisualizationKind,
};
use crate::ui::visualizer::Visualizer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Library,
    Playback,
    Sharing,
    About,
}

impl Default for SettingsTab {
    fn default() -> Self {
        Self::General
    }
}

pub struct ArtTexture {
    pub texture: TextureHandle,
    pub average: Color32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavSnapshot {
    pub section: Section,
    pub view: LibraryView,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub folder: Option<PathBuf>,
}

pub struct UiState {
    pub search: String,
    pub selection: BTreeSet<u64>,
    pub last_selected: Option<u64>,
    pub nav_music_open: bool,
    pub nav_playlists_open: bool,
    pub nav_videos_open: bool,
    pub nav_library_open: bool,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub folder: Option<PathBuf>,
    pub history: Vec<NavSnapshot>,
    pub history_index: usize,
    pub dialog: Option<Dialog>,
    pub dialog_input: String,
    pub dialog_input2: String,
    pub settings_tab: SettingsTab,
    pub seek_preview: Option<f64>,
    pub toasts: Vec<Toast>,
    pub art_cache: HashMap<PathBuf, Option<ArtTexture>>,
    pub failed_art: HashSet<PathBuf>,
    pub visualizer: Visualizer,
    pub show_playlist: bool,
    pub compact: bool,
    pub fullscreen_video: bool,
    pub normal_size: Vec2,
    pub scan_banner_dismissed: bool,
    pub context_selection: Vec<u64>,
    pub hover_track: Option<u64>,
    pub last_click: Option<(u64, std::time::Instant)>,
    pub sort_menu_open: bool,
    pub organize_open: bool,
    pub playlist_menu_track: Option<u64>,
    pub pending_scroll_playing: bool,
    pub last_viz_kind: VisualizationKind,
    pub last_theme: ThemeId,
    pub window_maximized: bool,
    pub drag_window: bool,
    pub list_scroll_to: Option<u64>,
    pub burn_ids: Vec<u64>,
    /// Currently rendered skin, if the user applied one.
    pub skin: Option<ActiveSkin>,
    /// Skins discovered in the user's skins folder.
    pub skins: Vec<SkinEntry>,
    /// Last skin-loading error, shown in the skin browser.
    pub skin_error: Option<String>,
}

impl UiState {
    pub fn new(show_playlist: bool, compact: bool) -> Self {
        Self {
            search: String::new(),
            selection: BTreeSet::new(),
            last_selected: None,
            nav_music_open: true,
            nav_playlists_open: true,
            nav_videos_open: true,
            nav_library_open: true,
            album: None,
            artist: None,
            genre: None,
            folder: None,
            history: Vec::new(),
            history_index: 0,
            dialog: None,
            dialog_input: String::new(),
            dialog_input2: String::new(),
            settings_tab: SettingsTab::General,
            seek_preview: None,
            toasts: Vec::new(),
            art_cache: HashMap::new(),
            failed_art: HashSet::new(),
            visualizer: Visualizer::new(),
            show_playlist,
            compact,
            fullscreen_video: false,
            normal_size: egui::vec2(1240.0, 780.0),
            scan_banner_dismissed: false,
            context_selection: Vec::new(),
            hover_track: None,
            last_click: None,
            sort_menu_open: false,
            organize_open: false,
            playlist_menu_track: None,
            pending_scroll_playing: false,
            last_viz_kind: VisualizationKind::Bars,
            last_theme: ThemeId::Aero,
            window_maximized: false,
            drag_window: false,
            list_scroll_to: None,
            burn_ids: Vec::new(),
            skin: None,
            skins: Vec::new(),
            skin_error: None,
        }
    }

    pub fn art(&mut self, ctx: &Context, path: Option<&Path>) -> Option<&ArtTexture> {
        let path = path?;
        if !self.art_cache.contains_key(path) && !self.failed_art.contains(path) {
            if self.art_cache.len() > 300 {
                self.art_cache.clear();
                self.failed_art.clear();
            }
            let loaded = load_art_texture(ctx, path);
            if loaded.is_none() {
                self.failed_art.insert(path.to_path_buf());
            }
            self.art_cache.insert(path.to_path_buf(), loaded);
        }
        self.art_cache.get(path).and_then(|entry| entry.as_ref())
    }

    pub fn art_handle(&mut self, ctx: &Context, path: Option<&Path>) -> Option<TextureHandle> {
        self.art(ctx, path).map(|art| art.texture.clone())
    }

    pub fn average_color(&mut self, ctx: &Context, path: Option<&Path>) -> Option<Color32> {
        self.art(ctx, path).map(|art| art.average)
    }

    pub fn toast(&mut self, message: impl Into<String>, kind: ToastKind) {
        let message = message.into();
        if self
            .toasts
            .iter()
            .rev()
            .take(3)
            .any(|toast| toast.message == message)
        {
            return;
        }
        self.toasts.push(Toast::new(message, kind));
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn prune_toasts(&mut self) {
        self.toasts.retain(|toast| toast.age() < 5.0);
    }

    pub fn open_dialog(&mut self, dialog: Dialog, prefill: Option<&str>) {
        self.dialog_input = prefill.unwrap_or("").to_string();
        self.dialog_input2.clear();
        self.dialog = Some(dialog);
    }

    pub fn close_dialog(&mut self) {
        self.dialog = None;
        self.dialog_input.clear();
        self.dialog_input2.clear();
    }

    pub fn select_only(&mut self, id: u64) {
        self.selection.clear();
        self.selection.insert(id);
        self.last_selected = Some(id);
    }

    pub fn toggle_select(&mut self, id: u64) {
        if !self.selection.remove(&id) {
            self.selection.insert(id);
        }
        self.last_selected = Some(id);
    }

    pub fn select_range(&mut self, ids: &[u64], to: u64) {
        let anchor = self.last_selected.unwrap_or(to);
        let Some(from_idx) = ids.iter().position(|id| *id == anchor) else {
            self.select_only(to);
            return;
        };
        let Some(to_idx) = ids.iter().position(|id| *id == to) else {
            self.select_only(to);
            return;
        };
        let (lo, hi) = if from_idx <= to_idx {
            (from_idx, to_idx)
        } else {
            (to_idx, from_idx)
        };
        self.selection.clear();
        for id in &ids[lo..=hi] {
            self.selection.insert(*id);
        }
    }

    pub fn selected_or(&self, fallback: &[u64]) -> Vec<u64> {
        if self.selection.is_empty() {
            fallback.to_vec()
        } else {
            self.selection.iter().copied().collect()
        }
    }
}

fn load_art_texture(ctx: &Context, path: &Path) -> Option<ArtTexture> {
    let image = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let image = if image.width() > 360 || image.height() > 360 {
        image.thumbnail(360, 360)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }

    let mut r = 0u64;
    let mut g = 0u64;
    let mut b = 0u64;
    let mut weight = 0u64;
    for pixel in rgba.pixels() {
        let alpha = pixel[3] as u64;
        if alpha < 16 {
            continue;
        }
        r += pixel[0] as u64 * alpha;
        g += pixel[1] as u64 * alpha;
        b += pixel[2] as u64 * alpha;
        weight += alpha;
    }
    let (mut r, mut g, mut b) = if weight > 0 {
        ((r / weight) as u8, (g / weight) as u8, (b / weight) as u8)
    } else {
        (40, 70, 100)
    };
    // Keep the glow from becoming muddy grey.
    let max = r.max(g).max(b).max(1);
    r = ((r as u16 * 190 / max as u16).min(255)) as u8;
    g = ((g as u16 * 190 / max as u16).min(255)) as u8;
    b = ((b as u16 * 190 / max as u16).min(255)) as u8;

    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba.as_raw(),
    );
    let texture = ctx.load_texture(
        format!("vmp-art-{}", path.display()),
        color_image,
        TextureOptions::LINEAR,
    );
    Some(ArtTexture {
        texture,
        average: Color32::from_rgb(r, g, b),
    })
}
