//! Persistent application configuration and filesystem locations.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::audio::eq::EqSettings;
use crate::types::{
    LayoutMode, LibraryView, RepeatMode, Section, SortSpec, ThemeId, VisualizationKind,
};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub art_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let config_dir = std::env::var_os("VMP_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::config_dir().map(|d| d.join("vmp")))
            .unwrap_or_else(|| PathBuf::from(".vmp-config"));

        let data_dir = std::env::var_os("VMP_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::data_dir().map(|d| d.join("vmp")))
            .unwrap_or_else(|| PathBuf::from(".vmp-data"));

        let cache_dir = dirs::cache_dir()
            .map(|d| d.join("vmp"))
            .unwrap_or_else(|| data_dir.join("cache"));

        let art_dir = data_dir.join("art");

        Self {
            config_dir,
            data_dir,
            cache_dir,
            art_dir,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [&self.config_dir, &self.data_dir, &self.cache_dir, &self.art_dir] {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        Ok(())
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn library_file(&self) -> PathBuf {
        self.data_dir.join("library.json")
    }

    pub fn playlists_file(&self) -> PathBuf {
        self.data_dir.join("playlists.json")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SharingConfig {
    pub enabled: bool,
    pub port: u16,
    pub allow_remote_control: bool,
}

impl Default for SharingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8090,
            allow_remote_control: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub music_folders: Vec<PathBuf>,
    pub video_folders: Vec<PathBuf>,
    pub theme: ThemeId,
    pub custom_chrome: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub eq: EqSettings,
    pub section: Section,
    pub library_view: LibraryView,
    pub sort: SortSpec,
    pub layout: LayoutMode,
    pub show_playlist: bool,
    pub visualization: VisualizationKind,
    pub sharing: SharingConfig,
    pub sync_destination: Option<PathBuf>,
    /// Skin applied at startup (`.wmz` or `.vmps`). `None` uses the standard UI.
    pub skin: Option<PathBuf>,
    pub window_size: [f32; 2],
    pub compact_size: [f32; 2],
    pub last_track: Option<u64>,
    pub last_position: f64,
    pub remember_queue: bool,
    pub resume_queue: Vec<u64>,
    pub first_run: bool,
    pub confirm_on_close: bool,
}

impl Default for Config {
    fn default() -> Self {
        let mut music_folders = Vec::new();
        let mut video_folders = Vec::new();

        if let Some(dir) = std::env::var_os("VMP_MUSIC_DIR").map(PathBuf::from) {
            music_folders.push(dir);
        } else if let Some(home) = dirs::audio_dir() {
            if home.is_dir() {
                music_folders.push(home);
            }
        }

        if let Some(dir) = std::env::var_os("VMP_VIDEO_DIR").map(PathBuf::from) {
            video_folders.push(dir);
        } else if let Some(home) = dirs::video_dir() {
            if home.is_dir() {
                video_folders.push(home);
            }
        }

        Self {
            music_folders,
            video_folders,
            theme: ThemeId::Aero,
            custom_chrome: true,
            volume: 0.72,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            eq: EqSettings::default(),
            section: Section::Library,
            library_view: LibraryView::Songs,
            sort: SortSpec::default(),
            layout: LayoutMode::Details,
            show_playlist: true,
            visualization: VisualizationKind::Bars,
            sharing: SharingConfig::default(),
            sync_destination: None,
            skin: None,
            window_size: [1240.0, 780.0],
            compact_size: [256.0, 130.0],
            last_track: None,
            last_position: 0.0,
            remember_queue: true,
            resume_queue: Vec::new(),
            first_run: true,
            confirm_on_close: false,
        }
    }
}

impl Config {
    pub fn load(paths: &AppPaths) -> Self {
        let path = paths.config_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(config) => {
                    log::info!("loaded config from {}", path.display());
                    config
                }
                Err(err) => {
                    log::warn!("config parse failed ({err}); using defaults");
                    Self::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                log::warn!("could not read config: {err}");
                Self::default()
            }
        }
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        let tmp = paths.config_file().with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, paths.config_file())?;
        Ok(())
    }

    pub fn all_folders(&self) -> impl Iterator<Item = &PathBuf> {
        self.music_folders.iter().chain(self.video_folders.iter())
    }

    pub fn add_folder(&mut self, kind: crate::types::MediaKind, folder: PathBuf) {
        let list = match kind {
            crate::types::MediaKind::Audio => &mut self.music_folders,
            crate::types::MediaKind::Video => &mut self.video_folders,
        };
        if !list.iter().any(|p| p == &folder) {
            list.push(folder);
        }
    }

    pub fn remove_folder(&mut self, folder: &Path) {
        self.music_folders.retain(|p| p != folder);
        self.video_folders.retain(|p| p != folder);
    }

    pub fn volume_effective(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.volume.clamp(0.0, 1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip() {
        let config = Config::default();
        let text = serde_json::to_string(&config).unwrap();
        let parsed: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.volume, config.volume);
        assert_eq!(parsed.theme, config.theme);
    }
}
