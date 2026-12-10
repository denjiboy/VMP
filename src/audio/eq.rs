//! 10-band graphic equaliser implemented with cascaded peaking biquads.

use serde::{Deserialize, Serialize};

pub const BAND_FREQS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub const BAND_LABELS: [&str; 10] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqPreset {
    Flat,
    Rock,
    Pop,
    Jazz,
    Classical,
    Bass,
    Treble,
    Vocal,
    Custom,
}

impl Default for EqPreset {
    fn default() -> Self {
        Self::Flat
    }
}

impl EqPreset {
    pub const ALL: [Self; 9] = [
        Self::Flat,
        Self::Rock,
        Self::Pop,
        Self::Jazz,
        Self::Classical,
        Self::Bass,
        Self::Treble,
        Self::Vocal,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Rock => "Rock",
            Self::Pop => "Pop",
            Self::Jazz => "Jazz",
            Self::Classical => "Classical",
            Self::Bass => "Bass boost",
            Self::Treble => "Treble boost",
            Self::Vocal => "Vocal",
            Self::Custom => "Custom",
        }
    }

    pub fn gains(self) -> [f32; 10] {
        match self {
            Self::Flat | Self::Custom => [0.0; 10],
            Self::Rock => [5.0, 4.0, 3.0, 1.5, -0.5, -1.0, 0.0, 2.0, 3.5, 4.5],
            Self::Pop => [-1.5, -1.0, 0.0, 2.0, 3.5, 3.0, 1.0, 0.0, -1.0, -1.5],
            Self::Jazz => [3.0, 2.0, 1.0, 2.0, -1.0, -1.5, 0.0, 1.5, 2.5, 3.0],
            Self::Classical => [4.0, 3.0, 2.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0],
            Self::Bass => [8.0, 7.0, 5.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Self::Treble => [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 5.0, 7.0, 8.0],
            Self::Vocal => [-2.0, -1.5, 0.0, 2.0, 4.0, 4.5, 3.5, 1.5, 0.0, -1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EqSettings {
    pub enabled: bool,
    pub preset: EqPreset,
    pub gains: [f32; 10],
    pub preamp: f32,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: EqPreset::Flat,
            gains: [0.0; 10],
            preamp: 0.0,
        }
    }
}

impl EqSettings {
    pub fn set_preset(&mut self, preset: EqPreset) {
        self.preset = preset;
        if preset != EqPreset::Custom {
            self.gains = preset.gains();
        }
    }

    pub fn set_gain(&mut self, band: usize, gain: f32) {
        if band < self.gains.len() {
            self.gains[band] = gain.clamp(-12.0, 12.0);
            self.preset = EqPreset::Custom;
        }
    }

    pub fn is_flat(&self) -> bool {
        self.gains.iter().all(|g| g.abs() < 0.01) && self.preamp.abs() < 0.01
    }

    pub fn make_processor(&self) -> EqProcessor {
        EqProcessor::new(self)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, coeffs: &BiquadCoeffs, x: f32) -> f32 {
        let y = coeffs.b0 * x + self.z1;
        self.z1 = coeffs.b1 * x - coeffs.a1 * y + self.z2;
        self.z2 = coeffs.b2 * x - coeffs.a2 * y;
        y
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Band {
    coeffs: BiquadCoeffs,
    left: BiquadState,
    right: BiquadState,
}

impl Band {
    fn rebuild(&mut self, freq: f32, gain_db: f32, sample_rate: f32) {
        if gain_db.abs() < 0.01 {
            self.coeffs = BiquadCoeffs {
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
                a1: 0.0,
                a2: 0.0,
            };
            return;
        }

        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let q = 1.4;
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.coeffs = BiquadCoeffs {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        };
    }
}

/// Processes interleaved stereo f32 samples. State persists across chunks so that
/// filter tails are continuous.
pub struct EqProcessor {
    enabled: bool,
    preamp: f32,
    bands: [Band; 10],
}

impl EqProcessor {
    pub fn new(settings: &EqSettings) -> Self {
        let mut processor = Self {
            enabled: settings.enabled && !settings.is_flat(),
            preamp: 10.0_f32.powf(settings.preamp / 20.0),
            bands: [Band::default(); 10],
        };
        for (i, band) in processor.bands.iter_mut().enumerate() {
            band.rebuild(BAND_FREQS[i], settings.gains[i], 48_000.0);
        }
        processor
    }

    #[inline]
    pub fn process_stereo(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !self.enabled {
            return (left, right);
        }
        let mut l = left * self.preamp;
        let mut r = right * self.preamp;
        for band in &mut self.bands {
            l = band.left.process(&band.coeffs, l);
            r = band.right.process(&band.coeffs, r);
        }
        (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_processor_is_transparent() {
        let settings = EqSettings::default();
        let mut processor = settings.make_processor();
        let (l, r) = processor.process_stereo(0.25, -0.25);
        assert!((l - 0.25).abs() < 1e-6);
        assert!((r + 0.25).abs() < 1e-6);
    }

    #[test]
    fn presets_have_ten_bands() {
        for preset in EqPreset::ALL {
            assert_eq!(preset.gains().len(), 10);
        }
    }
}
