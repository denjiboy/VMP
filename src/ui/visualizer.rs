//! Windows Media Player compatible spectrum analysis and visualisers.
//!
//! The analyser follows WMP's own `TimedLevel` pipeline: 16-bit stereo audio is
//! kept in 2048-sample windows, a 4-term Blackman-Harris window is applied, and
//! a 2048-point FFT is reduced to 1024 frequency bytes and 1024 waveform bytes
//! per channel at roughly 30 snapshots per second. A frequency byte is the
//! windowed bin power in dB, quantised to 0..255 over an 80 dB range (0 dB =
//! power 1). The waveform byte is the top byte of the sample with its sign bit
//! flipped, `(s >> 8) + 128`.
//!
//! Renderers consume those snapshots. Bars, Ocean Mist, Fire Storm, Scope and
//! Spikes follow the formulas and palettes from WMP's Bars and Waves, Scope and
//! Spikes effects. Battery, Alchemy, Ambience and Plenoptic are original
//! approximations of their WMP families, built from the same spectrum data.
//!
//! Engine facts and preset constants were cross-checked against the
//! MIT-licensed <https://github.com/ryancircelli/wmp-legacy-visualizers>
//! clean-room reference; no Microsoft binaries or decompiled code are used.

use std::sync::Arc;

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use rustfft::num_complex::Complex;
use rustfft::Fft;
use rustfft::FftPlanner;

use crate::theme::{self, Palette};
use crate::types::VisualizationKind;

/// Number of bars used by the mini spectrum and the VMP-only effects.
pub const BANDS: usize = 64;

const FFT_SIZE: usize = 2048;
const HALF: usize = 1024;
const HOP: usize = crate::audio::engine::SAMPLE_RATE as usize / 30;
const WMP_BARS: usize = 50;
const COLUMNS: usize = 256;
const SPOKES: usize = 256;

/// WMP's Bars effect hard-codes this bin width rather than using the device
/// rate, so its band edges stay at the values the original effect used.
const HZ_PER_BIN: f32 = 21.513_672;
const E_BIN_OFFSET: usize = 2;

pub struct Visualizer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    scratch: Vec<Complex<f32>>,

    /// Interleaved stereo frames waiting for the next window.
    pending: Vec<f32>,

    /// Per-channel 2048-sample history. WMP applies the window to this buffer
    /// in place, so the samples carried into the next window are windowed
    /// again. `fill` is how many leading entries are valid.
    history: [[f32; FFT_SIZE]; 2],
    wave_history: [[u8; FFT_SIZE]; 2],
    fill: usize,

    frequency: [[u8; HALF]; 2],
    waveform: [[u8; HALF]; 2],

    bands: [f32; WMP_BARS],
    band_targets: [f32; WMP_BARS],
    band_peaks: [f32; WMP_BARS],

    columns: [f32; COLUMNS],
    column_targets: [f32; COLUMNS],
    column_peaks: [f32; COLUMNS],

    bars: [f32; BANDS],
    bar_targets: [f32; BANDS],
    peaks: [f32; BANDS],

    spike_levels: [[f32; SPOKES]; 2],

    energy: f32,
    phase: f32,
    snapshots: u64,
    idle: f32,
}

