//! Threaded audio engine: decoder -> ring buffer -> PulseAudio output.
//!
//! The decoder thread owns the media source and applies volume/EQ. The output
//! thread owns the PulseAudio stream and publishes the audible position plus a
//! small mono sample tap for visualisations.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::audio::decode::{PcmSource, open_source};
use crate::audio::eq::EqSettings;
use crate::audio::pulse::PulseSink;
use crate::types::MediaKind;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
const CHUNK_FRAMES: usize = 1024;
const OUTPUT_CHUNK_FRAMES: usize = 960;
const RING_CAPACITY_FRAMES: usize = SAMPLE_RATE as usize * 2;

#[derive(Clone)]
struct SourceSpec {
    path: PathBuf,
    kind: MediaKind,
    duration: f64,
}

struct Ring {
    samples: VecDeque<f32>,
    capacity_frames: usize,
}

impl Ring {
    fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(RING_CAPACITY_FRAMES * CHANNELS),
            capacity_frames: RING_CAPACITY_FRAMES,
        }
    }

    fn frames(&self) -> usize {
        self.samples.len() / CHANNELS
    }

    fn clear(&mut self) {
        self.samples.clear();
    }

    fn push(&mut self, samples: &[f32]) {
        self.samples.extend(samples.iter().copied());
    }

    fn pop(&mut self, max_frames: usize) -> Vec<f32> {
        let frames = self.frames().min(max_frames);
        let samples = frames * CHANNELS;
        let mut out = Vec::with_capacity(samples);
        for _ in 0..samples {
            if let Some(sample) = self.samples.pop_front() {
                out.push(sample);
            }
        }
        out
    }
}

struct Shared {
    ring: Mutex<Ring>,
    cv: Condvar,
    playing: AtomicBool,
    shutdown: AtomicBool,
    generation: AtomicU64,
    finished: AtomicBool,
    decoder_done: AtomicBool,
    frames_written: AtomicU64,
    latency_us: AtomicU64,
    volume: AtomicU32,
    eq: Mutex<EqSettings>,
    eq_version: AtomicU64,
    visualizer: Mutex<VecDeque<f32>>,
    duration_ms: AtomicU64,
    paused_position: Mutex<f64>,
    error: Mutex<Option<String>>,
}

impl Shared {
    fn new() -> Self {
        Self {
            ring: Mutex::new(Ring::new()),
            cv: Condvar::new(),
            playing: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            finished: AtomicBool::new(false),
            decoder_done: AtomicBool::new(true),
            frames_written: AtomicU64::new(0),
            latency_us: AtomicU64::new(0),
            volume: AtomicU32::new(0.72f32.to_bits()),
            eq: Mutex::new(EqSettings::default()),
            eq_version: AtomicU64::new(0),
            visualizer: Mutex::new(VecDeque::with_capacity(4096)),
            duration_ms: AtomicU64::new(0),
            paused_position: Mutex::new(0.0),
            error: Mutex::new(None),
        }
    }

    fn set_error(&self, message: impl Into<String>) {
        let message = message.into();
        log::warn!("{message}");
        if let Ok(mut slot) = self.error.lock() {
            if slot.is_none() {
                *slot = Some(message);
            }
        }
    }

    /// Reads the shared volume, which is stored as an f32 bit pattern.
    fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut slot| slot.take())
    }

    fn push_visualizer(&self, samples: &[f32]) {
        if let Ok(mut tap) = self.visualizer.lock() {
            // Keep interleaved stereo frames intact: the WMP analyser computes a
            // separate spectrum and waveform for each channel.
            tap.extend(samples.iter().copied());
            while tap.len() > 8192 {
                tap.pop_front();
            }
        }
    }

    /// Drains the visualiser tap. Draining (rather than snapshotting) means a
    /// frame is analysed exactly once, so windows stay contiguous at 30 Hz.
    fn snapshot_visualizer(&self, out: &mut Vec<f32>) {
        out.clear();
        if let Ok(mut tap) = self.visualizer.lock() {
            out.reserve(tap.len());
            out.extend(tap.drain(..));
        }
    }
}

