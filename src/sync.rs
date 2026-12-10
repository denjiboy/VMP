//! Sync-to-folder: copies selected tracks into a device-friendly folder tree,
//! with byte-level progress and cancellation. This is the Linux equivalent of
//! WMP's "Sync" tab and works with USB sticks, SD cards and phones mounted as
//! mass storage.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use crate::media::models::Track;
use crate::types::MediaKind;
use crate::util::{sanitize_filename, stable_id_str};

#[derive(Debug)]
pub struct SyncProgress {
    pub total_files: AtomicUsize,
    pub done_files: AtomicUsize,
    pub total_bytes: AtomicU64,
    pub done_bytes: AtomicU64,
    pub failed: AtomicUsize,
    pub skipped: AtomicUsize,
    pub finished: AtomicBool,
    pub cancelled: AtomicBool,
    pub current: Mutex<String>,
    pub error: Mutex<Option<String>>,
}

impl SyncProgress {
    fn new(total_files: usize, total_bytes: u64) -> Self {
        Self {
            total_files: AtomicUsize::new(total_files),
            done_files: AtomicUsize::new(0),
            total_bytes: AtomicU64::new(total_bytes),
            done_bytes: AtomicU64::new(0),
            failed: AtomicUsize::new(0),
            skipped: AtomicUsize::new(0),
            finished: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            current: Mutex::new(String::new()),
            error: Mutex::new(None),
        }
    }

    pub fn fraction(&self) -> f32 {
        let total = self.total_bytes.load(Ordering::Relaxed);
        if total > 0 {
            (self.done_bytes.load(Ordering::Relaxed) as f32 / total as f32).clamp(0.0, 1.0)
        } else {
            let total = self.total_files.load(Ordering::Relaxed);
            if total == 0 {
                0.0
            } else {
                self.done_files.load(Ordering::Relaxed) as f32 / total as f32
            }
        }
    }