impl Visualizer {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);

        // 4-term Blackman-Harris, using the same truncated 2π and double
        // precision intermediate values as WMP's window builder.
        let step = 6.283_185_307_179_58 / (FFT_SIZE - 1) as f64;
        let window = (0..FFT_SIZE)
            .map(|i| {
                let x = i as f64 * step;
                0.35875 - x.cos() * 0.48829 + (2.0 * x).cos() * 0.14128 - (3.0 * x).cos() * 0.01168
            })
            .map(|v| v as f32)
            .collect();

        Self {
            fft,
            window,
            scratch: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            pending: Vec::with_capacity(FFT_SIZE * 2 * 2),
            history: [[0.0; FFT_SIZE]; 2],
            wave_history: [[128; FFT_SIZE]; 2],
            fill: 0,
            frequency: [[0; HALF]; 2],
            waveform: [[128; HALF]; 2],
            bands: [0.0; WMP_BARS],
            band_targets: [0.0; WMP_BARS],
            band_peaks: [0.0; WMP_BARS],
            columns: [0.0; COLUMNS],
            column_targets: [0.0; COLUMNS],
            column_peaks: [0.0; COLUMNS],
            bars: [0.0; BANDS],
            bar_targets: [0.0; BANDS],
            peaks: [0.0; BANDS],
            spike_levels: [[64.0; SPOKES]; 2],
            energy: 0.0,
            phase: 0.0,
            snapshots: 0,
            idle: 0.0,
        }
    }

    pub fn bars(&self) -> &[f32] {
        &self.bars
    }

    pub fn peaks(&self) -> &[f32] {
        &self.peaks
    }

    /// The 50 broad bands used by WMP's Bars preset.
    pub fn bands(&self) -> &[f32] {
        &self.bands
    }

    pub fn band_peaks(&self) -> &[f32] {
        &self.band_peaks
    }

    /// The 256 narrow columns used by Ocean Mist and Fire Storm.
    pub fn columns(&self) -> &[f32] {
        &self.columns
    }

    pub fn column_peaks(&self) -> &[f32] {
        &self.column_peaks
    }

    pub fn frequency(&self, channel: usize) -> &[u8] {
        &self.frequency[channel.min(1)]
    }

    pub fn waveform(&self, channel: usize) -> &[u8] {
        &self.waveform[channel.min(1)]
    }

    pub fn spike_levels(&self, channel: usize) -> &[f32] {
        &self.spike_levels[channel.min(1)]
    }

    pub fn energy(&self) -> f32 {
        self.energy
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn snapshots(&self) -> u64 {
        self.snapshots
    }

    /// Feeds a drained block of interleaved stereo samples and advances the
    /// animation. `playing` freezes the analyser while paused, matching WMP's
    /// "hold the last TimedLevel" behaviour.
    pub fn update(&mut self, samples: &[f32], playing: bool, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.phase = (self.phase + dt * 0.35) % std::f32::consts::TAU;

        if playing {
            self.idle = 0.0;
            if samples.len() >= 2 {
                self.pending.extend_from_slice(samples);
            }

            // Never let a stalled UI build a huge backlog. The most recent
            // four windows are more than enough for a live display.
            let max_len = FFT_SIZE * 2 * 4;
            if self.pending.len() > max_len {
                let drop = self.pending.len() - max_len;
                self.pending.drain(0..drop);
            }

            let mut made = false;
            loop {
                let missing = FFT_SIZE - self.fill;
                if self.pending.len() < missing * 2 {
                    break;
                }
                for frame in 0..missing {
                    for channel in 0..2 {
                        // WMP keeps 16-bit magnitudes, not normalised floats.
                        let sample = self.pending[frame * 2 + channel] * 32768.0;
                        self.history[channel][self.fill + frame] = sample;
                        self.wave_history[channel][self.fill + frame] = wave_byte(sample);
                    }
                }
                self.pending.drain(0..missing * 2);
                self.analyse_window();
                for channel in 0..2 {
                    self.history[channel].copy_within(HOP..FFT_SIZE, 0);
                    self.wave_history[channel].copy_within(HOP..FFT_SIZE, 0);
                }
                self.fill = FFT_SIZE - HOP;
                made = true;
            }
            if made {
                self.update_targets();
            }
            self.update_spikes();
        } else {
            // WMP holds the last snapshot while paused. After a short delay we
            // gently fade the decoration so a stopped player does not look
            // frozen forever.
            self.idle += dt;
            self.pending.clear();
            if self.idle > 0.75 {
                self.decay_targets(dt);
            }
        }

        self.animate(dt);
    }

    fn analyse_window(&mut self) {
        let fft = Arc::clone(&self.fft);
        for channel in 0..2 {
            for i in 0..FFT_SIZE {
                // WMP applies the window in place to the 16-bit history.
                self.history[channel][i] *= self.window[i];
                self.scratch[i] = Complex::new(self.history[channel][i], 0.0);
            }
            fft.process(&mut self.scratch);

            // Waveform bytes are the raw high bytes, oldest first.
            self.waveform[channel].copy_from_slice(&self.wave_history[channel][..HALF]);

            // Native WMP layout: frequency[i] = bin i + E + 1; the last E+1
            // bytes are left at zero.
            let last = HALF - 1 - E_BIN_OFFSET;
            for i in 0..HALF {
                if i < last {
                    let bin = i + E_BIN_OFFSET + 1;
                    let value = self.scratch[bin];
                    let power =
                        (value.re * value.re + value.im * value.im) / (FFT_SIZE * FFT_SIZE) as f32;
                    self.frequency[channel][i] = power_byte(power);
                } else {
                    self.frequency[channel][i] = 0;
                }
            }
        }
        self.snapshots = self.snapshots.wrapping_add(1);
    }

    fn update_targets(&mut self) {
        let mut combined = [0u8; HALF];
        for i in 0..HALF {
            combined[i] = self.frequency[0][i].max(self.frequency[1][i]);
        }
        reduce_spectrum(&combined, &mut self.band_targets);
        reduce_spectrum(&combined, &mut self.column_targets);
        reduce_spectrum(&combined, &mut self.bar_targets);
    }

    fn update_spikes(&mut self) {
        for channel in 0..2 {
            for i in 0..SPOKES {
                let target = (self.waveform[channel][i] >> 1) as f32;
                let held = self.spike_levels[channel][i];
                if target > held {
                    self.spike_levels[channel][i] = target;
                } else {
                    // Spikes' fallbackSpeed is 3 units per rendered frame.
                    self.spike_levels[channel][i] = (held - 3.0).max(64.0);
                }
            }
        }
    }

    fn decay_targets(&mut self, dt: f32) {
        let fall = dt * 1.1;
        for value in &mut self.band_targets {
            *value = (*value - fall).max(0.0);
        }
        for value in &mut self.column_targets {
            *value = (*value - fall).max(0.0);
        }
        for value in &mut self.bar_targets {
            *value = (*value - fall).max(0.0);
        }
        if self.idle > 2.0 {
            for channel in 0..2 {
                for level in &mut self.spike_levels[channel] {
                    *level = 64.0;
                }
            }
            self.frequency = [[0; HALF]; 2];
            self.waveform = [[128; HALF]; 2];
            self.history = [[0.0; FFT_SIZE]; 2];
            self.wave_history = [[128; FFT_SIZE]; 2];
            self.fill = 0;
        }
    }

    fn animate(&mut self, dt: f32) {
        let fall = dt * 0.52;
        for i in 0..WMP_BARS {
            let target = self.band_targets[i];
            if target >= self.bands[i] {
                self.bands[i] = target;
            } else {
                self.bands[i] = (self.bands[i] - fall).max(target);
            }
            let peak = &mut self.band_peaks[i];
            if self.bands[i] >= *peak {
                *peak = self.bands[i];
            } else {
                *peak = (*peak - fall * 0.55).max(self.bands[i]);
            }
        }
        for i in 0..COLUMNS {
            let target = self.column_targets[i];
            if target >= self.columns[i] {
                self.columns[i] = target;
            } else {
                self.columns[i] = (self.columns[i] - fall).max(target);
            }
            let peak = &mut self.column_peaks[i];
            if self.columns[i] >= *peak {
                *peak = self.columns[i];
            } else {
                *peak = (*peak - fall * 0.55).max(self.columns[i]);
            }
        }
        for i in 0..BANDS {
            let target = self.bar_targets[i];
            if target >= self.bars[i] {
                self.bars[i] = target;
            } else {
                self.bars[i] = (self.bars[i] - fall * 1.1).max(target);
            }
            let peak = &mut self.peaks[i];
            if self.bars[i] >= *peak {
                *peak = self.bars[i];
            } else {
                *peak = (*peak - fall * 0.6).max(self.bars[i]);
            }
        }

        let low = &self.bands[0..8];
        self.energy = (low.iter().sum::<f32>() / low.len() as f32).clamp(0.0, 1.0);
    }
}

