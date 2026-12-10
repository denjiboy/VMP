//! Shared, serializable types used across the player, library and UI.

use serde::{Deserialize, Serialize};

/// Top-level task pages, mirroring the Windows Media Player task bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    NowPlaying,
    Library,
    Rip,
    Burn,
    Sync,
    Stream,
}

impl Default for Section {
    fn default() -> Self {
        Self::Library
    }
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::NowPlaying,
        Self::Library,
        Self::Rip,
        Self::Burn,
        Self::Sync,
        Self::Stream,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NowPlaying => "Now Playing",
            Self::Library => "Library",
            Self::Rip => "Rip",
            Self::Burn => "Burn",
            Self::Sync => "Sync",
            Self::Stream => "Stream",
        }
    }

    pub fn short_label(self) -> &'static str {
        self.label()
    }
}

/// Which media grouping is shown inside the Library page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryView {
    Songs,
    Albums,
    Artists,
    Genres,
    Videos,
    Playlist(u64),
    Folder,
}

impl Default for LibraryView {
    fn default() -> Self {
        Self::Songs
    }
}

impl LibraryView {
    pub fn label(self) -> String {
        match self {
            Self::Songs => "All music".into(),
            Self::Albums => "Albums".into(),
            Self::Artists => "Artists".into(),
            Self::Genres => "Genres".into(),
            Self::Videos => "All videos".into(),
            Self::Playlist(_) => "Playlist".into(),
            Self::Folder => "Folders".into(),
        }
    }
}

/// Full UI colour schemes. The compact player always uses the classic skin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeId {
    Aero,
    Carbon,
    Classic,
}

impl Default for ThemeId {
    fn default() -> Self {
        Self::Aero
    }
}

impl ThemeId {
    pub const ALL: [Self; 3] = [Self::Aero, Self::Carbon, Self::Classic];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aero => "Aero Blue",
            Self::Carbon => "Carbon",
            Self::Classic => "Classic",
        }
    }
}

/// Playlist repeat mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    Off,
    All,
    One,
}

impl Default for RepeatMode {
    fn default() -> Self {
        Self::Off
    }
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Built-in visualisations for the Now Playing page.
///
/// The first group mirrors the visualiser families that shipped with Windows
/// Media Player: the Bars and Waves presets, Spikes, Battery, Alchemy,
/// Ambience and Plenoptic. Pulse and Aurora are VMP's own additions. All of
/// them are driven by the same WMP-compatible 30 Hz [`crate::ui::visualizer`]
/// spectrum snapshot. `Off` is not an animation: it switches Now Playing to
/// the large album-art stage and removes the duplicated details from the
/// bottom bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualizationKind {
    Bars,
    OceanMist,
    FireStorm,
    Scope,
    Spikes,
    Battery,
    Alchemy,
    Ambience,
    Plenoptic,
    Pulse,
    Aurora,
    /// No animation: the Now Playing stage shows the album art instead.
    Off,
}

impl Default for VisualizationKind {
    fn default() -> Self {
        Self::Bars
    }
}

impl VisualizationKind {
    pub const ALL: [Self; 12] = [
        Self::Bars,
        Self::OceanMist,
        Self::FireStorm,
        Self::Scope,
        Self::Spikes,
        Self::Battery,
        Self::Alchemy,
        Self::Ambience,
        Self::Plenoptic,
        Self::Pulse,
        Self::Aurora,
        Self::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bars => "Bars",
            Self::OceanMist => "Ocean Mist",
            Self::FireStorm => "Fire Storm",
            Self::Scope => "Scope",
            Self::Spikes => "Spikes",
            Self::Battery => "Battery",
            Self::Alchemy => "Alchemy",
            Self::Ambience => "Ambience",
            Self::Plenoptic => "Plenoptic",
            Self::Pulse => "Pulse",
            Self::Aurora => "Aurora",
            Self::Off => "Album art",
        }
    }

    /// A short description used by the options dialog.
    pub fn description(self) -> &'static str {
        match self {
            Self::Bars => "Windows Media Player's classic 50-bar spectrum.",
            Self::OceanMist => "Cool blue spectrum columns with white peaks.",
            Self::FireStorm => "Orange spectrum flames with red peaks.",
            Self::Scope => "The oscilloscope preset from Bars and Waves.",
            Self::Spikes => "256 peak-held waveform spokes from the centre.",
            Self::Battery => "Soft, slowly morphing colour fields.",
            Self::Alchemy => "Glowing geometric arms and a spectral ring.",
            Self::Ambience => "Circular scopes, drifting sparks and deep colour.",
            Self::Plenoptic => "Rotating polygons and a radial spectrum.",
            Self::Pulse => "Concentric pulses driven by bass energy.",
            Self::Aurora => "Layered ribbons of colour across the stage.",
            Self::Off => "Turn the visualizer off and show the album art instead.",
        }
    }

    /// Whether this setting paints an animated visualizer. `Off` switches the
    /// Now Playing stage to the album-art layout.
    pub fn shows_visualizer(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|v| *v == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Audio,
    Video,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "Music",
            Self::Video => "Video",
        }
    }
}

/// Column used to order track lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortKey {
    Title,
    Artist,
    Album,
    Genre,
    Year,
    Length,
    Added,
    TrackNo,
}

impl Default for SortKey {
    fn default() -> Self {
        Self::Title
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SortSpec {
    pub key: SortKey,
    pub ascending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            key: SortKey::Title,
            ascending: true,
        }
    }
}

impl SortSpec {
    pub fn new(key: SortKey) -> Self {
        Self {
            key,
            ascending: true,
        }
    }

    pub fn toggle(&mut self, key: SortKey) {
        if self.key == key {
            self.ascending = !self.ascending;
        } else {
            self.key = key;
            self.ascending = true;
        }
    }
}

/// Layout mode for the library content area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    Details,
    Tiles,
}

impl Default for LayoutMode {
    fn default() -> Self {
        Self::Details
    }
}

/// Which media is represented by the left navigation tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavItem {
    Playlists,
    Music,
    AllMusic,
    Albums,
    Artists,
    Genres,
    Videos,
    Folders,
    Playlist(u64),
}

/// A modal dialog currently open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Settings,
    ManageLibrary,
    AddFolder(MediaKind),
    CreatePlaylist,
    RenamePlaylist(u64),
    About,
    Shortcuts,
    Equalizer,
    MediaSharing,
    SyncSetup,
    Skins,
    ConfirmDeletePlaylist(u64),
    ConfirmClearLibrary,
    TrackInfo(u64),
}

/// A transient notification shown above the transport bar.
#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub created: std::time::Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

impl Toast {
    pub fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        Self {
            message: message.into(),
            kind,
            created: std::time::Instant::now(),
        }
    }

    pub fn age(&self) -> f32 {
        self.created.elapsed().as_secs_f32()
    }
}