    pub fn snapshot(&self) -> SyncSnapshot {
        SyncSnapshot {
            total_files: self.total_files.load(Ordering::Relaxed),
            done_files: self.done_files.load(Ordering::Relaxed),
            total_bytes: self.total_bytes.load(Ordering::Relaxed),
            done_bytes: self.done_bytes.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            finished: self.finished.load(Ordering::Relaxed),
            cancelled: self.cancelled.load(Ordering::Relaxed),
            current: self.current.lock().map(|s| s.clone()).unwrap_or_default(),
            error: self.error.lock().ok().and_then(|e| e.clone()),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SyncSnapshot {
    pub total_files: usize,
    pub done_files: usize,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub failed: usize,
    pub skipped: usize,
    pub finished: bool,
    pub cancelled: bool,
    pub current: String,
    pub error: Option<String>,
}

pub struct SyncJob {
    pub progress: Arc<SyncProgress>,
    pub destination: PathBuf,
    thread: Option<JoinHandle<()>>,
}

impl SyncJob {
    pub fn start(tracks: Vec<Track>, destination: PathBuf) -> Self {
        let total_bytes: u64 = tracks.iter().map(|t| t.size).sum();
        let progress = Arc::new(SyncProgress::new(tracks.len(), total_bytes));
        let thread_progress = Arc::clone(&progress);
        let thread_destination = destination.clone();
        let thread = thread::Builder::new()
            .name("vmp-sync".into())
            .spawn(move || {
                run_sync(tracks, &thread_destination, &thread_progress);
            })
            .ok();
        Self {
            progress,
            destination,
            thread,
        }
    }

    pub fn cancel(&self) {
        self.progress.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn snapshot(&self) -> SyncSnapshot {
        self.progress.snapshot()
    }

    pub fn is_running(&self) -> bool {
        !self.progress.finished.load(Ordering::Relaxed)
            && !self.progress.cancelled.load(Ordering::Relaxed)
    }

    pub fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_sync(tracks: Vec<Track>, destination: &Path, progress: &SyncProgress) {
    let mut copied: Vec<(Track, PathBuf)> = Vec::new();

    for track in tracks {
        if progress.cancelled.load(Ordering::SeqCst) {
            break;
        }
        if let Ok(mut current) = progress.current.lock() {
            *current = track.display_title().to_string();
        }

        let mut dest = destination_for(&track, destination);
        if let Some(parent) = dest.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                record_error(progress, &format!("creating {}: {err}", parent.display()));
                progress.failed.fetch_add(1, Ordering::Relaxed);
                progress.done_files.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        }

        if dest.is_file() {
            if let Ok(meta) = dest.metadata() {
                if meta.len() == track.size {
                    progress.skipped.fetch_add(1, Ordering::Relaxed);
                    progress.done_files.fetch_add(1, Ordering::Relaxed);
                    progress
                        .done_bytes
                        .fetch_add(track.size, Ordering::Relaxed);
                    copied.push((track, dest));
                    continue;
                }
            }
            // Never overwrite a different file that happens to share a name.
            dest = unique_destination(dest);
        }

        match copy_with_progress(&track.path, &dest, progress) {
            Ok(bytes) => {
                let _ = bytes;
                progress.done_files.fetch_add(1, Ordering::Relaxed);
                copied.push((track, dest));
            }
            Err(err) => {
                record_error(
                    progress,
                    &format!("{}: {err}", track.display_title()),
                );
                progress.failed.fetch_add(1, Ordering::Relaxed);
                progress.done_files.fetch_add(1, Ordering::Relaxed);
                let _ = std::fs::remove_file(&dest);
            }
        }
    }

    if !progress.cancelled.load(Ordering::SeqCst) {
        write_playlist(&copied, destination);
    }
    if let Ok(mut current) = progress.current.lock() {
        current.clear();
    }
    progress.finished.store(true, Ordering::SeqCst);
}

fn copy_with_progress(
    source: &Path,
    destination: &Path,
    progress: &SyncProgress,
) -> std::io::Result<u64> {
    let mut input = File::open(source)?;
    let mut output = File::create(destination)?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        if progress.cancelled.load(Ordering::SeqCst) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
        total += read as u64;
        progress.done_bytes.fetch_add(read as u64, Ordering::Relaxed);
    }
    output.flush()?;
    Ok(total)
}

fn destination_for(track: &Track, root: &Path) -> PathBuf {
    let ext = track.extension();
    match track.kind {
        MediaKind::Audio => {
            let artist = sanitize_filename(track.album_artist_name());
            let album = sanitize_filename(track.display_album());
            let title = sanitize_filename(track.display_title());
            let file = match track.track_no {
                Some(no) if no > 0 => format!("{no:02} {title}.{ext}"),
                _ => format!("{title}.{ext}"),
            };
            root.join("Music").join(artist).join(album).join(file)
        }
        MediaKind::Video => {
            let title = sanitize_filename(track.display_title());
            root.join("Videos").join(format!("{title}.{ext}"))
        }
    }
}

fn unique_destination(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("track")
        .to_string();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    for n in 2..500 {
        let candidate = if ext.is_empty() {
            parent.join(format!("{stem} ({n})"))
        } else {
            parent.join(format!("{stem} ({n}).{ext}"))
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem} ({})", stable_id_str(&stem)))
}

fn record_error(progress: &SyncProgress, message: &str) {
    log::warn!("sync: {message}");
    if let Ok(mut slot) = progress.error.lock() {
        if slot.is_none() {
            *slot = Some(message.to_string());
        }
    }
}

fn write_playlist(copied: &[(Track, PathBuf)], root: &Path) {
    if copied.is_empty() {
        return;
    }
    let mut text = String::from("#EXTM3U\n");
    for (track, path) in copied {
        let relative = path.strip_prefix(root).unwrap_or(path);
        text.push_str(&format!(
            "#EXTINF:{},{}\n{}\n",
            track.duration.round() as i64,
            format!("{} - {}", track.display_artist(), track.display_title()),
            relative.display()
        ));
    }
    let playlist = root.join("vmp-sync.m3u");
    if let Err(err) = std::fs::write(&playlist, text) {
        log::warn!("could not write sync playlist: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitises_destination_names() {
        assert_eq!(sanitize_filename("AC/DC"), "AC_DC");
    }
}
