//! Tag and stream metadata extraction. Audio uses lofty (pure Rust); video and
//! unusual audio formats fall back to ffprobe.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;

use crate::media::models::VideoInfo;
use crate::types::MediaKind;
use crate::util::{clean_file_stem, file_extension_lower};

#[derive(Debug, Clone, Default)]
pub struct PictureData {
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct TrackMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u16>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration: f64,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bitrate: Option<u32>,
    pub video: Option<VideoInfo>,
    pub picture: Option<PictureData>,
}

impl TrackMeta {
    pub fn with_filename_defaults(mut self, path: &Path) -> Self {
        if self.title.as_deref().map(str::trim).unwrap_or("").is_empty() {
            self.title = Some(clean_file_stem(path));
        }
        self
    }
}

pub fn read_track_metadata(path: &Path, kind: MediaKind) -> Result<TrackMeta> {
    let ext = file_extension_lower(path);
    let is_video_container = kind == MediaKind::Video
        || matches!(
            ext.as_str(),
            "mp4" | "m4v" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "mpg" | "mpeg" | "ts"
                | "m2ts" | "ogv" | "flv" | "3gp"
        );

    if is_video_container {
        return ffprobe_metadata(path).map(|m| m.with_filename_defaults(path));
    }

    match lofty_metadata(path) {
        Ok(meta) => Ok(meta.with_filename_defaults(path)),
        Err(err) => {
            log::debug!(
                "lofty could not read {} ({err}); trying ffprobe",
                path.display()
            );
            ffprobe_metadata(path).map(|m| m.with_filename_defaults(path))
        }
    }
}

fn lofty_metadata(path: &Path) -> Result<TrackMeta> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{Accessor, ItemKey};

    let tagged = lofty::read_from_path(path)
        .with_context(|| format!("reading tags from {}", path.display()))?;
    let props = tagged.properties();
    let mut meta = TrackMeta {
        duration: props.duration().as_secs_f64(),
        sample_rate: props.sample_rate(),
        channels: props.channels(),
        bitrate: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        ..Default::default()
    };

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        meta.title = tag.title().map(|s| s.to_string());
        meta.artist = tag.artist().map(|s| s.to_string());
        meta.album = tag.album().map(|s| s.to_string());
        meta.genre = tag.genre().map(|s| s.to_string());
        meta.track_no = tag.track();
        meta.disc_no = tag.disk();
        meta.year = tag.date().map(|d| d.year);
        meta.album_artist = tag
            .get_string(ItemKey::AlbumArtist)
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty());

        if let Some(pic) = tag.pictures().first() {
            meta.picture = Some(PictureData {
                data: pic.data().to_vec(),
            });
        }
    }

    if meta.duration <= 0.0 {
        return Err(anyhow!("no duration"));
    }
    Ok(meta)
}

#[derive(Debug, Deserialize)]
struct FfprobeOutput {
    format: Option<FfprobeFormat>,
    #[serde(default)]
    streams: Vec<FfprobeStream>,
}

#[derive(Debug, Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
    bit_rate: Option<String>,
    format_name: Option<String>,
    #[serde(default)]
    tags: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    bit_rate: Option<String>,
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    disposition: HashMap<String, i32>,
}

fn ffprobe_metadata(path: &Path) -> Result<TrackMeta> {
    let output = Command::new("ffprobe")
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(path)
        .output()
        .context("running ffprobe")?;

    if !output.status.success() {
        return Err(anyhow!(
            "ffprobe failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let probe: FfprobeOutput =
        serde_json::from_slice(&output.stdout).context("parsing ffprobe output")?;

    let mut meta = TrackMeta::default();
    if let Some(format) = &probe.format {
        meta.duration = parse_f64(format.duration.as_deref()).unwrap_or(0.0);
        meta.bitrate = parse_u32(format.bit_rate.as_deref());
        apply_tags(&mut meta, &format.tags);
        let _ = &format.format_name;
    }

    let audio_stream = probe
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"));
    if let Some(stream) = audio_stream {
        meta.sample_rate = parse_u32(stream.sample_rate.as_deref());
        meta.channels = stream.channels.map(|c| c as u8);
        meta.bitrate = meta.bitrate.or_else(|| parse_u32(stream.bit_rate.as_deref()));
        apply_tags(&mut meta, &stream.tags);
    }

    let video_stream = probe.streams.iter().find(|s| {
        s.codec_type.as_deref() == Some("video")
            && s.disposition.get("attached_pic").copied().unwrap_or(0) == 0
    });

    if let Some(stream) = video_stream {
        let width = stream.width.unwrap_or(0);
        let height = stream.height.unwrap_or(0);
        let fps = parse_fps(stream.avg_frame_rate.as_deref())
            .or_else(|| parse_fps(stream.r_frame_rate.as_deref()))
            .unwrap_or(0.0);
        meta.video = Some(VideoInfo {
            width,
            height,
            fps,
            has_audio: audio_stream.is_some(),
            codec: stream.codec_name.clone().unwrap_or_default(),
        });
    }

    if meta.duration <= 0.0 && meta.video.is_none() {
        return Err(anyhow!("no duration or video stream"));
    }

    Ok(meta)
}

fn apply_tags(meta: &mut TrackMeta, tags: &HashMap<String, String>) {
    let get = |names: &[&str]| -> Option<String> {
        for name in names {
            for (key, value) in tags {
                if key.eq_ignore_ascii_case(name) && !value.trim().is_empty() {
                    return Some(value.trim().to_string());
                }
            }
        }
        None
    };

    if meta.title.is_none() {
        meta.title = get(&["title", "TIT2", "TITLE"]);
    }
    if meta.artist.is_none() {
        meta.artist = get(&["artist", "TPE1", "ARTIST", "album_artist", "albumartist"]);
    }
    if meta.album_artist.is_none() {
        meta.album_artist = get(&["album_artist", "albumartist", "TPE2", "ALBUMARTIST"]);
    }
    if meta.album.is_none() {
        meta.album = get(&["album", "TALB", "ALBUM"]);
    }
    if meta.genre.is_none() {
        meta.genre = get(&["genre", "TCON", "GENRE"]);
    }
    if meta.track_no.is_none() {
        meta.track_no = get(&["track", "TRCK", "TRACKNUMBER"])
            .and_then(|v| v.split('/').next().and_then(|s| s.trim().parse().ok()));
    }
    if meta.disc_no.is_none() {
        meta.disc_no = get(&["disc", "TPOS", "DISCNUMBER"])
            .and_then(|v| v.split('/').next().and_then(|s| s.trim().parse().ok()));
    }
    if meta.year.is_none() {
        meta.year = get(&["date", "year", "TDRC", "TYER", "DATE"])
            .and_then(|v| v.get(..4).and_then(|s| s.parse().ok()));
    }
}

fn parse_f64(text: Option<&str>) -> Option<f64> {
    let text = text?.trim();
    if text.eq_ignore_ascii_case("N/A") {
        return None;
    }
    text.parse().ok()
}

fn parse_u32(text: Option<&str>) -> Option<u32> {
    let text = text?.trim();
    if text.eq_ignore_ascii_case("N/A") {
        return None;
    }
    text.parse().ok()
}

fn parse_fps(text: Option<&str>) -> Option<f32> {
    let text = text?.trim();
    if let Some((num, den)) = text.split_once('/') {
        let num: f32 = num.parse().ok()?;
        let den: f32 = den.parse().ok()?;
        if den > 0.0 {
            return Some(num / den);
        }
        None
    } else {
        text.parse().ok()
    }
}
