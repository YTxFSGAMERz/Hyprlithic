//! `quickshell:equalizer` — EasyEffects 10-band equalizer popup state machine.
//!
//! Mirrors `modules/ii/equalizer/{EqualizerPopup,EqualizerView}.qml`:
//! - Layer-shell namespace `quickshell:equalizer`, popup size `820x600`.
//! - 10 standard ISO frequency bands (`31 Hz` to `16 kHz`), clamped `-12.0..=+12.0 dB`.
//! - Built-in & custom presets dropdown, bypass toggle, reset to flat.
//! - Curve sample generator for smooth frequency-response drawing.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:equalizer";
pub const GLASS_NAMESPACE: &str = "hyprlithic-equalizer";
pub const POPUP_WIDTH: f32 = 820.0;
pub const POPUP_HEIGHT: f32 = 600.0;
pub const BAND_COUNT: usize = 10;
pub const MIN_GAIN_DB: f32 = -12.0;
pub const MAX_GAIN_DB: f32 = 12.0;

pub const BAND_FREQUENCIES_HZ: [u32; BAND_COUNT] = [
    31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000,
];

pub const BAND_LABELS: [&str; BAND_COUNT] = [
    "31", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

/// Equalizer preset holding 10 band gains in dB.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualizerPreset {
    pub name: String,
    pub gains_db: [f32; BAND_COUNT],
    pub is_custom: bool,
}

impl EqualizerPreset {
    pub fn builtins() -> Vec<Self> {
        let mk = |name: &str, gains_db: [f32; BAND_COUNT]| Self {
            name: name.to_string(),
            gains_db,
            is_custom: false,
        };
        vec![
            mk("Flat", [0.0; BAND_COUNT]),
            mk("Bass Boost", [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.5, 1.0]),
            mk("Vocal", [-2.0, -1.5, -0.5, 1.5, 3.5, 4.0, 3.0, 1.5, 0.0, -1.0]),
            mk("Rock", [4.5, 3.5, 2.0, 0.5, -1.0, 0.0, 2.0, 3.5, 4.0, 4.5]),
            mk("Electronic", [5.0, 4.0, 1.5, 0.0, -1.5, 1.0, 2.5, 3.0, 4.5, 5.0]),
            mk("Classical", [0.0, 0.5, 1.0, 1.5, 0.5, 0.0, -0.5, 0.5, 1.5, 2.5]),
            mk("Acoustic", [3.0, 2.5, 1.5, 0.5, 1.0, 1.5, 2.5, 2.0, 2.5, 2.0]),
            mk("Night Mode", [-3.0, -2.0, 0.0, 1.5, 2.5, 2.0, 1.0, -0.5, -2.0, -3.0]),
        ]
    }
}

/// Slider layout descriptor for a single frequency band.
#[derive(Debug, Clone, PartialEq)]
pub struct BandSliderLayout {
    pub index: usize,
    pub freq_hz: u32,
    pub label: &'static str,
    pub gain_db: f32,
    /// Normalized slider value in `0.0..=1.0` (`0.5` = `0 dB`).
    pub normalized: f32,
    pub x: f32,
    pub w: f32,
}

/// Complete equalizer layout descriptor for rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualizerLayout {
    pub width: f32,
    pub height: f32,
    pub bypassed: bool,
    pub preset_name: String,
    pub dropdown_open: bool,
    pub bands: Vec<BandSliderLayout>,
    pub curve_points: Vec<(f32, f32)>,
}

/// Typed actions emitted by the equalizer module.
#[derive(Debug, Clone, PartialEq)]
pub enum EqualizerAction {
    Close,
    SetBandGain { index: usize, freq_hz: u32, gain_db: f32 },
    LoadPreset { name: String, gains_db: [f32; BAND_COUNT] },
    SavePreset { name: String, gains_db: [f32; BAND_COUNT] },
    DeletePreset { name: String },
    SetBypass { bypassed: bool },
    ResetFlat,
}

/// Equalizer popup state machine.
#[derive(Debug, Clone)]
pub struct EqualizerState {
    pub open: bool,
    pub bypassed: bool,
    pub dropdown_open: bool,
    pub active_preset: String,
    pub gains_db: [f32; BAND_COUNT],
    pub presets: Vec<EqualizerPreset>,
    pub preamp_db: f32,
}

impl Default for EqualizerState {
    fn default() -> Self {
        Self {
            open: false,
            bypassed: false,
            dropdown_open: false,
            active_preset: "Flat".to_string(),
            gains_db: [0.0; BAND_COUNT],
            presets: EqualizerPreset::builtins(),
            preamp_db: 0.0,
        }
    }
}

