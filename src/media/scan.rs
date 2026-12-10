//! Background library scanner. Emits incremental results so the UI can update
//! while large folders are being indexed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;

use walkdir::{DirEntry, WalkDir};

use crate::media::art;
use crate::media::metadata::read_track_metadata;
use crate::media::models::{Track, VideoInfo};
use crate::types::MediaKind;
use crate::util::{
    canonical_or_original, is_audio_ext, is_video_ext, mtime_secs, now_secs, stable_id,
};

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub folders: Vec<(PathBuf, MediaKind)>,
    pub existing: HashMap<u64, Track>,
    pub art_dir: PathBuf,
    pub make_video_thumbnails: bool,
}

#[derive(Debug)]
pub enum ScanEvent {
    Started {
        total: usize,
    },
    Track {
        track: Box<Track>,
        is_new: bool,
    },
    Progress {
        done: usize,
        total: usize,
        added: usize,
        updated: usize,
        failed: usize,
    },
    Warning(String),
    Finished {
        seen: HashSet<u64>,
        added: usize,
        updated: usize,
        removed: usize,
        failed: usize,
        cancelled: bool,
    },
}

pub fn spawn_scan(
    options: ScanOptions,
    tx: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("vmp-library-scan".into())
        .spawn(move || run_scan(options, tx, cancel))
        .expect("spawning scanner thread")
}

fn run_scan(options: ScanOptions, tx: Sender<ScanEvent>, cancel: Arc<AtomicBool>) {
    let mut files: Vec<(PathBuf, MediaKind)> = Vec::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    for (folder, kind) in &options.folders {
        if !folder.is_dir() {
            continue;
        }
        let walker = WalkDir::new(folder)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| include_entry(entry));
        for entry in walker.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let path = canonical_or_original(entry.path());
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let matches_kind = match kind {
                MediaKind::Audio => is_audio_ext(ext),
                MediaKind::Video => is_video_ext(ext),
            };
            if matches_kind && seen_paths.insert(path.clone()) {
                files.push((path, *kind));
            }
        }
    }

    files.sort_by(|a, b| a.0.cmp(&b.0));
    let total = files.len();
    let _ = tx.send(ScanEvent::Started { total });

    let mut seen_ids: HashSet<u64> = HashSet::with_capacity(total);
    let mut added = 0usize;
    let mut updated = 0usize;
    let mut failed = 0usize;
    let mut warnings = 0usize;

    for (index, (path, kind)) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        let id = stable_id(path);
        seen_ids.insert(id);
        let existing = options.existing.get(&id);
        let metadata = std::fs::metadata(path).ok();
        let mtime = metadata.as_ref().map(mtime_secs).unwrap_or(0);
        let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);

        let unchanged = existing
            .map(|t| t.mtime == mtime && t.size == size && t.art.as_ref().is_none_or(|a| a.is_file()))
            .unwrap_or(false);

        if unchanged {
            if let Some(track) = existing {
                let _ = tx.send(ScanEvent::Track {
                    track: Box::new(track.clone()),
                    is_new: false,
                });
            }
        } else {
            match build_track(path, *kind, id, mtime, size, existing, &options) {
                Ok(track) => {
                    let is_new = existing.is_none();
                    if is_new {
                        added += 1;
                    } else {
                        updated += 1;
                    }
                    let _ = tx.send(ScanEvent::Track {
                        track: Box::new(track),
                        is_new,
                    });
                }
                Err(err) => {
                    failed += 1;
                    if warnings < 12 {
                        warnings += 1;
                        let _ = tx.send(ScanEvent::Warning(format!(
                            "{}: {err}",
                            path.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file")
                        )));
                    }
                    log::debug!("skipping {}: {err}", path.display());
                }
            }
        }

        let _ = tx.send(ScanEvent::Progress {
            done: index + 1,
            total,
            added,
            updated,
            failed,
        });
    }

    let cancelled = cancel.load(Ordering::Relaxed);
    let _ = tx.send(ScanEvent::Finished {
        seen: seen_ids,
        added,
        updated,
        removed: 0,
        failed,
        cancelled,
    });
}

fn include_entry(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if name.starts_with('.') {
        return false;
    }
    if entry.file_type().is_dir() {
        // Skip obvious non-media folders to keep scans quick.
        !matches!(
            name.to_ascii_lowercase().as_str(),
            "node_modules" | "target" | "__pycache__" | ".git" | "lost+found"
        )
    } else {
        true
    }
}

fn build_track(
    path: &Path,
    kind: MediaKind,
    id: u64,
    mtime: u64,
    size: u64,
    existing: Option<&Track>,
    options: &ScanOptions,
) -> anyhow::Result<Track> {
    let meta = read_track_metadata(path, kind)?;

    let mut art_path = None;
    if let Some(picture) = &meta.picture {
        art_path = art::save_embedded_art(id, &picture.data, &options.art_dir);
    }
    if art_path.is_none() {
        if let Some(cover) = art::find_sidecar_cover(path) {
            art_path = art::import_cover(id, &cover, &options.art_dir);
        }
    }
    if art_path.is_none() && kind == MediaKind::Video && options.make_video_thumbnails {
        art_path = art::video_thumbnail(id, path, meta.duration, &options.art_dir);
    }

    let video = meta.video.or_else(|| {
        if kind == MediaKind::Video {
            Some(VideoInfo::default())
        } else {
            None
        }
    });

    let now = now_secs();
    Ok(Track {
        id,
        path: path.to_path_buf(),
        kind,
        title: meta.title.unwrap_or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Unknown")
                .to_string()
        }),
        artist: meta.artist.unwrap_or_default(),
        album_artist: meta.album_artist.unwrap_or_default(),
        album: meta.album.unwrap_or_default(),
        genre: meta.genre.unwrap_or_default(),
        year: meta.year,
        track_no: meta.track_no,
        disc_no: meta.disc_no,
        duration: meta.duration,
        sample_rate: meta.sample_rate,
        channels: meta.channels,
        bitrate: meta.bitrate,
        size,
        mtime,
        added_at: existing.map(|t| t.added_at).unwrap_or(now),
        art: art_path,
        video,
        play_count: existing.map(|t| t.play_count).unwrap_or(0),
        last_played: existing.and_then(|t| t.last_played),
        rating: existing.map(|t| t.rating).unwrap_or(0),
    })
}