/// Area-weighted power reduction used by WMP's Bars effect. `out` is filled
/// with 0..1 display levels from 20 Hz to 22050 Hz.
fn reduce_spectrum(frequency: &[u8; HALF], out: &mut [f32]) {
    let n = out.len().max(1);
    // BuildBandEdges: r = float(exp(ln(1102.5) / n)), then each edge is the
    // previous one multiplied by r and rounded to float.
    let ratio = (1102.5f64.ln() / n as f64).exp() as f32;
    let mut edge = 20.0f32;
    let mut frac = 1.0f32;
    let mut bin = 0usize;
    let mut current = linear_power(frequency[0]);

    for slot in out.iter_mut() {
        if bin >= HALF {
            // WMP returns early once the spectrum runs out, leaving any
            // remaining bars as the caller last left them.
            break;
        }
        let next_edge = edge * ratio;
        let mut need = (next_edge - edge) / HZ_PER_BIN;
        let mut acc = 0.0f32;
        while need > 0.0 && bin < HALF {
            let take = frac.min(need);
            frac -= take;
            need -= take;
            acc += take * current;
            if frac <= 0.0 {
                bin += 1;
                if bin >= HALF {
                    break;
                }
                frac = 1.0;
                current = linear_power(frequency[bin]);
            }
        }
        *slot = power_byte(acc) as f32 / 255.0;
        edge = next_edge;
    }
}

fn linear_power(byte: u8) -> f32 {
    if byte == 0 {
        0.0
    } else {
        10.0f32.powf(8.0 * byte as f32 / 255.0)
    }
}

fn power_byte(power: f32) -> u8 {
    if !(power > 0.0) {
        return 0;
    }
    // 0 dB is power 1 and the byte range covers 80 dB. WMP truncates its
    // table-based logarithm to an integer; `as u8` does the same for the
    // non-negative range after clamping.
    let value = (10.0 * power.log10()) * (255.0 / 80.0);
    value.clamp(0.0, 255.999) as u8
}

/// WMP's waveform byte: the high byte of the 16-bit sample with its sign bit
/// flipped, so digital silence is 128.
fn wave_byte(sample: f32) -> u8 {
    let value = sample.clamp(-32768.0, 32767.0) as i32;
    ((value >> 8) + 128).clamp(0, 255) as u8
}

fn dim(color: Color32, intensity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (intensity.clamp(0.0, 1.0) * color.a() as f32) as u8,
    )
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn backdrop(painter: &Painter, rect: Rect, intensity: f32) {
    painter.rect_filled(
        rect,
        0,
        Color32::from_rgba_unmultiplied(0, 0, 0, (235.0 * intensity) as u8),
    );
}

