//! PCM sources. Symphonia handles common audio formats in pure Rust; ffmpeg is
//! used for video containers and audio formats Symphonia cannot decode.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

use crate::types::MediaKind;
use crate::util::file_extension_lower;

pub const OUTPUT_RATE: u32 = 48_000;

/// A source of interleaved stereo f32 PCM at 48 kHz.
pub trait PcmSource: Send {
    /// Fills `out` with up to `frames` stereo frames. Returns the number of
    /// frames produced; 0 means end of stream.
    fn read(&mut self, out: &mut Vec<f32>, frames: usize) -> Result<usize, String>;
}

pub fn open_source(
    path: &Path,
    kind: MediaKind,
    start_secs: f64,
) -> Result<Box<dyn PcmSource>, String> {
    if kind == MediaKind::Audio {
        match SymphoniaSource::open(path, start_secs) {
            Ok(source) => return Ok(Box::new(source)),
            Err(err) => {
                log::info!(
                    "symphonia cannot play {} ({err}); falling back to ffmpeg",
                    path.display()
                );
            }
        }
    }
    Ok(Box::new(FfmpegSource::open(path, start_secs)?))
}

struct SymphoniaSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    source_rate: u32,
    source_channels: usize,
    resampler: LinearResampler,
    pending: VecDeque<f32>,
    eof: bool,
    skip_frames: u64,
    scratch: Vec<f32>,
}

impl SymphoniaSource {
    fn open(path: &Path, start_secs: f64) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open: {e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        let ext = file_extension_lower(path);
        if !ext.is_empty() {
            hint.with_extension(&ext);
        }

        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| format!("probe: {e}"))?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| "no audio track".to_string())?;
        let track_id = track.id;
        let time_base = track.time_base;
        let codec_params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| "no audio codec parameters".to_string())?
            .clone();

        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
            .map_err(|e| format!("decoder: {e}"))?;

        let mut source = Self {
            format,
            decoder,
            track_id,
            source_rate: 48_000,
            source_channels: 2,
            resampler: LinearResampler::new(48_000),
            pending: VecDeque::new(),
            eof: false,
            skip_frames: 0,
            scratch: Vec::new(),
        };

        if start_secs > 0.05 {
            let time = Time::try_from_secs_f64(start_secs)
                .ok_or_else(|| "invalid seek position".to_string())?;
            let seeked = source
                .format
                .seek(
                    SeekMode::Accurate,
                    SeekTo::Time {
                        time,
                        track_id: Some(track_id),
                    },
                )
                .map_err(|e| format!("seek: {e}"))?;
            source.decoder.reset();

            let actual = time_base
                .and_then(|tb| tb.calc_time(seeked.actual_ts))
                .map(|t| t.as_secs_f64())
                .unwrap_or(0.0);
            let skip = ((start_secs - actual).max(0.0) * 48_000.0).round() as u64;
            source.skip_frames = skip;
            log::debug!(
                "seek {} -> actual {actual:.3}s, skipping {skip} frames",
                path.display()
            );
        }

        Ok(source)
    }

    fn decode_more(&mut self) -> Result<bool, String> {
        loop {
            if self.eof {
                return Ok(false);
            }
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.eof = true;
                    return Ok(false);
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.eof = true;
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    return Err("stream reset required".into());
                }
                Err(err) => return Err(format!("read packet: {err}")),
            };

            if packet.track_id != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&packet) {
                Ok(buffer) => buffer,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.eof = true;
                    return Ok(false);
                }
                Err(err) => return Err(format!("decode: {err}")),
            };

            let spec = decoded.spec();
            let rate = spec.rate();
            let channels = spec.channels().count().max(1);
            if rate != self.source_rate || channels != self.source_channels {
                self.source_rate = rate;
                self.source_channels = channels;
                self.resampler = LinearResampler::new(rate);
                log::debug!("audio stream changed to {rate} Hz, {channels} ch");
            }

            let count = decoded.samples_interleaved();
            if count == 0 {
                continue;
            }
            self.scratch.resize(count, 0.0f32);
            decoded.copy_to_slice_interleaved(&mut self.scratch);

            let frames = count / channels;
            let mut frame_index = 0usize;
            if self.skip_frames > 0 {
                let skip = (self.skip_frames as usize).min(frames);
                self.skip_frames -= skip as u64;
                frame_index = skip;
            }

            while frame_index < frames {
                let base = frame_index * channels;
                let left = self.scratch[base];
                let right = if channels >= 2 {
                    self.scratch[base + 1]
                } else {
                    left
                };
                self.resampler.push(left, right, &mut self.pending);
                frame_index += 1;
            }

            if !self.pending.is_empty() {
                return Ok(true);
            }
        }
    }
}