pub struct AudioEngine {
    shared: Arc<Shared>,
    output_thread: Option<JoinHandle<()>>,
    decoder_thread: Option<JoinHandle<()>>,
    spec: Option<SourceSpec>,
    sink_device: Option<String>,
}

impl AudioEngine {
    pub fn new(volume: f32, eq: EqSettings) -> Self {
        let shared = Arc::new(Shared::new());
        shared.volume.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        if let Ok(mut slot) = shared.eq.lock() {
            *slot = eq;
        }
        let output_shared = Arc::clone(&shared);
        let output_thread = thread::Builder::new()
            .name("vmp-audio-output".into())
            .spawn(move || output_loop(output_shared))
            .ok();

        Self {
            shared,
            output_thread,
            decoder_thread: None,
            spec: None,
            sink_device: None,
        }
    }

    pub fn load(&mut self, path: PathBuf, kind: MediaKind, start_secs: f64, duration: f64) {
        let spec = SourceSpec {
            path,
            kind,
            duration: duration.max(0.0),
        };
        self.spec = Some(spec.clone());
        self.start_source(spec, start_secs);
    }

    fn start_source(&mut self, spec: SourceSpec, start_secs: f64) {
        let generation = self.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.playing.store(false, Ordering::SeqCst);
        self.shared.finished.store(false, Ordering::SeqCst);
        self.shared.decoder_done.store(false, Ordering::SeqCst);
        self.shared.frames_written.store(
            (start_secs.max(0.0) * SAMPLE_RATE as f64).round() as u64,
            Ordering::SeqCst,
        );
        self.shared.latency_us.store(0, Ordering::SeqCst);
        self.shared
            .duration_ms
            .store((spec.duration * 1000.0).max(0.0) as u64, Ordering::SeqCst);
        if let Ok(mut pos) = self.shared.paused_position.lock() {
            *pos = start_secs.max(0.0);
        }
        if let Ok(mut ring) = self.shared.ring.lock() {
            ring.clear();
        }
        self.shared.cv.notify_all();

        let shared = Arc::clone(&self.shared);
        let decoder_spec = spec.clone();
        self.decoder_thread = thread::Builder::new()
            .name("vmp-audio-decoder".into())
            .spawn(move || decoder_loop(shared, generation, decoder_spec, start_secs))
            .ok();

        self.shared.playing.store(true, Ordering::SeqCst);
        self.shared.cv.notify_all();
    }

    pub fn pause(&mut self) {
        let position = self.position();
        if let Ok(mut paused) = self.shared.paused_position.lock() {
            *paused = position;
        }
        self.shared.playing.store(false, Ordering::SeqCst);
        self.shared.cv.notify_all();
    }

    pub fn resume(&mut self) {
        self.shared.playing.store(true, Ordering::SeqCst);
        self.shared.cv.notify_all();
    }

    pub fn stop(&mut self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.playing.store(false, Ordering::SeqCst);
        self.shared.finished.store(false, Ordering::SeqCst);
        self.shared.decoder_done.store(true, Ordering::SeqCst);
        self.shared.frames_written.store(0, Ordering::SeqCst);
        self.shared.latency_us.store(0, Ordering::SeqCst);
        self.shared
            .duration_ms
            .store(0, Ordering::SeqCst);
        if let Ok(mut pos) = self.shared.paused_position.lock() {
            *pos = 0.0;
        }
        if let Ok(mut ring) = self.shared.ring.lock() {
            ring.clear();
        }
        if let Ok(mut tap) = self.shared.visualizer.lock() {
            tap.clear();
        }
        self.spec = None;
        self.shared.cv.notify_all();
    }

    pub fn seek(&mut self, position: f64) {
        if let Some(spec) = self.spec.clone() {
            self.start_source(spec, position.max(0.0));
        }
    }