fn hsv(hue: f32, saturation: f32, value: f32, alpha: u8) -> Color32 {
    let color: Color32 = egui::ecolor::Hsva::new(
        hue.rem_euclid(1.0),
        saturation.clamp(0.0, 1.0),
        value.clamp(0.0, 1.0),
        1.0,
    )
    .into();
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn draw(
    painter: &Painter,
    rect: Rect,
    viz: &Visualizer,
    palette: &Palette,
    kind: VisualizationKind,
    intensity: f32,
) {
    if rect.width() < 8.0 || rect.height() < 8.0 {
        return;
    }
    let intensity = intensity.clamp(0.0, 1.0);
    match kind {
        VisualizationKind::Bars => draw_bars(painter, rect, viz, intensity),
        VisualizationKind::OceanMist => {
            draw_columns(painter, rect, viz, intensity, ColumnStyle::Ocean)
        }
        VisualizationKind::FireStorm => {
            draw_columns(painter, rect, viz, intensity, ColumnStyle::Fire)
        }
        VisualizationKind::Scope => draw_scope(painter, rect, viz, intensity),
        VisualizationKind::Spikes => draw_spikes(painter, rect, viz, intensity),
        VisualizationKind::Battery => draw_battery(painter, rect, viz, intensity),
        VisualizationKind::Alchemy => draw_alchemy(painter, rect, viz, intensity),
        VisualizationKind::Ambience => draw_ambience(painter, rect, viz, intensity),
        VisualizationKind::Plenoptic => draw_plenoptic(painter, rect, viz, intensity),
        VisualizationKind::Pulse => draw_pulse(painter, rect, viz, palette, intensity),
        VisualizationKind::Aurora => draw_aurora(painter, rect, viz, palette, intensity),
        VisualizationKind::Off => {}
    }
}

// ---------------------------------------------------------------- Bars

fn draw_bars(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    backdrop(painter, rect, intensity);
    let bands = viz.bands();
    let peaks = viz.band_peaks();

    // WMP 12's Bars preset: levelWidth 5, horizontalSpacing 1, 50 bars,
    // lime levels and pale peak caps. WMP renders the effect at its own
    // surface size and lets the shell stretch it, so scale the 5:1 bar/gap
    // ratio to the available width instead of pinning it to 5 pixels.
    let scale = (rect.height() / 360.0).clamp(0.85, 2.6);
    let count = WMP_BARS.min(bands.len());
    let gap = (rect.width() * 0.9 / count as f32 / 6.0).clamp(1.0, 6.0);
    let bar_w = ((rect.width() * 0.9 - gap * (count as f32 - 1.0)) / count as f32).max(2.0);
    let total = count as f32 * (bar_w + gap) - gap;
    let left = rect.center().x - total * 0.5;
    let baseline = rect.bottom() - rect.height() * 0.06;
    let max_h = rect.height() * 0.84;
    let level_color = Color32::from_rgb(0xA4, 0xEB, 0x0C);
    let peak_color = Color32::from_rgb(0xDF, 0xEA, 0xF7);

    for i in 0..count {
        let value = bands[i].clamp(0.0, 1.0);
        let jitter = if value > 0.02 {
            ((viz.phase() * 60.0 + i as f32 * 2.4).sin() * 10.0 * scale).round()
        } else {
            0.0
        };
        let height = (value * max_h + jitter).clamp(0.0, max_h);
        let x = left + i as f32 * (bar_w + gap);
        if height >= 1.0 {
            painter.rect_filled(
                Rect::from_min_max(pos2(x, baseline - height), pos2(x + bar_w, baseline)),
                0,
                dim(level_color, intensity),
            );
        }

        let peak = peaks[i].clamp(0.0, 1.0);
        if peak > 0.015 {
            let y = baseline - (peak * max_h).min(max_h);
            painter.line_segment(
                [pos2(x, y), pos2(x + bar_w, y)],
                Stroke::new(2.0 * scale, dim(peak_color, intensity * 0.95)),
            );
        }
    }
}

// ---------------------------------------------------------------- Ocean / Fire

#[derive(Clone, Copy)]
enum ColumnStyle {
    Ocean,
    Fire,
}

fn draw_columns(
    painter: &Painter,
    rect: Rect,
    viz: &Visualizer,
    intensity: f32,
    style: ColumnStyle,
) {
    backdrop(painter, rect, intensity);
    let columns = viz.columns();
    let peaks = viz.column_peaks();

    let (deep, middle, bright, peak_color) = match style {
        ColumnStyle::Ocean => (
            Color32::from_rgb(0x00, 0x00, 0x22),
            Color32::from_rgb(0x00, 0x29, 0xC8),
            Color32::from_rgb(0x6C, 0xD8, 0xFF),
            Color32::from_rgb(0xF2, 0xFB, 0xFF),
        ),
        ColumnStyle::Fire => (
            Color32::from_rgb(0x2A, 0x03, 0x00),
            Color32::from_rgb(0xFF, 0x5A, 0x00),
            Color32::from_rgb(0xFF, 0xD8, 0x30),
            Color32::from_rgb(0xFF, 0x24, 0x08),
        ),
    };

    let count = (rect.width() as usize).clamp(48, 640);
    let column_w = rect.width() / count as f32;
    let baseline = rect.bottom() - rect.height() * 0.04;
    let max_h = rect.height() * 0.9;

    for i in 0..count {
        let source = i * (COLUMNS - 1) / count.max(1);
        let value = columns[source].clamp(0.0, 1.0);
        let height = (value * max_h).max(0.0);
        let x = rect.left() + i as f32 * column_w;
        let width = column_w + 0.7;
        if height >= 1.0 {
            // Three vertical slices reproduce the fade of the WMP levels:
            // a bright tip, a saturated middle and a dark base.
            let base = Rect::from_min_max(pos2(x, baseline - height), pos2(x + width, baseline));
            let tip = Rect::from_min_max(
                base.left_top(),
                pos2(base.right(), base.top() + height * 0.18),
            );
            let mid = Rect::from_min_max(
                pos2(base.left(), tip.bottom()),
                pos2(base.right(), base.top() + height * 0.55),
            );
            let low = Rect::from_min_max(pos2(base.left(), mid.bottom()), base.right_bottom());
            painter.rect_filled(low, 0, dim(deep, intensity));
            painter.rect_filled(mid, 0, dim(middle, intensity));
            painter.rect_filled(tip, 0, dim(bright, intensity * 0.95));

            if matches!(style, ColumnStyle::Fire) {
                let glow = Rect::from_min_max(
                    pos2(base.left(), base.top() - 4.0),
                    pos2(base.right(), base.top() + height * 0.35),
                );
                painter.rect_filled(
                    glow,
                    0,
                    with_alpha(Color32::from_rgb(0xFF, 0x7A, 0x10), intensity * 0.10),
                );
            }
        }

        let peak = peaks[source].clamp(0.0, 1.0);
        if peak > 0.02 {
            let y = baseline - peak * max_h;
            painter.rect_filled(
                Rect::from_min_max(pos2(x, y - 1.0), pos2(x + width, y + 1.0)),
                0,
                dim(peak_color, intensity * 0.95),
            );
        }
    }
}

// ---------------------------------------------------------------- Scope

fn draw_scope(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    backdrop(painter, rect, intensity);
    let wave = viz.waveform(0);
    let m = rect.width().min(rect.height());
    let center_y = rect.center().y - m * 0.25;
    let amp = m / 512.0;
    let mut points = Vec::with_capacity(HALF);
    for (i, byte) in wave.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / (HALF - 1) as f32;
        let y = center_y + *byte as f32 * amp;
        points.push(pos2(x, y));
    }
    let color = Color32::from_rgb(0xA4, 0xEB, 0x0C);
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(6.0, with_alpha(color, intensity * 0.16)),
    ));
    painter.add(Shape::line(points, Stroke::new(1.5, dim(color, intensity))));
}

