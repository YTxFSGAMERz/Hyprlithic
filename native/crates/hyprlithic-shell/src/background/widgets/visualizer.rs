//! Desktop audio `VisualizerWidget` + `VisualizerEngine` (5 modes, 4 extracted GLSL shaders).
//!
//! Mirrors `VisualizerEngine.qml`, `VisualizerShader.qml`, `VisualizerWidget.qml`:
//! - Modes: `bars` (4px bars, 8px spacing, 3-tap `[0.2, 0.6, 0.2]` smoothing)
//!   and 4 GPU shaders: `aurora`, `ring`, `dots`, `mirror` (`shaders/visualizer/<mode>.frag`).
//! - Engine math: `maxBands=52`, `maxValue=1000`, attack `dt*18`, release `dt*5`,
//!   peak hold `0.35s`, fall `0.45/s`, bass beat pulse (bands 0..4), fade in `dt*4` / out `dt*1.5`.
//! - Stops ticking at `!playing && fade < 0.002` (0 idle CPU).
//! - Packs `levels` / `peaks` into `13` `vec4` uniforms (`b0..b12`, `p0..p12`).

pub const MAX_BANDS: usize = 52;
pub const MAX_VALUE: f32 = 1000.0;
pub const PACKED_VEC4_COUNT: usize = 13; // 13 * 4 = 52
pub const BARS_WIDTH_PX: f32 = 4.0;
pub const BARS_SPACING_PX: f32 = 8.0;
pub const BARS_HEIGHT_PX: f32 = 240.0;
pub const BARS_MAX_BAR_HEIGHT_PX: f32 = 220.0;
pub const DEFAULT_BAND_HEIGHT_PX: f32 = 260.0;
pub const DEFAULT_RING_SIZE_PX: f32 = 380.0;
pub const MIN_RING_SIZE_PX: f32 = 200.0;
pub const MAX_RING_SIZE_PX: f32 = 900.0;
pub const SILENCE_TIMEOUT_MS: u64 = 1000;

/// All 5 visualizer rendering modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VisualizerMode {
    Bars,
    Aurora,
    Ring,
    Dots,
    Mirror,
}

impl VisualizerMode {
    pub const ALL: [Self; 5] = [Self::Bars, Self::Aurora, Self::Ring, Self::Dots, Self::Mirror];

    pub const fn is_shader(self) -> bool {
        !matches!(self, Self::Bars)
    }

    pub const fn is_ring(self) -> bool {
        matches!(self, Self::Ring)
    }