    pub fn seek_relative(&mut self, delta: f64) {
        let position = (self.position() + delta).clamp(0.0, self.duration());
        self.seek(position);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.shared
            .volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_eq(&mut self, eq: EqSettings) {
        if let Ok(mut slot) = self.shared.eq.lock() {
            *slot = eq;
        }
        self.shared.eq_version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn position(&self) -> f64 {
        let duration = self.duration();
        if self.shared.finished.load(Ordering::Relaxed) {
            return duration;
        }
        if !self.shared.playing.load(Ordering::Relaxed) {
            return self
                .shared
                .paused_position
                .lock()
                .map(|p| *p)
                .unwrap_or(0.0)
                .clamp(0.0, duration.max(0.0));
        }
        let frames = self.shared.frames_written.load(Ordering::Relaxed) as f64;
        let latency = self.shared.latency_us.load(Ordering::Relaxed) as f64 / 1_000_000.0;
        (frames / SAMPLE_RATE as f64 - latency).clamp(0.0, duration.max(0.0))
    }

    pub fn duration(&self) -> f64 {
        self.shared.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    pub fn is_finished(&self) -> bool {
        self.shared.finished.load(Ordering::Relaxed)
    }

    pub fn set_finished(&self, finished: bool) {
        self.shared.finished.store(finished, Ordering::SeqCst);
    }

    pub fn visualizer(&self) -> Vec<f32> {
        let mut out = Vec::new();
        self.shared.snapshot_visualizer(&mut out);
        out
    }

    pub fn take_error(&self) -> Option<String> {
        self.shared.take_error()
    }

    pub fn sink_device(&self) -> Option<&str> {
        self.sink_device.as_deref()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::SeqCst);
        self.shared.playing.store(false, Ordering::SeqCst);
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.cv.notify_all();
        // Threads are detached: blocking on a PulseAudio write must not hold up
        // application shutdown. The process exits shortly after this anyway.
        let _ = self.output_thread.take();
        let _ = self.decoder_thread.take();
    }
}

fn decoder_loop(
    shared: Arc<Shared>,
    generation: u64,
    spec: SourceSpec,
    start_secs: f64,
) {
    let mut source: Box<dyn PcmSource> = match open_source(&spec.path, spec.kind, start_secs) {
        Ok(source) => source,
        Err(err) => {
            shared.set_error(format!("Cannot play {}: {err}", spec.path.display()));
            shared.decoder_done.store(true, Ordering::SeqCst);
            return;
        }
    };

    let mut eq_settings = shared
        .eq
        .lock()
        .map(|s| *s)
        .unwrap_or_default();
    let mut eq_version = shared.eq_version.load(Ordering::Relaxed);
    let mut eq = eq_settings.make_processor();
    let mut volume = shared.volume();
    let mut chunk: Vec<f32> = Vec::with_capacity(CHUNK_FRAMES * CHANNELS);

    loop {
        if shared.shutdown.load(Ordering::Relaxed) || generation != shared.generation.load(Ordering::SeqCst)
        {
            break;
        }

        let latest_eq_version = shared.eq_version.load(Ordering::Relaxed);
        if latest_eq_version != eq_version {
            if let Ok(settings) = shared.eq.lock() {
                eq_settings = *settings;
            }
            eq = eq_settings.make_processor();
            eq_version = latest_eq_version;
        }

        // Do not decode more than the ring can hold.
        {
            let mut ring = match shared.ring.lock() {
                Ok(ring) => ring,
                Err(_) => break,
            };
            while ring.frames() + CHUNK_FRAMES > ring.capacity_frames {
                if shared.shutdown.load(Ordering::Relaxed)
                    || generation != shared.generation.load(Ordering::SeqCst)
                {
                    return;
                }
                let (guard, _) = match shared
                    .cv
                    .wait_timeout(ring, Duration::from_millis(40))
                {
                    Ok(result) => result,
                    Err(_) => return,
                };
                ring = guard;
            }
        }

        let read = match source.read(&mut chunk, CHUNK_FRAMES) {
            Ok(read) => read,
            Err(err) => {
                shared.set_error(format!("Playback error: {err}"));
                shared.decoder_done.store(true, Ordering::SeqCst);
                shared.cv.notify_all();
                return;
            }
        };

        if read == 0 {
            log::debug!("decoder reached end of stream");
            shared.decoder_done.store(true, Ordering::SeqCst);
            shared.cv.notify_all();
            break;
        }

        let target_volume = shared.volume();
        for frame in chunk.chunks_exact_mut(2) {
            volume += (target_volume - volume) * 0.0025;
            let (l, r) = eq.process_stereo(frame[0], frame[1]);
            frame[0] = l * volume;
            frame[1] = r * volume;
        }

        if let Ok(mut ring) = shared.ring.lock() {
            ring.push(&chunk);
        }
        shared.cv.notify_all();
    }

    if generation == shared.generation.load(Ordering::SeqCst) {
        shared.decoder_done.store(true, Ordering::SeqCst);
        shared.cv.notify_all();
    }
}

fn output_loop(shared: Arc<Shared>) {
    let mut sink: Option<PulseSink> = None;
    let mut last_generation = u64::MAX;
    let mut last_sink_attempt = std::time::Instant::now() - Duration::from_secs(10);
    let mut reported_failure = false;
    let mut drain_started: Option<std::time::Instant> = None;

    loop {
        if shared.shutdown.load(Ordering::Relaxed) {
            break;
        }

        let generation = shared.generation.load(Ordering::SeqCst);
        if generation != last_generation {
            if let Some(sink) = &mut sink {
                let _ = sink.flush();
            }
            shared.latency_us.store(0, Ordering::SeqCst);
            last_generation = generation;
            drain_started = None;
        }

        if !shared.playing.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(4));
            continue;
        }

        if sink.is_none() {
            if last_sink_attempt.elapsed() >= Duration::from_secs(2) {
                last_sink_attempt = std::time::Instant::now();
                match PulseSink::open(None) {
                    Ok(opened) => {
                        sink = Some(opened);
                        reported_failure = false;
                    }
                    Err(err) => {
                        if !reported_failure {
                            reported_failure = true;
                            shared.set_error(format!("Audio output unavailable: {err}"));
                        }
                    }
                }
            }
            if sink.is_none() {
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        }

        let chunk = {
            let mut ring = match shared.ring.lock() {
                Ok(ring) => ring,
                Err(_) => break,
            };
            if ring.frames() == 0 {
                None
            } else {
                let chunk = ring.pop(OUTPUT_CHUNK_FRAMES);
                shared.cv.notify_all();
                Some(chunk)
            }
        };

        if let Some(chunk) = chunk {
            if chunk.is_empty() {
                continue;
            }
            drain_started = None;
            if let Some(active_sink) = &mut sink {
                match active_sink.write(&chunk) {
                    Ok(()) => {
                        let frames = (chunk.len() / CHANNELS) as u64;
                        shared
                            .frames_written
                            .fetch_add(frames, Ordering::SeqCst);
                        let latency = active_sink.latency_secs();
                        shared
                            .latency_us
                            .store((latency * 1_000_000.0) as u64, Ordering::Relaxed);
                        shared.push_visualizer(&chunk);
                    }
                    Err(err) => {
                        shared.set_error(format!("Audio output failed: {err}"));
                        sink = None;
                        last_sink_attempt = std::time::Instant::now();
                    }
                }
            }
            continue;
        }

        // Ring is empty: if the decoder is done, wait for the device buffer to
        // drain before advancing to the next track.
        if shared.decoder_done.load(Ordering::SeqCst) {
            let latency = sink
                .as_mut()
                .map(|sink| sink.latency_secs())
                .unwrap_or(0.0);
            let started = *drain_started.get_or_insert_with(std::time::Instant::now);
            // Some PulseAudio/PipeWire setups report a constant latency, and a
            // suspended Bluetooth sink can stall indefinitely. Never leave the
            // transport stuck at the end of a track.
            if latency < 0.06 || started.elapsed() >= Duration::from_millis(650) {
                log::debug!("marking playback finished (latency={latency:.3})");
                shared.finished.store(true, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(30));
            } else {
                thread::sleep(Duration::from_millis(10));
            }
        } else {
            thread::sleep(Duration::from_millis(4));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_volume_is_read_back_as_float() {
        let shared = Shared::new();
        shared
            .volume
            .store(0.35f32.to_bits(), Ordering::Relaxed);
        assert!((shared.volume() - 0.35).abs() < f32::EPSILON);

        // The old `as f32` cast turned these bit patterns into ~1e9 instead.
        shared.volume.store(1.0f32.to_bits(), Ordering::Relaxed);
        assert!((shared.volume() - 1.0).abs() < f32::EPSILON);
    }
}
