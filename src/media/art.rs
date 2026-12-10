//! Album-art extraction, normalisation and video thumbnail generation.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use image::{ImageFormat, ImageReader};

const MAX_ART_SIZE: u32 = 640;

/// Decodes embedded artwork and writes a normalised JPEG into the art cache.
pub fn save_embedded_art(id: u64, data: &[u8], art_dir: &Path) -> Option<PathBuf> {
    if data.is_empty() {
        return None;
    }
    let dest = art_dir.join(format!("{id:016x}.jpg"));
    if dest.is_file() {
        return Some(dest);
    }

    let reader = ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let image = reader.decode().ok()?;
    let image = if image.width() > MAX_ART_SIZE || image.height() > MAX_ART_SIZE {
        image.thumbnail(MAX_ART_SIZE, MAX_ART_SIZE)
    } else {
        image
    };
    let rgb = image.to_rgb8();
    let mut output = std::fs::File::create(&dest).ok()?;
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, 88);
    encoder.encode_image(&rgb).ok()?;
    Some(dest)
}

/// Generates a thumbnail from a video file if one does not exist yet.
pub fn video_thumbnail(
    id: u64,
    path: &Path,
    duration: f64,
    art_dir: &Path,
) -> Option<PathBuf> {
    let dest = art_dir.join(format!("{id:016x}.jpg"));
    if dest.is_file() {
        return Some(dest);
    }
    let seek = (duration * 0.12).clamp(1.0, 20.0);
    let status = Command::new("timeout")
        .arg("20")
        .arg("ffmpeg")
        .arg("-nostdin")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .arg("-ss")
        .arg(format!("{seek:.2}"))
        .arg("-i")
        .arg(path)
        .arg("-frames:v")
        .arg("1")
        .arg("-vf")
        .arg("scale=640:-2:force_original_aspect_ratio=decrease")
        .arg("-q:v")
        .arg("3")
        .arg(&dest)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;

    if status.success() && dest.is_file() {
        Some(dest)
    } else {
        let _ = std::fs::remove_file(&dest);
        None
    }
}

/// Re-encodes an existing image file into the cache (used for external cover files).
pub fn import_cover(id: u64, source: &Path, art_dir: &Path) -> Option<PathBuf> {
    let dest = art_dir.join(format!("{id:016x}.jpg"));
    if dest.is_file() {
        return Some(dest);
    }
    let image = ImageReader::open(source).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let image = if image.width() > MAX_ART_SIZE || image.height() > MAX_ART_SIZE {
        image.thumbnail(MAX_ART_SIZE, MAX_ART_SIZE)
    } else {
        image
    };
    image
        .to_rgb8()
        .save_with_format(&dest, ImageFormat::Jpeg)
        .ok()?;
    Some(dest)
}

/// Looks for common cover filenames next to an audio file.
pub fn find_sidecar_cover(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "album.jpg"] {
        let candidate = parent.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