// ---------------------------------------------------------------- Spikes

fn draw_spikes(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    backdrop(painter, rect, intensity);
    let center = rect.center();
    let m = rect.width().min(rect.height());
    let step = std::f32::consts::PI / SPOKES as f32;
    for channel in 0..2 {
        let levels = viz.spike_levels(channel);
        for i in 0..SPOKES {
            let angle = i as f32 * step;
            let level = levels[i].clamp(0.0, 127.0);
            let radius = m * level / 256.0;
            let x = center.x + angle.cos() * radius;
            let y = if channel == 0 {
                center.y - angle.sin() * radius
            } else {
                center.y + angle.sin() * radius
            };
            painter.line_segment(
                [center, pos2(x, y)],
                Stroke::new(1.0, spike_color(level, intensity)),
            );
        }
    }
}

fn spike_color(level: f32, intensity: f32) -> Color32 {
    // WMP's foreground channels are shifted by 4*level - 180, capped at 255.
    let shift = 4.0 * level - 180.0;
    let r = (0xA4 as f32 + shift).clamp(0.0, 255.0) as u8;
    let g = (0xEB as f32 + shift).clamp(0.0, 255.0) as u8;
    let b = (0x0C as f32 + shift).clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, (230.0 * intensity) as u8)
}

// ---------------------------------------------------------------- Battery

const BATTERY_PALETTES: [[Color32; 3]; 6] = [
    [
        Color32::from_rgb(0xEF, 0xDD, 0xAF),
        Color32::from_rgb(0xED, 0xFA, 0xE9),
        Color32::from_rgb(0x3C, 0x1C, 0x87),
    ],
    [
        Color32::from_rgb(0xE4, 0xF7, 0xE8),
        Color32::from_rgb(0x15, 0xFC, 0x07),
        Color32::from_rgb(0x4B, 0x44, 0xA2),
    ],
    [
        Color32::from_rgb(0xF2, 0xF6, 0xF8),
        Color32::from_rgb(0x27, 0xA2, 0x88),
        Color32::from_rgb(0x42, 0x04, 0x38),
    ],
    [
        Color32::from_rgb(0xE6, 0xEA, 0xEB),
        Color32::from_rgb(0x02, 0x62, 0xFA),
        Color32::from_rgb(0xAF, 0xE0, 0xC3),
    ],
    [
        Color32::from_rgb(0xF3, 0xF0, 0xF8),
        Color32::from_rgb(0x2C, 0xEB, 0x44),
        Color32::from_rgb(0x1B, 0xE9, 0xE8),
    ],
    [
        Color32::from_rgb(0xE3, 0xEB, 0xFB),
        Color32::from_rgb(0xC7, 0x6C, 0x2E),
        Color32::from_rgb(0x1C, 0x08, 0x1C),
    ],
];