impl EqualizerState {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.dropdown_open = false;
        }
    }

    pub fn close(&mut self) -> EqualizerAction {
        self.open = false;
        self.dropdown_open = false;
        EqualizerAction::Close
    }

    pub fn toggle_dropdown(&mut self) {
        self.dropdown_open = !self.dropdown_open;
    }

    pub fn set_band_gain(&mut self, index: usize, gain_db: f32) -> Option<EqualizerAction> {
        if index >= BAND_COUNT {
            return None;
        }
        let clamped = gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB);
        self.gains_db[index] = clamped;
        self.active_preset = "Custom".to_string();
        Some(EqualizerAction::SetBandGain {
            index,
            freq_hz: BAND_FREQUENCIES_HZ[index],
            gain_db: clamped,
        })
    }

    pub fn toggle_bypass(&mut self) -> EqualizerAction {
        self.bypassed = !self.bypassed;
        EqualizerAction::SetBypass {
            bypassed: self.bypassed,
        }
    }

    pub fn reset(&mut self) -> EqualizerAction {
        self.gains_db = [0.0; BAND_COUNT];
        self.preamp_db = 0.0;
        self.active_preset = "Flat".to_string();
        EqualizerAction::ResetFlat
    }

    pub fn select_preset(&mut self, name: &str) -> Option<EqualizerAction> {
        let preset = self.presets.iter().find(|p| p.name == name)?.clone();
        self.gains_db = preset.gains_db;
        self.active_preset = preset.name.clone();
        self.dropdown_open = false;
        Some(EqualizerAction::LoadPreset {
            name: preset.name,
            gains_db: preset.gains_db,
        })
    }

    pub fn save_custom_preset(&mut self, name: &str) -> Option<EqualizerAction> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(existing) = self.presets.iter_mut().find(|p| p.name == trimmed) {
            if !existing.is_custom {
                return None;
            }
            existing.gains_db = self.gains_db;
        } else {
            self.presets.push(EqualizerPreset {
                name: trimmed.to_string(),
                gains_db: self.gains_db,
                is_custom: true,
            });
        }
        self.active_preset = trimmed.to_string();
        Some(EqualizerAction::SavePreset {
            name: trimmed.to_string(),
            gains_db: self.gains_db,
        })
    }

    pub fn delete_custom_preset(&mut self, name: &str) -> Option<EqualizerAction> {
        let pos = self
            .presets
            .iter()
            .position(|p| p.name == name && p.is_custom)?;
        self.presets.remove(pos);
        if self.active_preset == name {
            self.active_preset = "Custom".to_string();
        }
        Some(EqualizerAction::DeletePreset {
            name: name.to_string(),
        })
    }

    /// Generate smooth normalized `(t, norm_gain)` curve samples for drawing.
    pub fn curve_samples(&self, steps_per_segment: usize) -> Vec<(f32, f32)> {
        let steps = steps_per_segment.max(1);
        let span = MAX_GAIN_DB - MIN_GAIN_DB;
        let active_gains: [f32; BAND_COUNT] = if self.bypassed {
            [0.0; BAND_COUNT]
        } else {
            self.gains_db
        };
        let norm = |g: f32| ((g - MIN_GAIN_DB) / span).clamp(0.0, 1.0);
        let mut pts = Vec::with_capacity((BAND_COUNT - 1) * steps + 1);
        for i in 0..(BAND_COUNT - 1) {
            let p0 = norm(active_gains[i.saturating_sub(1)]);
            let p1 = norm(active_gains[i]);
            let p2 = norm(active_gains[i + 1]);
            let p3 = norm(active_gains[(i + 2).min(BAND_COUNT - 1)]);
            for s in 0..steps {
                let t = s as f32 / steps as f32;
                let y = catmull_rom(p0, p1, p2, p3, t).clamp(0.0, 1.0);
                let x = (i as f32 + t) / (BAND_COUNT - 1) as f32;
                pts.push((x, y));
            }
        }
        pts.push((1.0, norm(active_gains[BAND_COUNT - 1])));
        pts
    }

    pub fn build_layout(&self) -> EqualizerLayout {
        let span = MAX_GAIN_DB - MIN_GAIN_DB;
        let col_w = (POPUP_WIDTH - 64.0) / BAND_COUNT as f32;
        let bands = (0..BAND_COUNT)
            .map(|i| {
                let gain = self.gains_db[i];
                BandSliderLayout {
                    index: i,
                    freq_hz: BAND_FREQUENCIES_HZ[i],
                    label: BAND_LABELS[i],
                    gain_db: gain,
                    normalized: ((gain - MIN_GAIN_DB) / span).clamp(0.0, 1.0),
                    x: 32.0 + i as f32 * col_w,
                    w: col_w,
                }
            })
            .collect();
        EqualizerLayout {
            width: POPUP_WIDTH,
            height: POPUP_HEIGHT,
            bypassed: self.bypassed,
            preset_name: self.active_preset.clone(),
            dropdown_open: self.dropdown_open,
            bands,
            curve_points: self.curve_samples(6),
        }
    }
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}
