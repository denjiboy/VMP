//! Native desktop integration. File pickers use zenity, which is present on
//! most GTK desktops; if it is missing the picker simply reports "cancelled"
//! instead of blocking the player.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

const MEDIA_FILTER: &str = "Media files | *.mp3 *.flac *.wav *.ogg *.oga *.opus *.m4a *.aac *.wma *.aif *.aiff *.mka *.mp4 *.m4v *.mkv *.webm *.avi *.mov *.wmv *.mpg *.mpeg *.ts *.m2ts *.ogv *.3gp";

fn run_zenity(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("zenity")
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

pub fn pick_folder_blocking(title: &str) -> Option<PathBuf> {
    run_zenity(&[
        "--file-selection",
        "--directory",
        "--title",
        title,
        "--width=760",
    ])
    .map(PathBuf::from)
}

pub fn pick_media_blocking() -> Vec<PathBuf> {
    run_zenity(&[
        "--file-selection",
        "--multiple",
        "--separator=\n",
        "--title",
        "Add media to VMP",
        "--file-filter",
        MEDIA_FILTER,
        "--width=860",
    ])
    .map(|text| text.lines().map(PathBuf::from).collect())
    .unwrap_or_default()
}

pub fn pick_playlist_blocking() -> Option<PathBuf> {
    run_zenity(&[
        "--file-selection",
        "--title",
        "Import playlist",
        "--file-filter",
        "Playlists | *.m3u *.m3u8",
        "--width=760",
    ])
    .map(PathBuf::from)
}

pub fn save_playlist_blocking(default_name: &str) -> Option<PathBuf> {
    let filename = format!(
        "{}.m3u",
        crate::util::sanitize_filename(default_name)
    );
    run_zenity(&[
        "--file-selection",
        "--save",
        "--confirm-overwrite",
        "--title",
        "Export playlist",
        "--filename",
        &filename,
        "--file-filter",
        "M3U playlist | *.m3u",
        "--width=760",
    ])
    .map(PathBuf::from)
}

pub fn pick_destination_blocking() -> Option<PathBuf> {
    run_zenity(&[
        "--file-selection",
        "--directory",
        "--title",
        "Choose a sync destination",
        "--width=760",
    ])
    .map(PathBuf::from)
}

pub fn pick_skin_blocking() -> Option<PathBuf> {
    run_zenity(&[
        "--file-selection",
        "--title",
        "Import a skin",
        "--file-filter",
        "VMP or Windows Media Player skins | *.wmz *.wms *.vmps",
        "--width=760",
    ])
    .map(PathBuf::from)
}

/// Spawns a folder picker without blocking the UI. The receiver yields `None`
/// when the dialog is cancelled or zenity is unavailable.
pub fn spawn_folder_pick(title: &str) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let title = title.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(pick_folder_blocking(&title));
    });
    rx
}

pub fn spawn_media_pick() -> Receiver<Vec<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(pick_media_blocking());
    });
    rx
}

pub fn spawn_playlist_pick() -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(pick_playlist_blocking());
    });
    rx
}

pub fn spawn_skin_pick() -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(pick_skin_blocking());
    });
    rx
}

pub fn spawn_save_playlist(name: &str) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let name = name.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(save_playlist_blocking(&name));
    });
    rx
}

pub fn spawn_destination_pick() -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(pick_destination_blocking());
    });
    rx
}

/// Copies text to the Wayland/X11 clipboard via wl-copy or xclip, if present.
pub fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    for (program, args) in [
        ("wl-copy", vec![]),
        ("xclip", vec!["-selection", "clipboard"]),
        ("xsel", vec!["--clipboard", "--input"]),
    ] {
        if let Ok(mut child) = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
            return true;
        }
    }
    false
}

pub fn has_command(name: &str) -> bool {
    std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {} >/dev/null 2>&1", name))
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