fn draw_battery(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    backdrop(painter, rect, intensity);
    let t = viz.phase();
    let bands = viz.bands();
    let min = rect.width().min(rect.height());
    let center = rect.center();

    let palette = BATTERY_PALETTES[((t * 0.04) as usize) % BATTERY_PALETTES.len()];
    theme::glow(painter, center, min * 0.72, palette[0], intensity * 0.30);

    for blob in 0..9usize {
        let index = (blob * 5 + 2) % bands.len();
        let power = bands[index].powf(1.25);
        let angle = t * (0.18 + blob as f32 * 0.027) + blob as f32 * 1.73;
        let orbit = min * (0.10 + 0.16 * (angle * 0.7).sin().abs());
        let cx = center.x + angle.cos() * orbit;
        let cy = center.y + (angle * 1.13).sin() * orbit * 0.72;
        let radius = min * (0.055 + power * 0.28);
        let color = palette[blob % palette.len()];
        for ring in (0..8).rev() {
            let r = radius * (0.35 + ring as f32 / 7.0);
            let alpha = (8.0 + power * 10.0) * intensity / (1.0 + ring as f32 * 0.35);
            painter.circle_filled(pos2(cx, cy), r, with_alpha(color, alpha));
        }
        painter.circle_stroke(
            pos2(cx, cy),
            radius,
            Stroke::new(1.0, with_alpha(palette[0], intensity * 0.24)),
        );
    }

    // A faint mirrored waveform grounds the otherwise abstract fields.
    let wave = viz.waveform(0);
    let baseline = rect.bottom() - rect.height() * 0.12;
    let mut points = Vec::with_capacity(HALF / 4);
    for i in (0..HALF).step_by(4) {
        let x = rect.left() + rect.width() * i as f32 / HALF as f32;
        let delta = (wave[i] as f32 - 128.0) / 128.0;
        let y = baseline + delta * rect.height() * 0.08;
        points.push(pos2(x, y));
    }
    painter.add(Shape::line(
        points,
        Stroke::new(1.2, with_alpha(palette[0], intensity * 0.42)),
    ));
}

// ---------------------------------------------------------------- Alchemy

fn draw_alchemy(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    backdrop(painter, rect, intensity);
    let center = rect.center();
    let min = rect.width().min(rect.height());
    let t = viz.phase();
    let bands = viz.bands();
    let colors = [
        Color32::from_rgb(0xA4, 0xEB, 0x0C),
        Color32::from_rgb(0x38, 0xD8, 0xE8),
        Color32::from_rgb(0xB4, 0x6C, 0xE8),
        Color32::from_rgb(0xFF, 0xB0, 0x38),
    ];

    theme::glow(painter, center, min * 0.62, colors[1], intensity * 0.20);

    // Six sine-curved arms, each modulated by a different part of the spectrum.
    for arm in 0..6usize {
        let color = colors[arm % colors.len()];
        let energy = bands[(arm * 8 + 3) % bands.len()];
        let base_angle = t * 0.35 + arm as f32 * std::f32::consts::TAU / 6.0;
        let mut points = Vec::with_capacity(28);
        for step in 0..=24 {
            let f = step as f32 / 24.0;
            let radius = min * (0.055 + f * (0.28 + energy * 0.23));
            let angle = base_angle + f * 1.1 + (t * 1.7 + f * 5.0).sin() * 0.16;
            points.push(pos2(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius * 0.78,
            ));
        }
        painter.add(Shape::line(
            points,
            Stroke::new(1.8, with_alpha(color, intensity * 0.65)),
        ));
    }

    // A spectral ring: one short segment per frequency band.
    let inner = min * 0.24;
    let segments = 180usize;
    for i in 0..segments {
        let value = bands[i * bands.len() / segments];
        let angle = i as f32 * std::f32::consts::TAU / segments as f32 + t * 0.10;
        let length = min * (0.02 + value * 0.16);
        let from = pos2(
            center.x + angle.cos() * inner,
            center.y + angle.sin() * inner,
        );
        let to = pos2(
            center.x + angle.cos() * (inner + length),
            center.y + angle.sin() * (inner + length),
        );
        painter.line_segment(
            [from, to],
            Stroke::new(1.4, with_alpha(colors[i % colors.len()], intensity * 0.72)),
        );
    }
}

// ---------------------------------------------------------------- Ambience

fn draw_ambience(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    let top = Color32::from_rgb(0x02, 0x00, 0x22);
    let bottom = Color32::from_rgb(0x00, 0x08, 0x18);
    painter.rect_filled(rect, 0, with_alpha(top, intensity));
    theme::vertical_gradient(
        painter,
        rect,
        with_alpha(top, intensity),
        with_alpha(bottom, intensity),
    );

    let center = rect.center();
    let min = rect.width().min(rect.height());
    let wave = viz.waveform(0);
    let colors = [
        Color32::from_rgb(0x8C, 0xE8, 0xFF),
        Color32::from_rgb(0x60, 0x78, 0xFF),
        Color32::from_rgb(0xCE, 0x9C, 0xFF),
    ];

    for ring in 0..3usize {
        let base = min * (0.18 + ring as f32 * 0.10);
        let amp = min * 0.06;
        let mut points = Vec::with_capacity(128);
        for step in 0..=128 {
            let a = step as f32 * std::f32::consts::TAU / 128.0;
            let idx = ((step * 7 + ring * 31) % HALF) as usize;
            let radius = base + (wave[idx] as f32 - 128.0) / 128.0 * amp;
            points.push(pos2(
                center.x + a.cos() * radius,
                center.y + a.sin() * radius * 0.72,
            ));
        }
        painter.add(Shape::line(
            points,
            Stroke::new(1.4, with_alpha(colors[ring], intensity * 0.62)),
        ));
    }

    for spark in 0..26usize {
        let phase = (viz.phase() * (0.10 + spark as f32 * 0.003) + spark as f32 * 0.137).fract();
        let x = center.x + ((spark as f32 * 2.37 + viz.phase() * 0.5).sin()) * rect.width() * 0.42;
        let y = rect.bottom() - phase * rect.height();
        let radius = 1.0 + viz.energy() * 2.6 * (1.0 - phase);
        let alpha = (1.0 - phase) * intensity * 0.8;
        painter.circle_filled(
            pos2(x, y),
            radius,
            with_alpha(colors[spark % colors.len()], alpha),
        );
    }
}

