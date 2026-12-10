//! In-memory library, grouping and playlist operations, with atomic JSON persistence.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config::AppPaths;
use crate::media::models::{
    Album, Artist, Genre, LibraryData, Playlist, Track, sort_track_ids,
};
use crate::types::{LibraryView, MediaKind, SortKey, SortSpec};
use crate::util::{normalize_key, now_secs, stable_id_str};

pub struct Library {
    pub data: LibraryData,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub genres: Vec<Genre>,
    pub dirty: bool,
    path: PathBuf,
}

impl Library {
    pub fn load(paths: &AppPaths) -> Self {
        let path = paths.library_file();
        let data = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<LibraryData>(&text) {
                Ok(data) => data,
                Err(err) => {
                    log::warn!("library parse failed ({err}); starting empty");
                    LibraryData::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => LibraryData::default(),
            Err(err) => {
                log::warn!("could not read library: {err}");
                LibraryData::default()
            }
        };
        let mut library = Self {
            data,
            albums: Vec::new(),
            artists: Vec::new(),
            genres: Vec::new(),
            dirty: false,
            path,
        };
        library.rebuild_groups();
        library
    }

    pub fn save(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        self.data.version = self.data.version.saturating_add(1);
        let text = serde_json::to_string_pretty(&self.data)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).context("writing library")?;
        std::fs::rename(&tmp, &self.path).context("replacing library")?;
        self.dirty = false;
        Ok(())
    }

    pub fn track(&self, id: u64) -> Option<&Track> {
        self.data.track(id)
    }