impl PcmSource for SymphoniaSource {
    fn read(&mut self, out: &mut Vec<f32>, frames: usize) -> Result<usize, String> {
        out.clear();
        let wanted = frames * 2;
        while out.len() < wanted {
            while out.len() + 2 <= wanted && self.pending.len() >= 2 {
                out.push(self.pending.pop_front().unwrap());
                out.push(self.pending.pop_front().unwrap());
            }
            if out.len() >= wanted {
                break;
            }
            match self.decode_more() {
                Ok(true) => continue,
                Ok(false) => break,
                Err(err) => return Err(err),
            }
        }
        Ok(out.len() / 2)
    }
}

struct LinearResampler {
    ratio: f64,
    t: f64,
    prev_l: f32,
    prev_r: f32,
    cur_l: f32,
    cur_r: f32,
    prev_index: f64,
    input_index: f64,
    initialized: bool,
}

impl LinearResampler {
    fn new(source_rate: u32) -> Self {
        Self {
            ratio: source_rate as f64 / OUTPUT_RATE as f64,
            t: 0.0,
            prev_l: 0.0,
            prev_r: 0.0,
            cur_l: 0.0,
            cur_r: 0.0,
            prev_index: 0.0,
            input_index: 0.0,
            initialized: false,
        }
    }

    fn push(&mut self, left: f32, right: f32, out: &mut VecDeque<f32>) {
        if !self.initialized {
            self.prev_l = left;
            self.prev_r = right;
            self.cur_l = left;
            self.cur_r = right;
            self.prev_index = 0.0;
            self.input_index = 0.0;
            self.initialized = true;
        } else {
            self.prev_l = self.cur_l;
            self.prev_r = self.cur_r;
            self.cur_l = left;
            self.cur_r = right;
            self.prev_index = self.input_index;
            self.input_index += 1.0;
        }

        // Emit all output samples whose source position lies before the current input frame.
        while self.t <= self.input_index + 1e-9 {
            let span = self.input_index - self.prev_index;
            let frac = if span > 0.0 {
                ((self.t - self.prev_index) / span) as f32
            } else {
                0.0
            };
            out.push_back(self.prev_l + (self.cur_l - self.prev_l) * frac);
            out.push_back(self.prev_r + (self.cur_r - self.prev_r) * frac);
            self.t += self.ratio;
        }
    }
}

struct FfmpegSource {
    child: Child,
    stdout: ChildStdout,
    pending: Vec<u8>,
    scratch: Vec<u8>,
    eof: bool,
}

impl FfmpegSource {
    fn open(path: &Path, start_secs: f64) -> Result<Self, String> {
        let mut command = Command::new("ffmpeg");
        command
            .arg("-nostdin")
            .arg("-loglevel")
            .arg("error")
            .arg("-hide_banner");
        if start_secs > 0.05 {
            command.arg("-ss").arg(format!("{start_secs:.3}"));
        }
        command
            .arg("-i")
            .arg(path)
            .arg("-vn")
            .arg("-ac")
            .arg("2")
            .arg("-ar")
            .arg("48000")
            .arg("-f")
            .arg("f32le")
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = command
            .spawn()
            .map_err(|e| format!("could not start ffmpeg: {e}"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg produced no stdout".to_string())?;
        Ok(Self {
            child,
            stdout,
            pending: Vec::with_capacity(64 * 1024),
            scratch: vec![0u8; 32 * 1024],
            eof: false,
        })
    }
}

impl PcmSource for FfmpegSource {
    fn read(&mut self, out: &mut Vec<f32>, frames: usize) -> Result<usize, String> {
        out.clear();
        let wanted_samples = frames * 2;
        let wanted_bytes = wanted_samples * 4;

        while self.pending.len() < wanted_bytes && !self.eof {
            let n = match self.stdout.read(&mut self.scratch) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(n) => n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(format!("ffmpeg read: {err}")),
            };
            self.pending.extend_from_slice(&self.scratch[..n]);
        }

        let available_samples = self.pending.len() / 4;
        let take = available_samples.min(wanted_samples);
        for i in 0..take {
            let base = i * 4;
            out.push(f32::from_le_bytes([
                self.pending[base],
                self.pending[base + 1],
                self.pending[base + 2],
                self.pending[base + 3],
            ]));
        }
        self.pending.drain(..take * 4);

        // Keep the output frame-aligned.
        if out.len() % 2 != 0 {
            out.pop();
        }
        Ok(out.len() / 2)
    }
}

impl Drop for FfmpegSource {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