// ---------------------------------------------------------------- Plenoptic

fn draw_plenoptic(painter: &Painter, rect: Rect, viz: &Visualizer, intensity: f32) {
    backdrop(painter, rect, intensity);
    let center = rect.center();
    let min = rect.width().min(rect.height());
    let t = viz.phase();
    let bands = viz.bands();
    let energy = viz.energy();

    theme::glow(
        painter,
        center,
        min * (0.45 + energy * 0.18),
        Color32::from_rgb(0x44, 0x88, 0xFF),
        intensity * 0.24,
    );

    let sides = [3usize, 4, 5, 6, 7, 8];
    for (layer, side) in sides.iter().enumerate() {
        let hue = (t * 0.055 + layer as f32 * 0.105) % 1.0;
        let color = hsv(hue, 0.72, 0.95, (130.0 * intensity) as u8);
        let radius = min * (0.09 + layer as f32 * 0.055 + energy * 0.10);
        let rotation = t * (0.12 + layer as f32 * 0.025) + layer as f32 * 0.4;
        let points = regular_polygon(center, radius, *side, rotation);
        painter.add(Shape::convex_polygon(
            points.clone(),
            with_alpha(color, intensity * 0.055),
            Stroke::NONE,
        ));
        painter.add(Shape::closed_line(points, Stroke::new(1.3, color)));
    }

    // Radial spectrum ticks outside the polygons.
    let inner = min * 0.36;
    for i in 0..120usize {
        let value = bands[(i * bands.len() / 120) % bands.len()];
        let angle = i as f32 * std::f32::consts::TAU / 120.0 - t * 0.06;
        let length = min * (0.015 + value * 0.14);
        let from = pos2(
            center.x + angle.cos() * inner,
            center.y + angle.sin() * inner * 0.9,
        );
        let to = pos2(
            center.x + angle.cos() * (inner + length),
            center.y + angle.sin() * (inner + length) * 0.9,
        );
        painter.line_segment(
            [from, to],
            Stroke::new(
                1.2,
                hsv(
                    (i as f32 / 120.0 + t * 0.03) % 1.0,
                    0.7,
                    1.0,
                    (150.0 * intensity) as u8,
                ),
            ),
        );
    }
}

fn regular_polygon(center: Pos2, radius: f32, sides: usize, rotation: f32) -> Vec<Pos2> {
    (0..sides)
        .map(|i| {
            let angle = rotation + i as f32 * std::f32::consts::TAU / sides as f32;
            pos2(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius * 0.82,
            )
        })
        .collect()
}

// ---------------------------------------------------------------- VMP extras

fn draw_pulse(painter: &Painter, rect: Rect, viz: &Visualizer, palette: &Palette, intensity: f32) {
    let center = rect.center();
    let max_r = rect.width().min(rect.height()) * 0.5;
    let energy = viz.energy();
    theme::glow(
        painter,
        center,
        max_r * (0.55 + energy * 0.25),
        palette.accent,
        0.20 * intensity,
    );
    for i in 0..7 {
        let t = i as f32 / 7.0;
        let pulse = (viz.phase() * 0.9 + t).fract();
        let radius = max_r * (0.18 + pulse * 0.82);
        let alpha = ((1.0 - pulse) * (0.18 + energy * 0.30) * intensity * 255.0) as u8;
        if alpha == 0 {
            continue;
        }
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                1.0 + (1.0 - pulse) * 2.0,
                Color32::from_rgba_unmultiplied(
                    palette.accent_hover.r(),
                    palette.accent_hover.g(),
                    palette.accent_hover.b(),
                    alpha,
                ),
            ),
        );
    }
    painter.circle_filled(
        center,
        max_r * (0.10 + energy * 0.08),
        Color32::from_rgba_unmultiplied(
            palette.accent_hover.r(),
            palette.accent_hover.g(),
            palette.accent_hover.b(),
            (50.0 * intensity) as u8,
        ),
    );
}

