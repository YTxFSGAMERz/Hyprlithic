//! All 14 extracted wallpaper transition shaders + 1000ms InOutQuad driver.
//!
//! Mirrors `Background.qml` and `native/render/shaders/transitions/*.frag`:
//! - 13 selectable shaders in `shaderList` + `circle.frag` (extracted from QSB, kept available).
//! - Duration: `1000ms` (`InOutQuad`), `time` advances by `16/1000` per 16ms frame tick.
//! - Supports exact uniform variants (`fromImage`/`toImage` vs `source1`/`source2`,
//!   `aspectRatio`, `aspectX`/`aspectY`, `origin`).

pub const TRANSITION_DURATION_MS: f32 = 1000.0;
pub const FRAME_TIME_STEP: f32 = 16.0 / 1000.0;

/// Uniform layout expected by each extracted transition fragment shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionUniformLayout {
    /// `source1`, `source2`, `progress`, `time` (`#version 300 es` originals)
    SourcePairWithTime,
    /// `fromImage`, `toImage`, `progress`
    FromToBasic,
    /// `fromImage`, `toImage`, `progress`, `aspectRatio`
    FromToAspect,
    /// `fromImage`, `toImage`, `progress`, `aspectRatio`, `origin`
    FromToAspectOrigin,
    /// `fromImage`, `toImage`, `progress`, `aspectX`, `aspectY`, `aspectRatio`, `origin`
    FromToAspectXYOrigin,
}

/// All 14 extracted transition shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionShader {
    CirclePit,
    CircleSelect,
    Magic,
    Doom,
    Peel,
    Transition,
    Pixelate,
    Stripes,
    Crt,
    Dissolve,
    Glitch,
    Ripple,
    Shatter,
    /// Extracted on disk (`circle.frag`), omitted from QML `shaderList`.
    Circle,
}

impl TransitionShader {
    /// 13 shaders listed in QML `shaderList`.
    pub const SELECTABLE: [Self; 13] = [
        Self::CirclePit,
        Self::CircleSelect,
        Self::Magic,
        Self::Doom,
        Self::Peel,
        Self::Transition,
        Self::Pixelate,
        Self::Stripes,
        Self::Crt,
        Self::Dissolve,
        Self::Glitch,
        Self::Ripple,
        Self::Shatter,
    ];

    /// All 14 extracted transition shaders.
    pub const ALL: [Self; 14] = [
        Self::CirclePit,
        Self::CircleSelect,
        Self::Magic,
        Self::Doom,
        Self::Peel,
        Self::Transition,
        Self::Pixelate,
        Self::Stripes,
        Self::Crt,
        Self::Dissolve,
        Self::Glitch,
        Self::Ripple,
        Self::Shatter,
        Self::Circle,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::CirclePit => "circlePit",
            Self::CircleSelect => "circleSelect",
            Self::Magic => "magic",
            Self::Doom => "Doom",
            Self::Peel => "Peel",
            Self::Transition => "transition",
            Self::Pixelate => "pixelate",
            Self::Stripes => "stripes",
            Self::Crt => "crt",
            Self::Dissolve => "dissolve",
            Self::Glitch => "glitch",
            Self::Ripple => "ripple",
            Self::Shatter => "shatter",
            Self::Circle => "circle",
        }
    }

    pub const fn shader_filename(self) -> &'static str {
        match self {
            Self::CirclePit => "transitions/circlePit.frag",
            Self::CircleSelect => "transitions/circleSelect.frag",
            Self::Magic => "transitions/magic.frag",
            Self::Doom => "transitions/Doom.frag",
            Self::Peel => "transitions/Peel.frag",
            Self::Transition => "transitions/transition.frag",
            Self::Pixelate => "transitions/pixelate.frag",
            Self::Stripes => "transitions/stripes.frag",
            Self::Crt => "transitions/crt.frag",
            Self::Dissolve => "transitions/dissolve.frag",
            Self::Glitch => "transitions/glitch.frag",
            Self::Ripple => "transitions/ripple.frag",
            Self::Shatter => "transitions/shatter.frag",
            Self::Circle => "transitions/circle.frag",
        }
    }

    pub const fn uniform_layout(self) -> TransitionUniformLayout {
        match self {
            Self::Crt | Self::Dissolve | Self::Glitch | Self::Ripple | Self::Shatter => {
                TransitionUniformLayout::SourcePairWithTime
            }
            Self::Doom | Self::Peel | Self::CirclePit | Self::Transition => {
                TransitionUniformLayout::FromToBasic
            }
            Self::Circle => TransitionUniformLayout::FromToAspect,
            Self::CircleSelect | Self::Magic => TransitionUniformLayout::FromToAspectOrigin,
            Self::Pixelate | Self::Stripes => TransitionUniformLayout::FromToAspectXYOrigin,
        }
    }

    /// Exact numeric `HyprlithicShaderId` matching `native/render/include/hyprlithic_render.h`.
    pub const fn render_shader_id(self) -> i32 {
        match self {
            Self::Circle => 10,
            Self::CirclePit => 11,
            Self::CircleSelect => 12,
            Self::Crt => 13,
            Self::Dissolve => 14,
            Self::Doom => 15,
            Self::Glitch => 16,
            Self::Magic => 17,
            Self::Peel => 18,
            Self::Pixelate => 19,
            Self::Ripple => 20,
            Self::Shatter => 21,
            Self::Stripes => 22,
            Self::Transition => 23,
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        let needle = name.trim();
        Self::ALL
            .into_iter()
            .find(|s| s.name().eq_ignore_ascii_case(needle))
    }

    /// Deterministic pseudo-random pick from the 13 selectable shaders.
    pub const fn pick_random(seed: u64) -> Self {
        let idx = (seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 32)
            as usize
            % Self::SELECTABLE.len();
        Self::SELECTABLE[idx]
    }
}