    pub fn track_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.data.track_mut(id)
    }

    pub fn tracks(&self) -> &[Track] {
        &self.data.tracks
    }

    pub fn playlist(&self, id: u64) -> Option<&Playlist> {
        self.data.playlist(id)
    }

    pub fn playlist_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.data.playlist_mut(id)
    }

    pub fn add_track(&mut self, track: Track) -> bool {
        let added = self.data.add_track(track);
        self.dirty = true;
        self.rebuild_groups();
        added
    }

    /// Adds or replaces a track without rebuilding groupings. The scanner uses
    /// this for batches and rebuilds once per frame.
    pub fn upsert_track(&mut self, track: Track) {
        self.data.add_track(track);
        self.dirty = true;
    }

    pub fn track_by_path(&self, path: &Path) -> Option<&Track> {
        self.data.track_by_path(path)
    }

    pub fn clear(&mut self) {
        self.data.tracks.clear();
        self.data.playlists.clear();
        self.dirty = true;
        self.rebuild_groups();
    }

    /// Drops entries whose files no longer exist. Returns the number removed.
    pub fn remove_missing_on_disk(&mut self) -> usize {
        let before = self.data.tracks.len();
        self.data.tracks.retain(|track| track.path.is_file());
        if self.data.tracks.len() != before {
            let alive: HashSet<u64> = self.data.tracks.iter().map(|t| t.id).collect();
            for playlist in &mut self.data.playlists {
                playlist.track_ids.retain(|id| alive.contains(id));
            }
            self.dirty = true;
            self.rebuild_groups();
        }
        before - self.data.tracks.len()
    }

    pub fn remove_track(&mut self, id: u64) -> Option<Track> {
        let track = self.data.remove_track(id);
        if track.is_some() {
            self.dirty = true;
            self.rebuild_groups();
        }
        track
    }

    pub fn remove_missing(&mut self, present: &HashSet<u64>) -> usize {
        let before = self.data.tracks.len();
        self.data.tracks.retain(|t| present.contains(&t.id));
        for playlist in &mut self.data.playlists {
            playlist.track_ids.retain(|id| present.contains(id));
        }
        let removed = before - self.data.tracks.len();
        if removed > 0 {
            self.dirty = true;
            self.rebuild_groups();
        }
        removed
    }

    pub fn mark_played(&mut self, id: u64) {
        if let Some(track) = self.data.track_mut(id) {
            track.play_count = track.play_count.saturating_add(1);
            track.last_played = Some(now_secs());
            self.dirty = true;
        }
    }

    pub fn set_rating(&mut self, id: u64, rating: u8) {
        if let Some(track) = self.data.track_mut(id) {
            track.rating = rating.min(5);
            self.dirty = true;
        }
    }

    pub fn rebuild_groups(&mut self) {
        let mut albums: HashMap<String, Album> = HashMap::new();
        let mut artists: HashMap<String, Artist> = HashMap::new();
        let mut genres: HashMap<String, Genre> = HashMap::new();

        for track in &self.data.tracks {
            let album_key = track.album_key();
            let album = albums.entry(album_key.clone()).or_insert_with(|| Album {
                key: album_key.clone(),
                title: track.display_album().to_string(),
                artist: track.album_artist_name().to_string(),
                year: track.year,
                track_ids: Vec::new(),
                art: None,
                duration: 0.0,
            });
            album.track_ids.push(track.id);
            album.duration += track.duration;
            if album.art.is_none() {
                album.art = track.art.clone();
            }
            if album.year.is_none() {
                album.year = track.year;
            }

            let artist_key = track.artist_key();
            let artist = artists.entry(artist_key.clone()).or_insert_with(|| Artist {
                key: artist_key.clone(),
                name: track.display_artist().to_string(),
                track_ids: Vec::new(),
                album_keys: Vec::new(),
                art: None,
            });
            artist.track_ids.push(track.id);
            if !artist.album_keys.contains(&album_key) {
                artist.album_keys.push(album_key);
            }
            if artist.art.is_none() {
                artist.art = track.art.clone();
            }

            let genre_key = track.genre_key();
            let genre = genres.entry(genre_key.clone()).or_insert_with(|| Genre {
                key: genre_key,
                name: track.display_genre().to_string(),
                track_ids: Vec::new(),
            });
            genre.track_ids.push(track.id);
        }

        let mut album_list: Vec<Album> = albums.into_values().collect();
        album_list.sort_by(|a, b| {
            normalize_key(&a.artist)
                .cmp(&normalize_key(&b.artist))
                .then_with(|| normalize_key(&a.title).cmp(&normalize_key(&b.title)))
        });
        for album in &mut album_list {
            album.track_ids.sort_by_key(|id| {
                self.data
                    .track(*id)
                    .map(|t| (t.disc_no.unwrap_or(1), t.track_no.unwrap_or(0)))
                    .unwrap_or((1, 0))
            });
        }

        let mut artist_list: Vec<Artist> = artists.into_values().collect();
        artist_list.sort_by(|a, b| normalize_key(&a.name).cmp(&normalize_key(&b.name)));

        let mut genre_list: Vec<Genre> = genres.into_values().collect();
        genre_list.sort_by(|a, b| normalize_key(&a.name).cmp(&normalize_key(&b.name)));

        self.albums = album_list;
        self.artists = artist_list;
        self.genres = genre_list;
    }

    pub fn album(&self, key: &str) -> Option<&Album> {
        self.albums.iter().find(|a| a.key == key)
    }

    pub fn artist(&self, key: &str) -> Option<&Artist> {
        self.artists.iter().find(|a| a.key == key)
    }

    pub fn genre(&self, key: &str) -> Option<&Genre> {
        self.genres.iter().find(|g| g.key == key)
    }

    pub fn search(&self, query: &str, kind: Option<MediaKind>) -> Vec<u64> {
        let terms: Vec<String> = query
            .split_whitespace()
            .map(normalize_key)
            .filter(|s| !s.is_empty())
            .collect();
        self.data
            .tracks
            .iter()
            .filter(|t| kind.is_none_or(|k| t.kind == k))
            .filter(|t| {
                if terms.is_empty() {
                    return true;
                }
                let haystack = normalize_key(&format!(
                    "{} {} {} {} {} {}",
                    t.display_title(),
                    t.display_artist(),
                    t.display_album(),
                    t.display_genre(),
                    t.year.map(|y| y.to_string()).unwrap_or_default(),
                    t.path.display()
                ));
                terms.iter().all(|term| haystack.contains(term))
            })
            .map(|t| t.id)
            .collect()
    }

    pub fn ids_for_view(
        &self,
        view: LibraryView,
        sort: SortSpec,
        query: &str,
        album_key: Option<&str>,
        artist_key: Option<&str>,
        genre_key: Option<&str>,
    ) -> Vec<u64> {
        let mut ids = match view {
            LibraryView::Songs => self.search(query, Some(MediaKind::Audio)),
            LibraryView::Videos => self.search(query, Some(MediaKind::Video)),
            LibraryView::Albums => {
                if let Some(key) = album_key {
                    self.album(key)
                        .map(|a| a.track_ids.clone())
                        .unwrap_or_default()
                } else {
                    self.albums
                        .iter()
                        .flat_map(|a| a.track_ids.iter().copied())
                        .filter(|id| {
                            self.track(*id)
                                .map(|t| t.kind == MediaKind::Audio)
                                .unwrap_or(false)
                        })
                        .collect()
                }
            }
            LibraryView::Artists => {
                if let Some(key) = artist_key {
                    self.artist(key)
                        .map(|a| a.track_ids.clone())
                        .unwrap_or_default()
                } else {
                    self.artists
                        .iter()
                        .flat_map(|a| a.track_ids.iter().copied())
                        .collect()
                }
            }
            LibraryView::Genres => {
                if let Some(key) = genre_key {
                    self.genre(key)
                        .map(|g| g.track_ids.clone())
                        .unwrap_or_default()
                } else {
                    self.genres
                        .iter()
                        .flat_map(|g| g.track_ids.iter().copied())
                        .collect()
                }
            }
            LibraryView::Playlist(id) => self
                .playlist(id)
                .map(|p| p.track_ids.clone())
                .unwrap_or_default(),
            LibraryView::Folder => self.data.tracks.iter().map(|t| t.id).collect(),
        };

        if !query.trim().is_empty() {
            let allowed: HashSet<u64> = self.search(query, None).into_iter().collect();
            ids.retain(|id| allowed.contains(id));
        }

        sort_track_ids(&self.data.tracks, &mut ids, sort.key, sort.ascending);
        ids
    }

    pub fn create_playlist(&mut self, name: &str) -> u64 {
        let mut playlist = Playlist::new(name.trim());
        if playlist.name.is_empty() {
            playlist.name = "New playlist".into();
        }
        let id = playlist.id;
        self.data.playlists.push(playlist);
        self.dirty = true;
        id
    }

    pub fn delete_playlist(&mut self, id: u64) -> bool {
        let before = self.data.playlists.len();
        self.data.playlists.retain(|p| p.id != id);
        let removed = before != self.data.playlists.len();
        if removed {
            self.dirty = true;
        }
        removed
    }

    pub fn rename_playlist(&mut self, id: u64, name: &str) {
        if let Some(playlist) = self.data.playlist_mut(id) {
            let name = name.trim();
            if !name.is_empty() {
                playlist.name = name.to_string();
                playlist.updated_at = now_secs();
                self.dirty = true;
            }
        }
    }

    pub fn add_to_playlist(&mut self, playlist_id: u64, track_ids: &[u64]) {
        if let Some(playlist) = self.data.playlist_mut(playlist_id) {
            for id in track_ids {
                if !playlist.track_ids.contains(id) {
                    playlist.track_ids.push(*id);
                }
            }
            playlist.updated_at = now_secs();
            self.dirty = true;
        }
    }

    pub fn remove_from_playlist(&mut self, playlist_id: u64, track_ids: &[u64]) {
        if let Some(playlist) = self.data.playlist_mut(playlist_id) {
            playlist.track_ids.retain(|id| !track_ids.contains(id));
            playlist.updated_at = now_secs();
            self.dirty = true;
        }
    }

    pub fn move_playlist_track(&mut self, playlist_id: u64, from: usize, to: usize) {
        if let Some(playlist) = self.data.playlist_mut(playlist_id) {
            if from < playlist.track_ids.len() && to < playlist.track_ids.len() {
                let id = playlist.track_ids.remove(from);
                playlist.track_ids.insert(to, id);
                playlist.updated_at = now_secs();
                self.dirty = true;
            }
        }
    }

    pub fn import_m3u(&mut self, path: &Path) -> Result<u64> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading playlist {}", path.display()))?;
        let base = path.parent().unwrap_or(Path::new("."));
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported playlist")
            .to_string();
        let playlist_id = self.create_playlist(&name);
        let mut ids = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let candidate = PathBuf::from(line);
            let candidate = if candidate.is_absolute() {
                candidate
            } else {
                base.join(candidate)
            };
            let canonical = crate::util::canonical_or_original(&candidate);
            if let Some(track) = self.data.track_by_path(&canonical) {
                ids.push(track.id);
            } else if let Some(track) = self.data.track_by_path(&candidate) {
                ids.push(track.id);
            }
        }
        self.add_to_playlist(playlist_id, &ids);
        Ok(playlist_id)
    }

    pub fn export_m3u(&self, playlist_id: u64, path: &Path) -> Result<usize> {
        let playlist = self
            .playlist(playlist_id)
            .ok_or_else(|| anyhow::anyhow!("playlist not found"))?;
        let mut text = String::from("#EXTM3U\n");
        let mut count = 0;
        for id in &playlist.track_ids {
            if let Some(track) = self.track(*id) {
                let secs = track.duration.round() as i64;
                text.push_str(&format!(
                    "#EXTINF:{secs},{} - {}\n{}\n",
                    track.display_artist(),
                    track.display_title(),
                    track.path.display()
                ));
                count += 1;
            }
        }
        std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
        Ok(count)
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let songs = self
            .data
            .tracks
            .iter()
            .filter(|t| t.kind == MediaKind::Audio)
            .count();
        let videos = self.data.tracks.len() - songs;
        (songs, videos, self.data.playlists.len())
    }

    pub fn sort_spec_for_view(&self, view: LibraryView) -> SortSpec {
        match view {
            LibraryView::Videos => SortSpec {
                key: SortKey::Title,
                ascending: true,
            },
            _ => SortSpec::default(),
        }
    }

    pub fn make_playlist_from_paths(&mut self, name: &str, paths: &[PathBuf]) -> u64 {
        let id = self.create_playlist(name);
        let mut ids = Vec::new();
        for path in paths {
            let canonical = crate::util::canonical_or_original(path);
            if let Some(track) = self.data.track_by_path(&canonical) {
                ids.push(track.id);
            }
        }
        self.add_to_playlist(id, &ids);
        id
    }

    pub fn unique_playlist_name(&self, base: &str) -> String {
        if !self.data.playlists.iter().any(|p| p.name == base) {
            return base.to_string();
        }
        for n in 2..1000 {
            let candidate = format!("{base} ({n})");
            if !self.data.playlists.iter().any(|p| p.name == candidate) {
                return candidate;
            }
        }
        format!("{base} {}", stable_id_str(base))
    }
}
