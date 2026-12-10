//! Library data model: tracks, playlists and derived album/artist groupings.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::types::MediaKind;
use crate::util::{normalize_key, stable_id_str};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub has_audio: bool,
    pub codec: String,
}

impl Default for VideoInfo {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            fps: 0.0,
            has_audio: false,
            codec: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: u64,
    pub path: PathBuf,
    pub kind: MediaKind,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub genre: String,
    pub year: Option<u16>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration: f64,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bitrate: Option<u32>,
    pub size: u64,
    pub mtime: u64,
    pub added_at: u64,
    pub art: Option<PathBuf>,
    pub video: Option<VideoInfo>,
    pub play_count: u32,
    pub last_played: Option<u64>,
    pub rating: u8,
}

impl Track {
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            "Unknown title"
        } else {
            &self.title
        }
    }

    pub fn display_artist(&self) -> &str {
        if !self.artist.trim().is_empty() {
            &self.artist
        } else if !self.album_artist.trim().is_empty() {
            &self.album_artist
        } else {
            "Unknown artist"
        }
    }

    pub fn display_album(&self) -> &str {
        if self.album.trim().is_empty() {
            "Unknown album"
        } else {
            &self.album
        }
    }

    pub fn display_genre(&self) -> &str {
        if self.genre.trim().is_empty() {
            "Unknown genre"
        } else {
            &self.genre
        }
    }

    pub fn album_artist_name(&self) -> &str {
        if !self.album_artist.trim().is_empty() {
            &self.album_artist
        } else if !self.artist.trim().is_empty() {
            &self.artist
        } else {
            "Unknown artist"
        }
    }

    pub fn album_key(&self) -> String {
        format!(
            "{}\u{1f}{}",
            normalize_key(self.album_artist_name()),
            normalize_key(self.display_album())
        )
    }

    pub fn artist_key(&self) -> String {
        normalize_key(self.display_artist())
    }

    pub fn genre_key(&self) -> String {
        normalize_key(self.display_genre())
    }

    pub fn extension(&self) -> String {
        self.path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Unknown")
            .to_string()
    }

    pub fn is_video(&self) -> bool {
        self.kind == MediaKind::Video
    }

    pub fn format_label(&self) -> String {
        let ext = self.extension().to_ascii_uppercase();
        if let Some(v) = &self.video {
            if v.width > 0 && v.height > 0 {
                return format!("{ext} · {}×{}", v.width, v.height);
            }
        }
        if let Some(rate) = self.sample_rate {
            let khz = rate as f32 / 1000.0;
            return format!("{ext} · {khz:.1} kHz");
        }
        ext
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub track_ids: Vec<u64>,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Playlist {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let now = crate::util::now_secs();
        Self {
            id: stable_id_str(&format!("{name}:{now}:{}", now ^ 0x9e37_79b9)),
            name,
            track_ids: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn add(&mut self, track_id: u64) {
        if !self.track_ids.contains(&track_id) {
            self.track_ids.push(track_id);
            self.updated_at = crate::util::now_secs();
        }
    }

    pub fn remove(&mut self, track_id: u64) {
        self.track_ids.retain(|id| *id != track_id);
        self.updated_at = crate::util::now_secs();
    }
}

#[derive(Debug, Clone)]
pub struct Album {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub track_ids: Vec<u64>,
    pub art: Option<PathBuf>,
    pub duration: f64,
}

#[derive(Debug, Clone)]
pub struct Artist {
    pub key: String,
    pub name: String,
    pub track_ids: Vec<u64>,
    pub album_keys: Vec<String>,
    pub art: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Genre {
    pub key: String,
    pub name: String,
    pub track_ids: Vec<u64>,
}

/// Serializable portion of the library, stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LibraryData {
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub version: u32,
}

impl LibraryData {
    pub fn track(&self, id: u64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub fn track_by_path(&self, path: &Path) -> Option<&Track> {
        self.tracks.iter().find(|t| t.path == path)
    }

    pub fn playlist(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn playlist_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    pub fn add_track(&mut self, track: Track) -> bool {
        if let Some(existing) = self.track_mut(track.id) {
            let play_count = existing.play_count;
            let last_played = existing.last_played;
            let rating = existing.rating;
            let added_at = existing.added_at;
            *existing = track;
            existing.play_count = play_count;
            existing.last_played = last_played;
            existing.rating = rating;
            existing.added_at = added_at;
            false
        } else {
            self.tracks.push(track);
            true
        }
    }

    pub fn remove_track(&mut self, id: u64) -> Option<Track> {
        let idx = self.tracks.iter().position(|t| t.id == id)?;
        let track = self.tracks.remove(idx);
        for playlist in &mut self.playlists {
            playlist.track_ids.retain(|tid| *tid != id);
        }
        Some(track)
    }

    pub fn total_duration(&self) -> f64 {
        self.tracks.iter().map(|t| t.duration).sum()
    }
}

/// Sorts track IDs by a key and direction. Kept here so the UI and the
/// playback queue agree on ordering.
pub fn sort_track_ids(
    tracks: &[Track],
    ids: &mut [u64],
    key: crate::types::SortKey,
    ascending: bool,
) {
    use crate::types::SortKey;
    let by_id = |id: u64| tracks.iter().find(|t| t.id == id);
    ids.sort_by(|a, b| {
        let ta = by_id(*a);
        let tb = by_id(*b);
        let ord = match (ta, tb) {
            (Some(ta), Some(tb)) => match key {
                SortKey::Title => normalize_key(ta.display_title())
                    .cmp(&normalize_key(tb.display_title())),
                SortKey::Artist => normalize_key(ta.display_artist())
                    .cmp(&normalize_key(tb.display_artist()))
                    .then_with(|| {
                        normalize_key(ta.display_album())
                            .cmp(&normalize_key(tb.display_album()))
                    })
                    .then_with(|| ta.track_no.cmp(&tb.track_no)),
                SortKey::Album => normalize_key(ta.display_album())
                    .cmp(&normalize_key(tb.display_album()))
                    .then_with(|| ta.track_no.cmp(&tb.track_no)),
                SortKey::Genre => normalize_key(ta.display_genre())
                    .cmp(&normalize_key(tb.display_genre())),
                SortKey::Year => ta.year.cmp(&tb.year),
                SortKey::Length => ta
                    .duration
                    .partial_cmp(&tb.duration)
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortKey::Added => ta.added_at.cmp(&tb.added_at),
                SortKey::TrackNo => ta
                    .track_no
                    .cmp(&tb.track_no)
                    .then_with(|| ta.disc_no.cmp(&tb.disc_no)),
            },
            _ => std::cmp::Ordering::Equal,
        };
        if ascending { ord } else { ord.reverse() }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64, title: &str, artist: &str, album: &str) -> Track {
        Track {
            id,
            path: PathBuf::from(format!("/tmp/{id}.mp3")),
            kind: MediaKind::Audio,
            title: title.into(),
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            genre: "Rock".into(),
            year: Some(2020),
            track_no: Some(id as u32),
            disc_no: Some(1),
            duration: 120.0,
            sample_rate: Some(44_100),
            channels: Some(2),
            bitrate: Some(320),
            size: 1024,
            mtime: 0,
            added_at: 0,
            art: None,
            video: None,
            play_count: 0,
            last_played: None,
            rating: 0,
        }
    }

    #[test]
    fn album_key_groups_album_artist() {
        let a = track(1, "A", "Artist", "Album");
        let b = track(2, "B", "Artist", "Album");
        assert_eq!(a.album_key(), b.album_key());
    }
}