    pub const fn shader_filename(self) -> Option<&'static str> {
        match self {
            Self::Bars => None,
            Self::Aurora => Some("visualizer/aurora.frag"),
            Self::Ring => Some("visualizer/ring.frag"),
            Self::Dots => Some("visualizer/dots.frag"),
            Self::Mirror => Some("visualizer/mirror.frag"),
        }
    }

    /// Exact numeric `HyprlithicShaderId` matching `native/render/include/hyprlithic_render.h`.
    pub const fn render_shader_id(self) -> Option<i32> {
        match self {
            Self::Bars => None,
            Self::Aurora => Some(30),
            Self::Dots => Some(31),
            Self::Mirror => Some(32),
            Self::Ring => Some(33),
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aurora" => Self::Aurora,
            "ring" => Self::Ring,
            "dots" => Self::Dots,
            "mirror" => Self::Mirror,
            _ => Self::Bars,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSource {
    Theme,
    Cover,
}

/// Exact `VisualizerEngine.qml` smoothing, peak-hold, beat, and fade state.
#[derive(Debug, Clone)]
pub struct VisualizerEngine {
    pub active: bool,
    pub sensitivity: f32,
    pub band_count: usize,
    pub time: f32,
    pub bass: f32,
    pub fade: f32,
    pub levels: [f32; MAX_BANDS],
    pub peaks: [f32; MAX_BANDS],
    peak_hold: [f32; MAX_BANDS],
    bass_average: f32,
    ms_since_signal: f32,
    running: bool,
}

impl Default for VisualizerEngine {
    fn default() -> Self {
        Self {
            active: true,
            sensitivity: 1.0,
            band_count: 0,
            time: 0.0,
            bass: 0.0,
            fade: 0.0,
            levels: [0.0; MAX_BANDS],
            peaks: [0.0; MAX_BANDS],
            peak_hold: [0.0; MAX_BANDS],
            bass_average: 0.0,
            ms_since_signal: SILENCE_TIMEOUT_MS as f32 + 1.0,
            running: false,
        }
    }
}

impl VisualizerEngine {
    pub const fn is_running(&self) -> bool {
        self.running
    }

    /// Feeds raw `cava` ASCII samples (`0..=1000`). Wakes ticker iff any sample > 0.
    pub fn on_raw_samples(&mut self, raw: &[f32]) {
        if !self.active {
            return;
        }
        if !raw.is_empty() {
            self.band_count = raw.len().min(MAX_BANDS);
        }
        if raw.iter().any(|&v| v > 0.0) {
            self.ms_since_signal = 0.0;
            self.running = true;
        }
    }

    /// Advances simulation by `dt` seconds (clamped to `0.1s` matching `VisualizerEngine.qml`).
    /// Returns `true` while ticker should remain active.
    pub fn step(&mut self, dt_raw: f32, raw: &[f32]) -> bool {
        if !self.running {
            return false;
        }
        let dt = dt_raw.clamp(0.0, 0.1);
        if raw.iter().any(|&v| v > 0.0) {
            self.ms_since_signal = 0.0;
        } else {
            self.ms_since_signal += dt * 1000.0;
        }
        let playing = self.ms_since_signal < SILENCE_TIMEOUT_MS as f32;
        self.time += dt;
        let fade_target = if playing { 1.0 } else { 0.0 };
        let fade_rate = if playing { 4.0 } else { 1.5 };
        self.fade += (fade_target - self.fade) * (dt * fade_rate).min(1.0);

        let mut bass_now = 0.0f32;
        for i in 0..MAX_BANDS {
            let target = if playing && i < raw.len() {
                (raw[i] / MAX_VALUE * self.sensitivity).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let lvl = self.levels[i];
            let rate = if target > lvl { 18.0 } else { 5.0 };
            self.levels[i] = lvl + (target - lvl) * (dt * rate).min(1.0);
            if self.levels[i] >= self.peaks[i] {
                self.peaks[i] = self.levels[i];
                self.peak_hold[i] = 0.35;
            } else if self.peak_hold[i] > 0.0 {
                self.peak_hold[i] -= dt;
            } else {
                self.peaks[i] = self.levels[i].max(self.peaks[i] - dt * 0.45);
            }
            if i < 4 {
                bass_now += target * 0.25;
            }
        }

        self.bass_average += (bass_now - self.bass_average) * (dt * 1.5).min(1.0);
        if bass_now > self.bass_average * 1.3 + 0.04 && bass_now > 0.25 {
            self.bass = (self.bass + (bass_now - self.bass_average) * 2.5).min(1.0);
        }
        self.bass *= (-dt * 5.0).exp();

        if !playing && self.fade < 0.002 {
            self.fade = 0.0;
            self.running = false;
            return false;
        }
        true
    }

    /// Packs levels and peaks four-per-`vec4` into `b0..b12` and `p0..p12`.
    pub fn packed_uniforms(&self) -> ([[f32; 4]; PACKED_VEC4_COUNT], [[f32; 4]; PACKED_VEC4_COUNT]) {
        let mut b = [[0.0f32; 4]; PACKED_VEC4_COUNT];
        let mut p = [[0.0f32; 4]; PACKED_VEC4_COUNT];
        for k in 0..PACKED_VEC4_COUNT {
            let i = k * 4;
            b[k] = [self.levels[i], self.levels[i + 1], self.levels[i + 2], self.levels[i + 3]];
            p[k] = [self.peaks[i], self.peaks[i + 1], self.peaks[i + 2], self.peaks[i + 3]];
        }
        (b, p)
    }
}

/// Resamples & 3-tap smooths raw cava values for `bars` mode (`[0.2, 0.6, 0.2]`).
pub fn smooth_bars(raw: &[f32], screen_width: f32) -> Vec<f32> {
    let count = ((screen_width / (BARS_WIDTH_PX + BARS_SPACING_PX)).floor() as usize).max(1);
    if raw.is_empty() {
        return vec![BARS_WIDTH_PX; count];
    }
    let last = (raw.len() - 1) as f32;
    let mut mapped = vec![0.0f32; count];
    for (i, slot) in mapped.iter_mut().enumerate() {
        let progress = if count > 1 { i as f32 / (count - 1) as f32 } else { 0.0 };
        let rel = progress * last;
        let lo = rel.floor() as usize;
        let hi = rel.ceil().min(last) as usize;
        let mix = rel - lo as f32;
        *slot = raw[lo] * (1.0 - mix) + raw[hi] * mix;
    }
    let mut out = vec![0.0f32; count];
    for i in 0..count {
        let prev = mapped[i.saturating_sub(1)];
        let next = mapped[(i + 1).min(count - 1)];
        let smoothed = prev * 0.2 + mapped[i] * 0.6 + next * 0.2;
        out[i] = BARS_WIDTH_PX.max((smoothed / MAX_VALUE) * BARS_MAX_BAR_HEIGHT_PX);
    }
    out
}

/// Lifts HSL cover colors (`sat >= 0.45`, `lum in 0.62..=0.85`) matching `VisualizerWidget.qml`.
pub fn lift_cover_hsl(hue: f32, sat: f32, lum: f32) -> (f32, f32, f32) {
    (hue.max(0.0), sat.max(0.45), lum.clamp(0.62, 0.85))
}

#[derive(Debug, Clone)]
pub struct VisualizerWidgetState {
    pub mode: VisualizerMode,
    pub color_source: ColorSource,
    pub ring_size: f32,
    pub band_height: f32,
    pub has_cover: bool,
    pub engine: VisualizerEngine,
}

impl Default for VisualizerWidgetState {
    fn default() -> Self {
        Self {
            mode: VisualizerMode::Bars,
            color_source: ColorSource::Theme,
            ring_size: DEFAULT_RING_SIZE_PX,
            band_height: DEFAULT_BAND_HEIGHT_PX,
            has_cover: false,
            engine: VisualizerEngine::default(),
        }
    }
}

impl VisualizerWidgetState {
    pub fn set_ring_size(&mut self, size: f32) {
        self.ring_size = size.clamp(MIN_RING_SIZE_PX, MAX_RING_SIZE_PX).round();
    }

    pub fn dimensions(&self, screen_w: f32) -> (f32, f32) {
        match self.mode {
            VisualizerMode::Ring => (self.ring_size, self.ring_size),
            VisualizerMode::Bars => (screen_w, BARS_HEIGHT_PX),
            _ => (screen_w, self.band_height),
        }
    }

    /// M3 color roles (`color1`, `color2`, `color3`) matching `VisualizerWidget.qml`.
    pub const fn theme_palette_roles(&self) -> (&'static str, &'static str, &'static str) {
        match self.mode {
            VisualizerMode::Aurora => ("primary", "tertiary", "secondary"),
            VisualizerMode::Ring => ("primary", "tertiary", "primaryContainer"),
            VisualizerMode::Dots => ("onBackground", "primary", "error"),
            VisualizerMode::Bars | VisualizerMode::Mirror => ("primary", "primaryContainer", "tertiary"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_attack_peak_hold_and_idle_stop() {
        let mut eng = VisualizerEngine::default();
        let mut loud = [0.0f32; 50];
        loud[0] = 900.0;
        loud[1] = 800.0;
        loud[2] = 700.0;
        loud[3] = 600.0;
        eng.on_raw_samples(&loud);
        assert!(eng.is_running());
        assert!(eng.step(0.05, &loud));
        assert!(eng.levels[0] > 0.5);
        assert!(eng.bass > 0.0);
        let (b, p) = eng.packed_uniforms();
        assert!((b[0][0] - eng.levels[0]).abs() < 0.0001);
        assert!((p[0][0] - eng.peaks[0]).abs() < 0.0001);

        let silent = [0.0f32; 50];
        for _ in 0..80 {
            if !eng.step(0.1, &silent) {
                break;
            }
        }
        assert!(!eng.is_running());
        assert_eq!(eng.fade, 0.0);
    }

    #[test]
    fn all_modes_and_bar_smoothing() {
        assert_eq!(VisualizerMode::ALL.len(), 5);
        let shader_count = VisualizerMode::ALL.iter().filter(|m| m.is_shader()).count();
        assert_eq!(shader_count, 4);
        let bars = smooth_bars(&[0.0, 1000.0, 0.0], 120.0);
        assert_eq!(bars.len(), 10);
        assert!(bars[4] > bars[0]);
        assert_eq!(lift_cover_hsl(-1.0, 0.2, 0.99), (0.0, 0.45, 0.85));
    }
}