/// Uniform snapshot uploaded to the GLES3 transition pass.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionUniforms {
    pub shader: TransitionShader,
    pub progress: f32,
    pub time: f32,
    pub aspect_x: f32,
    pub aspect_y: f32,
    pub origin: [f32; 2],
    pub from_path: String,
    pub to_path: String,
}

/// `Easing.InOutQuad` matching `Background.qml`.
pub fn ease_in_out_quad(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        2.0 * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(2) * 0.5
    }
}

/// Drives wallpaper transitions across 1000ms without allocating per frame.
#[derive(Debug, Clone)]
pub struct TransitionDriver {
    pub active: bool,
    pub shader: TransitionShader,
    pub from_path: String,
    pub to_path: String,
    pub elapsed_ms: f32,
    pub time: f32,
    pub origin: [f32; 2],
    seed: u64,
}

impl Default for TransitionDriver {
    fn default() -> Self {
        Self {
            active: false,
            shader: TransitionShader::Magic,
            from_path: String::new(),
            to_path: String::new(),
            elapsed_ms: 0.0,
            time: 0.0,
            origin: [0.5, 0.5],
            seed: 1,
        }
    }
}

impl TransitionDriver {
    /// Starts a transition if policy permits (mirrors `onWallpaperPathChanged` guards).
    pub fn trigger(
        &mut self,
        configured_animation: &str,
        startup_lock_pending: bool,
        safety_triggered: bool,
        from_path: &str,
        to_path: &str,
    ) -> bool {
        if configured_animation.trim().is_empty()
            || startup_lock_pending
            || safety_triggered
            || from_path.is_empty()
            || to_path.is_empty()
            || from_path == to_path
        {
            return false;
        }
        let shader = if configured_animation.eq_ignore_ascii_case("random") {
            self.seed = self.seed.wrapping_add(1);
            TransitionShader::pick_random(self.seed)
        } else {
            TransitionShader::parse(configured_animation).unwrap_or(TransitionShader::Magic)
        };
        self.shader = shader;
        self.from_path = from_path.to_string();
        self.to_path = to_path.to_string();
        self.elapsed_ms = 0.0;
        self.time = 0.0;
        self.active = true;
        true
    }

    /// Advances animation by `dt_ms`; returns `true` while still animating.
    pub fn step(&mut self, dt_ms: f32) -> bool {
        if !self.active {
            return false;
        }
        self.elapsed_ms += dt_ms.max(0.0);
        self.time += FRAME_TIME_STEP * (dt_ms.max(0.0) / 16.0);
        if self.elapsed_ms >= TRANSITION_DURATION_MS {
            self.elapsed_ms = TRANSITION_DURATION_MS;
            self.active = false;
            return false;
        }
        true
    }

    pub fn progress(&self) -> f32 {
        ease_in_out_quad(self.elapsed_ms / TRANSITION_DURATION_MS)
    }

    pub fn uniforms(&self, viewport_w: f32, viewport_h: f32) -> TransitionUniforms {
        let w = viewport_w.max(1.0);
        let h = viewport_h.max(1.0);
        TransitionUniforms {
            shader: self.shader,
            progress: if self.active { self.progress() } else { 1.0 },
            time: self.time,
            aspect_x: w / h,
            aspect_y: h / w,
            origin: self.origin,
            from_path: self.from_path.clone(),
            to_path: self.to_path.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_all_14_shaders_and_uniform_layouts() {
        assert_eq!(TransitionShader::ALL.len(), 14);
        assert_eq!(TransitionShader::SELECTABLE.len(), 13);
        assert_eq!(TransitionShader::parse("magic"), Some(TransitionShader::Magic));
        assert_eq!(TransitionShader::parse("circle"), Some(TransitionShader::Circle));
        assert_eq!(
            TransitionShader::Crt.uniform_layout(),
            TransitionUniformLayout::SourcePairWithTime
        );
        assert_eq!(
            TransitionShader::Stripes.uniform_layout(),
            TransitionUniformLayout::FromToAspectXYOrigin
        );
    }

    #[test]
    fn transition_driver_guards_and_finishes_at_1000ms() {
        let mut drv = TransitionDriver::default();
        assert!(!drv.trigger("magic", true, false, "/a.png", "/b.png"));
        assert!(!drv.trigger("magic", false, true, "/a.png", "/b.png"));
        assert!(!drv.trigger("magic", false, false, "/a.png", "/a.png"));
        assert!(drv.trigger("random", false, false, "/a.png", "/b.png"));
        assert!(drv.step(500.0));
        assert!((drv.progress() - 0.5).abs() < 0.001);
        assert!(!drv.step(500.0));
        assert!(!drv.active);
        assert_eq!(drv.progress(), 1.0);
    }
}
