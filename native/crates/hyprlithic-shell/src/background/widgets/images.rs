//! Image desktop widgets: `customImage`, `imageCard`, `images` (converter), and `sticker`.

use super::CardSize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const CONVERTER_WIDTH_PX: f32 = 276.0;
pub const CONVERTER_HEIGHT_PX: f32 = 252.0;
pub const CONVERTER_RESET_MS: u64 = 3500;

const PHOTO_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "avif", "bmp", "gif", "tiff", "tif",
];
const STICKER_EXTS: &[&str] = &["png", "svg", "webp", "gif"];
const CONVERT_FMTS: &[&str] = &["png", "jpg", "webp", "avif", "bmp", "tiff", "pdf"];

fn has_extension(path: &str, allowed: &[&str]) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| allowed.iter().any(|a| ext.eq_ignore_ascii_case(a)))
}

/// `CustomImage` — square masked image (`min 80`, default `200`, default shape `Cookie4Sided`).
#[derive(Debug, Clone)]
pub struct CustomImageState {
    pub path: String,
    pub size_px: f32,
    pub shape: String,
}

impl Default for CustomImageState {
    fn default() -> Self {
        Self {
            path: String::new(),
            size_px: 200.0,
            shape: "Cookie4Sided".to_string(),
        }
    }
}

impl CustomImageState {
    pub fn set_size(&mut self, size: f32) {
        self.size_px = size.max(80.0);
    }

    pub fn accept_drop(&mut self, path: &str) -> bool {
        if has_extension(path, PHOTO_EXTS) {
            self.path = path.to_string();
            true
        } else {
            false
        }
    }
}

/// `ImageCardWidget` (`1x1`, `1x2` default, `2x2`, `2x3`, no glass/blur).
#[derive(Debug, Clone)]
pub struct ImageCardState {
    pub path: String,
    pub size: CardSize,
    pub aspect_ratio: f32,
}

impl Default for ImageCardState {
    fn default() -> Self {
        Self {
            path: String::new(),
            size: CardSize::Size1x2,
            aspect_ratio: 16.0 / 9.0,
        }
    }
}

impl ImageCardState {
    pub fn accept_drop(&mut self, path: &str) -> bool {
        if has_extension(path, PHOTO_EXTS) {
            self.path = path.to_string();
            true
        } else {
            false
        }
    }
}

/// State machine for `ImageConverterWidget` (`276x252`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConverterPhase {
    Idle,
    Hover,
    Converting,
    Done,
    Error,
}

#[derive(Debug, Clone)]
pub struct ImageConverterState {
    pub phase: ConverterPhase,
    pub target_format: String,
    pub status_message: String,
    reset_at: Option<Instant>,
}

impl Default for ImageConverterState {
    fn default() -> Self {
        Self {
            phase: ConverterPhase::Idle,
            target_format: "webp".to_string(),
            status_message: String::new(),
            reset_at: None,
        }
    }
}

impl ImageConverterState {
    pub fn set_target_format(&mut self, fmt: &str) -> bool {
        let lower = fmt.trim().to_ascii_lowercase();
        if CONVERT_FMTS.contains(&lower.as_str()) {
            self.target_format = lower;
            true
        } else {
            false
        }
    }

    /// Builds argv (no shell!) for converting `inputs` into `target_format`.
    pub fn build_command(&self, inputs: &[PathBuf]) -> Option<Vec<String>> {
        if inputs.is_empty() {
            return None;
        }
        if self.target_format == "pdf" {
            let mut argv = vec!["convert".to_string()];
            for p in inputs {
                argv.push(p.to_string_lossy().to_string());
            }
            let first = &inputs[0];
            let out = first.with_file_name(format!(
                "{}_converted.pdf",
                first.file_stem().and_then(|s| s.to_str()).unwrap_or("output")
            ));
            argv.push(out.to_string_lossy().to_string());
            Some(argv)
        } else {
            let first = &inputs[0];
            let out = first.with_file_name(format!(
                "{}_converted.{}",
                first.file_stem().and_then(|s| s.to_str()).unwrap_or("output"),
                self.target_format
            ));
            Some(vec![
                "ffmpeg".to_string(),
                "-y".to_string(),
                "-i".to_string(),
                first.to_string_lossy().to_string(),
                out.to_string_lossy().to_string(),
            ])
        }
    }

    pub fn finish(&mut self, ok: bool, msg: impl Into<String>, now: Instant) {
        self.phase = if ok {
            ConverterPhase::Done
        } else {
            ConverterPhase::Error
        };
        self.status_message = msg.into();
        self.reset_at = Some(now + Duration::from_millis(CONVERTER_RESET_MS));
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(deadline) = self.reset_at
            && now >= deadline
        {
            self.phase = ConverterPhase::Idle;
            self.status_message.clear();
            self.reset_at = None;
            return true;
        }
        false
    }
}

/// `StickerWidget` — rotatable die-cut sticker (`min 60px`, double-click resets rotation to `0`).
#[derive(Debug, Clone)]
pub struct StickerState {
    pub path: String,
    pub size_px: f32,
    pub rotation_deg: f32,
    pub outline_color: String,
    pub outline_width_px: f32,
}

impl Default for StickerState {
    fn default() -> Self {
        Self {
            path: String::new(),
            size_px: 180.0,
            rotation_deg: 0.0,
            outline_color: "#ffffff".to_string(),
            outline_width_px: 8.0,
        }
    }
}

impl StickerState {
    pub fn set_size(&mut self, size: f32) {
        self.size_px = size.max(60.0);
    }

    pub fn reset_rotation(&mut self) {
        self.rotation_deg = 0.0;
    }

    pub fn spread(&self) -> f32 {
        (self.outline_width_px / 24.0).clamp(0.0, 1.0)
    }

    pub fn accept_drop(&mut self, path: &str) -> bool {
        if has_extension(path, STICKER_EXTS) {
            self.path = path.to_string();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_drops_converter_argv_and_sticker_outline() {
        let mut custom = CustomImageState::default();
        assert!(custom.accept_drop("/tmp/photo.avif"));
        assert!(!custom.accept_drop("/tmp/video.mp4"));
        custom.set_size(20.0);
        assert_eq!(custom.size_px, 80.0);

        let mut conv = ImageConverterState::default();
        assert!(conv.set_target_format("png"));
        let argv = conv.build_command(&[PathBuf::from("/tmp/a.jpg")]).unwrap();
        assert_eq!(argv[0], "ffmpeg");
        assert_eq!(argv[4], "/tmp/a_converted.png");
        let now = Instant::now();
        conv.finish(true, "Done", now);
        assert!(conv.tick(now + Duration::from_millis(3600)));
        assert_eq!(conv.phase, ConverterPhase::Idle);

        let mut sticker = StickerState::default();
        assert!(sticker.accept_drop("/tmp/cat.svg"));
        assert!(!sticker.accept_drop("/tmp/doc.pdf"));
        sticker.rotation_deg = 22.5;
        sticker.reset_rotation();
        assert_eq!(sticker.rotation_deg, 0.0);
        assert!((sticker.spread() - (8.0 / 24.0)).abs() < 0.001);
    }
}
