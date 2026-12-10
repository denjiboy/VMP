//! Playback controller: queue, transport state, video session and auto-advance.

use std::path::PathBuf;
use std::time::Instant;

use rand::RngExt;

use crate::audio::AudioEngine;
use crate::audio::eq::EqSettings;
use crate::media::library::Library;
use crate::media::models::{Track, VideoInfo};
use crate::playback::video::VideoSession;
use crate::types::{MediaKind, RepeatMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    Started(u64),
    Finished,
    Error(String),
}

pub struct Player {
    pub engine: AudioEngine,
    pub queue: Vec<u64>,
    pub index: Option<usize>,
    pub state: PlaybackState,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub volume: f32,
    pub muted: bool,
    pub current: Option<Track>,
    pub video: Option<VideoSession>,
    pub eq: EqSettings,
    pub last_error: Option<String>,
    clock_start: f64,
    clock_started: Option<Instant>,
    clock_accum: f64,
    events: Vec<PlayerEvent>,
    last_video_eof: bool,
}

impl Player {
    pub fn new(volume: f32, muted: bool, shuffle: bool, repeat: RepeatMode, eq: EqSettings) -> Self {
        let effective = if muted { 0.0 } else { volume };
        let mut engine = AudioEngine::new(effective, eq);
        engine.set_eq(eq);
        Self {
            engine,
            queue: Vec::new(),
            index: None,
            state: PlaybackState::Stopped,
            shuffle,
            repeat,
            volume,
            muted,
            current: None,
            video: None,
            eq,
            last_error: None,
            clock_start: 0.0,
            clock_started: None,
            clock_accum: 0.0,
            events: Vec::new(),
            last_video_eof: false,
        }
    }

