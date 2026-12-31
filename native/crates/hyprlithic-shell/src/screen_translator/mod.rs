//! `quickshell:screenTranslator` — Region OCR -> source/target translation card.
//!
//! Mirrors `modules/ii/screenTranslator/ScreenTranslator.qml` &
//! `ScreenTranslatorPanel.qml`:
//! - `screenTranslate` shortcut/IPC entrypoint.
//! - Freeze-frame pan & zoom (`scale` clamped `[0.1, 5.0]`, zoom about cursor).
//! - OCR text extraction -> translation popup card with copy, swap languages,
//!   and dismiss actions.
//! - Shell-free `grim` + `tesseract` argv builders.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:regionSelector";
pub const MIN_SCALE: f32 = 0.1;
pub const MAX_SCALE: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationStatus {
    Idle,
    Capturing,
    Recognizing,
    Translating,
    Ready,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScreenTranslatorAction {
    RunOcr {
        capture_argv: Vec<String>,
        ocr_argv: Vec<String>,
    },
    RequestTranslation {
        text: String,
        source_lang: String,
        target_lang: String,
    },
    CopyToClipboard {
        text: String,
    },
    Dismiss,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenTranslatorLayout {
    pub open: bool,
    pub status: TranslationStatus,
    pub scale: f32,
    pub content_x: f32,
    pub content_y: f32,
    pub source_lang: String,
    pub target_lang: String,
    pub source_text: String,
    pub translated_text: String,
    pub error_message: Option<String>,
    pub can_copy: bool,
}

#[derive(Debug, Clone)]
pub struct ScreenTranslatorState {
    pub open: bool,
    pub status: TranslationStatus,
    pub scale: f32,
    pub content_x: f32,
    pub content_y: f32,
    pub screenshot_path: String,
    pub ocr_lang: String,
    pub source_lang: String,
    pub target_lang: String,
    pub source_text: String,
    pub translated_text: String,
    pub error_message: Option<String>,
}

impl Default for ScreenTranslatorState {
    fn default() -> Self {
        Self {
            open: false,
            status: TranslationStatus::Idle,
            scale: 1.0,
            content_x: 0.0,
            content_y: 0.0,
            screenshot_path: "/tmp/hyprlithic-translate.png".to_string(),
            ocr_lang: "eng".to_string(),
            source_lang: "auto".to_string(),
            target_lang: "en".to_string(),
            source_text: String::new(),
            translated_text: String::new(),
            error_message: None,
        }
    }
}

impl ScreenTranslatorState {
    pub fn start_translate(&mut self) -> ScreenTranslatorAction {
        self.open = true;
        self.status = TranslationStatus::Capturing;
        self.scale = 1.0;
        self.content_x = 0.0;
        self.content_y = 0.0;
        self.source_text.clear();
        self.translated_text.clear();
        self.error_message = None;
        ScreenTranslatorAction::RunOcr {
            capture_argv: vec!["grim".to_string(), self.screenshot_path.clone()],
            ocr_argv: vec![
                "tesseract".to_string(),
                self.screenshot_path.clone(),
                "stdout".to_string(),
                "-l".to_string(),
                self.ocr_lang.clone(),
            ],
        }
    }

    pub fn on_ocr_complete(&mut self, text: &str) -> Option<ScreenTranslatorAction> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.status = TranslationStatus::Error;
            self.error_message = Some("No text detected in region".to_string());
            return None;
        }
        self.source_text = trimmed.to_string();
        self.status = TranslationStatus::Translating;
        self.error_message = None;
        Some(ScreenTranslatorAction::RequestTranslation {
            text: self.source_text.clone(),
            source_lang: self.source_lang.clone(),
            target_lang: self.target_lang.clone(),
        })
    }

    pub fn on_translation_complete(&mut self, translated: &str) {
        self.translated_text = translated.trim().to_string();
        self.status = TranslationStatus::Ready;
        self.error_message = None;
    }

    pub fn on_error(&mut self, message: &str) {
        self.status = TranslationStatus::Error;
        self.error_message = Some(message.to_string());
    }

    pub fn swap_languages(&mut self) -> Option<ScreenTranslatorAction> {
        std::mem::swap(&mut self.source_lang, &mut self.target_lang);
        if !self.translated_text.is_empty() {
            std::mem::swap(&mut self.source_text, &mut self.translated_text);
        }
        if self.source_text.is_empty() {
            return None;
        }
        self.status = TranslationStatus::Translating;
        Some(ScreenTranslatorAction::RequestTranslation {
            text: self.source_text.clone(),
            source_lang: self.source_lang.clone(),
            target_lang: self.target_lang.clone(),
        })
    }

    pub fn copy_translation(&self) -> Option<ScreenTranslatorAction> {
        if self.translated_text.is_empty() {
            return None;
        }
        Some(ScreenTranslatorAction::CopyToClipboard {
            text: self.translated_text.clone(),
        })
    }

    pub fn copy_source(&self) -> Option<ScreenTranslatorAction> {
        if self.source_text.is_empty() {
            return None;
        }
        Some(ScreenTranslatorAction::CopyToClipboard {
            text: self.source_text.clone(),
        })
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.content_x += dx;
        self.content_y += dy;
    }

    pub fn zoom_at(&mut self, cursor_x: f32, cursor_y: f32, delta_y: f32) {
        let factor = if delta_y > 0.0 {
            1.1
        } else if delta_y < 0.0 {
            0.9
        } else {
            return;
        };
        let old_scale = self.scale;
        let new_scale = (old_scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        if (new_scale - old_scale).abs() < f32::EPSILON {
            return;
        }
        let local_x = (cursor_x - self.content_x) / old_scale;
        let local_y = (cursor_y - self.content_y) / old_scale;
        self.scale = new_scale;
        self.content_x = cursor_x - local_x * new_scale;
        self.content_y = cursor_y - local_y * new_scale;
    }

    pub fn dismiss(&mut self) -> ScreenTranslatorAction {
        self.open = false;
        self.status = TranslationStatus::Idle;
        ScreenTranslatorAction::Dismiss
    }

    pub fn layout(&self) -> ScreenTranslatorLayout {
        ScreenTranslatorLayout {
            open: self.open,
            status: self.status,
            scale: self.scale,
            content_x: self.content_x,
            content_y: self.content_y,
            source_lang: self.source_lang.clone(),
            target_lang: self.target_lang.clone(),
            source_text: self.source_text.clone(),
            translated_text: self.translated_text.clone(),
            error_message: self.error_message.clone(),
            can_copy: !self.translated_text.is_empty(),
        }
    }
}