fn draw_aurora(painter: &Painter, rect: Rect, viz: &Visualizer, palette: &Palette, intensity: f32) {
    let bars = viz.bars();
    let phase = viz.phase();
    let energy = viz.energy();
    let colors = [
        palette.accent,
        Color32::from_rgb(0x55, 0xC8, 0xD8),
        Color32::from_rgb(0x8A, 0x7B, 0xE8),
        Color32::from_rgb(0x3E, 0x9B, 0xE8),
    ];
    for layer in 0..4 {
        let t = layer as f32 / 4.0;
        let band = bars[(layer * 11) % BANDS];
        let x = rect.left()
            + rect.width() * (0.22 + 0.56 * (0.5 + 0.5 * (phase * (0.6 + t) + t * 7.0).sin()));
        let y = rect.center().y
            + rect.height() * (0.16 * (phase * 0.8 + t * 5.0).cos() + (band - 0.4) * 0.18);
        let radius = rect.width().min(rect.height()) * (0.16 + band * 0.20);
        let color = colors[layer % colors.len()];
        let alpha = ((0.10 + energy * 0.08) * intensity * 255.0) as u8;
        if alpha == 0 {
            continue;
        }
        for ring in (0..6).rev() {
            let rr = radius * (0.45 + ring as f32 / 6.0);
            let a = alpha / (ring + 2);
            painter.circle_filled(
                pos2(x, y),
                rr,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a),
            );
        }
    }
    let horizon = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - 2.0),
        pos2(rect.right(), rect.bottom()),
    );
    theme::vertical_gradient(
        painter,
        horizon,
        Color32::from_rgba_unmultiplied(0, 0, 0, 0),
        Color32::from_rgba_unmultiplied(
            palette.accent.r(),
            palette.accent.g(),
            palette.accent.b(),
            40,
        ),
    );
}

/// Small inline spectrum used in the transport bar and compact player.
pub fn mini_bars(painter: &Painter, rect: Rect, viz: &Visualizer, color: Color32, bars: usize) {
    let values = viz.bars();
    let count = bars.min(values.len()).max(1);
    let gap = 1.5;
    let width = ((rect.width() - gap * (count as f32 - 1.0)) / count as f32).max(1.0);
    for i in 0..count {
        let idx = i * values.len() / count;
        let value = values[idx].max(0.04);
        let h = value * rect.height();
        let x = rect.left() + i as f32 * (width + gap);
        let bar = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + width, rect.bottom()));
        painter.rect_filled(bar, 1, color);
    }
}

/// A subtle moving waveform for empty states.
pub fn idle_wave(painter: &Painter, rect: Rect, time: f32, color: Color32) {
    let mut points = Vec::new();
    let count = 80;
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let x = rect.left() + rect.width() * t;
        let y = rect.center().y
            + (t * 9.0 + time * 1.2).sin() * rect.height() * 0.06
            + (t * 23.0 - time * 0.7).sin() * rect.height() * 0.03;
        points.push(pos2(x, y));
    }
    painter.add(Shape::line(points, Stroke::new(1.2, color)));
}

pub fn art_glow_center(rect: Rect) -> Pos2 {
    pos2(rect.center().x, rect.center().y - rect.height() * 0.05)
}

pub fn sample_width(rect: Rect) -> f32 {
    rect.width().min(640.0)
}

pub fn height_hint() -> f32 {
    vec2(0.0, 0.0).y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_sine(viz: &mut Visualizer, hz: f32, amplitude: f32, chunks: usize) {
        let rate = crate::audio::engine::SAMPLE_RATE as f32;
        let mut samples = Vec::new();
        for frame in 0..(chunks * HOP) {
            let t = frame as f32 / rate;
            let value = (t * hz * std::f32::consts::TAU).sin() * amplitude;
            samples.push(value);
            samples.push(value);
        }
        viz.update(&samples, true, 1.0 / 60.0);
    }

    #[test]
    fn spectrum_reacts_to_full_scale_audio() {
        let mut viz = Visualizer::new();
        for _ in 0..3 {
            feed_sine(&mut viz, 1000.0, 0.8, 1);
        }
        assert!(viz.snapshots() >= 1, "analyser produced no snapshots");

        let spectrum = viz.frequency(0);
        let (peak_index, peak) = spectrum
            .iter()
            .enumerate()
            .max_by_key(|(_, byte)| **byte)
            .map(|(index, byte)| (index, *byte))
            .unwrap();
        assert!(peak > 60, "spectrum peak byte was {peak}");

        // A 1 kHz tone lands in FFT bin 42 at 48 kHz; WMP's layout starts at
        // bin 3, so the peak byte should be around index 39.
        assert!(
            (peak_index as i32 - 39).abs() <= 4,
            "1 kHz peak landed at index {peak_index}"
        );

        let energy = viz.bands().iter().copied().fold(0.0f32, f32::max);
        assert!(energy > 0.1, "bars stayed at {energy}");
    }

    #[test]
    fn every_visualisation_paints_without_panicking() {
        let mut viz = Visualizer::new();
        for _ in 0..3 {
            feed_sine(&mut viz, 1000.0, 0.8, 1);
        }
        let palette = crate::theme::Palette::for_theme(crate::types::ThemeId::Aero);
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 200.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = screen;
                for kind in VisualizationKind::ALL {
                    draw(ui.painter(), rect, &viz, &palette, kind, 1.0);
                }
            });
        });
        output.textures_delta.clear();
        assert!(
            !output.shapes.is_empty(),
            "the visualisers produced no paint primitives"
        );
    }

    #[test]
    fn silence_maps_to_zero_spectrum_and_mid_waveform() {
        let mut viz = Visualizer::new();
        let silence = vec![0.0f32; HOP * 2 * 2];
        for _ in 0..2 {
            viz.update(&silence, true, 1.0 / 60.0);
        }
        assert!(viz.frequency(0).iter().all(|b| *b == 0));
        assert!(viz.waveform(0).iter().all(|b| *b == 128));
    }
}