    pub fn drain_events(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn set_queue(
        &mut self,
        ctx: &egui::Context,
        ids: Vec<u64>,
        start_index: usize,
        library: &Library,
    ) {
        if ids.is_empty() {
            self.stop();
            return;
        }
        self.queue = ids;
        let index = start_index.min(self.queue.len().saturating_sub(1));
        self.play_index(ctx, index, library);
    }

    pub fn enqueue(&mut self, ids: impl IntoIterator<Item = u64>) {
        for id in ids {
            if !self.queue.contains(&id) {
                self.queue.push(id);
            }
        }
    }

    pub fn play_next(&mut self, id: u64) {
        let insert_at = self.index.map(|i| i + 1).unwrap_or(0);
        self.queue.retain(|queued| *queued != id);
        let insert_at = insert_at.min(self.queue.len());
        self.queue.insert(insert_at, id);
    }

    pub fn play_index(&mut self, ctx: &egui::Context, index: usize, library: &Library) {
        let Some(id) = self.queue.get(index).copied() else {
            self.stop();
            return;
        };
        let Some(track) = library.track(id).cloned() else {
            self.stop();
            return;
        };

        self.stop_video();
        self.index = Some(index);
        self.current = Some(track.clone());
        self.last_error = None;
        self.last_video_eof = false;
        self.engine.load(
            track.path.clone(),
            track.kind,
            0.0,
            track.duration,
        );
        self.engine.set_eq(self.eq);
        self.engine.set_volume(if self.muted { 0.0 } else { self.volume });
        self.state = PlaybackState::Playing;
        self.reset_clock(0.0, true);

        if track.kind == MediaKind::Video {
            self.open_video(ctx, &track, 0.0);
        }

        self.events.push(PlayerEvent::Started(id));
    }

    fn open_video(&mut self, ctx: &egui::Context, track: &Track, start: f64) {
        let info = track.video.clone().unwrap_or_else(|| VideoInfo {
            has_audio: true,
            ..Default::default()
        });
        match VideoSession::open(ctx, &track.path, &info, track.duration, start, track.id) {
            Ok(session) => {
                self.video = Some(session);
                self.last_video_eof = false;
            }
            Err(err) => {
                self.events
                    .push(PlayerEvent::Error(format!("Video unavailable: {err}")));
            }
        }
    }

    fn stop_video(&mut self) {
        self.video = None;
        self.last_video_eof = false;
    }

    pub fn toggle(&mut self, ctx: &egui::Context, library: &Library) {
        match self.state {
            PlaybackState::Playing => self.pause(),
            PlaybackState::Paused => self.resume(),
            PlaybackState::Stopped => {
                if let Some(index) = self.index {
                    if self.queue.get(index).is_some() {
                        self.play_index(ctx, index, library);
                    }
                }
            }
        }
    }

    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing {
            self.engine.pause();
            self.pause_clock();
            self.state = PlaybackState::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.state == PlaybackState::Paused {
            self.engine.resume();
            self.resume_clock();
            self.state = PlaybackState::Playing;
        }
    }

    pub fn stop(&mut self) {
        self.engine.stop();
        self.stop_video();
        self.state = PlaybackState::Stopped;
        self.reset_clock(0.0, false);
    }

    pub fn next(&mut self, ctx: &egui::Context, library: &Library) {
        if let Some(index) = self.next_index() {
            self.play_index(ctx, index, library);
        } else {
            self.stop();
        }
    }

    pub fn previous(&mut self, ctx: &egui::Context, library: &Library) {
        if self.position() > 3.0 {
            self.seek(ctx, 0.0, library);
            return;
        }
        if let Some(index) = self.previous_index() {
            self.play_index(ctx, index, library);
        } else {
            self.seek(ctx, 0.0, library);
        }
    }

    fn next_index(&self) -> Option<usize> {
        let index = self.index?;
        if self.queue.is_empty() {
            return None;
        }
        if self.shuffle && self.queue.len() > 1 {
            let mut rng = rand::rng();
            for _ in 0..12 {
                let candidate = rng.random_range(0..self.queue.len());
                if candidate != index {
                    return Some(candidate);
                }
            }
        }
        let next = index + 1;
        if next < self.queue.len() {
            Some(next)
        } else if self.repeat != RepeatMode::Off {
            Some(0)
        } else {
            None
        }
    }

    fn previous_index(&self) -> Option<usize> {
        let index = self.index?;
        if self.queue.is_empty() {
            return None;
        }
        if self.shuffle && self.queue.len() > 1 {
            let mut rng = rand::rng();
            for _ in 0..12 {
                let candidate = rng.random_range(0..self.queue.len());
                if candidate != index {
                    return Some(candidate);
                }
            }
        }
        if index > 0 {
            Some(index - 1)
        } else if self.repeat != RepeatMode::Off {
            Some(self.queue.len() - 1)
        } else {
            None
        }
    }

    pub fn seek(&mut self, ctx: &egui::Context, position: f64, library: &Library) {
        let duration = self.duration();
        let position = position.clamp(0.0, duration.max(0.0));
        let was_playing = self.state == PlaybackState::Playing;
        self.engine.seek(position);
        self.engine.set_eq(self.eq);
        self.engine.set_volume(if self.muted { 0.0 } else { self.volume });
        self.reset_clock(position, was_playing);

        if let Some(track) = self.current.clone() {
            if track.kind == MediaKind::Video {
                self.stop_video();
                self.open_video(ctx, &track, position);
                if !was_playing {
                    self.state = PlaybackState::Paused;
                }
            }
        }
        if !was_playing {
            self.state = PlaybackState::Paused;
        }
        let _ = library;
    }

    pub fn seek_relative(&mut self, ctx: &egui::Context, delta: f64, library: &Library) {
        self.seek(ctx, self.position() + delta, library);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.engine
            .set_volume(if self.muted { 0.0 } else { self.volume });
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.engine
            .set_volume(if self.muted { 0.0 } else { self.volume });
    }

    pub fn set_eq(&mut self, eq: EqSettings) {
        self.eq = eq;
        self.engine.set_eq(eq);
    }

    pub fn position(&self) -> f64 {
        if let Some(video) = &self.video {
            if video.has_audio {
                let engine_pos = self.engine.position();
                if engine_pos > 0.0 || self.state != PlaybackState::Playing {
                    return engine_pos.min(self.duration());
                }
            }
            return self.clock_position().min(self.duration());
        }
        self.engine.position()
    }

    pub fn duration(&self) -> f64 {
        self.current.as_ref().map(|t| t.duration).unwrap_or(0.0)
    }

    pub fn current_id(&self) -> Option<u64> {
        self.current.as_ref().map(|t| t.id)
    }

    fn reset_clock(&mut self, start: f64, running: bool) {
        self.clock_start = start;
        self.clock_accum = 0.0;
        self.clock_started = if running { Some(Instant::now()) } else { None };
    }

    fn pause_clock(&mut self) {
        if let Some(started) = self.clock_started.take() {
            self.clock_accum += started.elapsed().as_secs_f64();
        }
    }

    fn resume_clock(&mut self) {
        if self.clock_started.is_none() {
            self.clock_started = Some(Instant::now());
        }
    }

    fn clock_position(&self) -> f64 {
        let running = self
            .clock_started
            .map(|started| started.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        self.clock_start + self.clock_accum + running
    }

    pub fn tick(&mut self, ctx: &egui::Context, library: &Library) {
        if let Some(error) = self.engine.take_error() {
            self.last_error = Some(error.clone());
            self.events.push(PlayerEvent::Error(error));
        }

        if self.state == PlaybackState::Playing {
            if let Some(video) = &mut self.video {
                if !video.eof {
                    video.poll(ctx);
                }
                self.last_video_eof = video.eof;
            }

            let audio_finished = self.engine.is_finished();
            let video_finished = self
                .video
                .as_ref()
                .map(|v| v.eof)
                .unwrap_or(true);
            let clock_finished = self
                .video
                .as_ref()
                .map(|v| !v.has_audio && self.clock_position() >= self.duration() - 0.05)
                .unwrap_or(false);

            let ended = if self.video.is_some() {
                (audio_finished && video_finished) || clock_finished
            } else {
                audio_finished
            };

            if ended {
                self.handle_end(ctx, library);
            }
        }
    }

    fn handle_end(&mut self, ctx: &egui::Context, library: &Library) {
        self.events.push(PlayerEvent::Finished);
        if self.repeat == RepeatMode::One {
            if let Some(index) = self.index {
                self.play_index(ctx, index, library);
            }
            return;
        }
        if let Some(index) = self.next_index() {
            self.play_index(ctx, index, library);
        } else {
            self.engine.stop();
            self.stop_video();
            self.state = PlaybackState::Stopped;
            self.reset_clock(0.0, false);
        }
    }

    pub fn queue_tracks(&self, library: &Library) -> Vec<Track> {
        self.queue
            .iter()
            .filter_map(|id| library.track(*id).cloned())
            .collect()
    }

    pub fn current_path(&self) -> Option<PathBuf> {
        self.current.as_ref().map(|t| t.path.clone())
    }
}
