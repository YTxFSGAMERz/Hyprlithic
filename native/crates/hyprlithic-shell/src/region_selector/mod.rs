//! `quickshell:regionSelector` — Interactive screen region capture & recording.
//!
//! Mirrors `modules/ii/regionSelector/RegionSelector.qml` & `OptionsToolbar.qml`:
//! - Entrypoints: `regionScreenshot`, `regionSearch` (Google Lens), `regionOcr`,
//!   `regionQr`, `regionRecord`, `regionRecordWithSound`.
//! - Drag rectangle selection (normalizes any drag direction).
//! - Window & output snap target hit-testing.
//! - Confirm / cancel producing shell-free argv for `grim`, `slurp`, `tesseract`,
//!   and `wf-recorder`.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:regionSelector";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnipAction {
    Copy,
    Edit,
    Search,
    CharRecognition,
    QrCode,
    Record,
    RecordWithSound,
}

impl SnipAction {
    pub fn is_recording(self) -> bool {
        matches!(self, Self::Record | Self::RecordWithSound)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copy to clipboard",
            Self::Edit => "Annotate",
            Self::Search => "Search with Google Lens",
            Self::CharRecognition => "Recognize text",
            Self::QrCode => "Scan QR code",
            Self::Record => "Record region",
            Self::RecordWithSound => "Record region with sound",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    RectCorners,
    ScreenTarget,
    Circle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RegionRect {
    pub fn from_points(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        let min_x = x1.min(x2);
        let min_y = y1.min(y2);
        Self {
            x: min_x,
            y: min_y,
            width: (x2 - x1).abs(),
            height: (y2 - y1).abs(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width < 1.0 || self.height < 1.0
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }

    /// Formats geometry as `grim -g` / `slurp` string: `"X,Y WxH"`.
    pub fn to_slurp_geometry(&self) -> String {
        format!(
            "{},{} {}x{}",
            self.x.round() as i32,
            self.y.round() as i32,
            self.width.round().max(1.0) as u32,
            self.height.round().max(1.0) as u32
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SnapTarget {
    pub label: String,
    pub is_output: bool,
    pub rect: RegionRect,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RegionSelectorAction {
    RunPipeline { steps: Vec<Vec<String>> },
    OpenGoogleLens { image_path: String },
    Cancel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionSelectorLayout {
    pub open: bool,
    pub action: SnipAction,
    pub mode: SelectionMode,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub selection: Option<RegionRect>,
    pub snapped_target: Option<SnapTarget>,
    pub recording: bool,
    pub system_audio: bool,
    pub microphone: bool,
}

/// Shell-free argv builders for `grim`, `slurp`, `tesseract`, `wf-recorder`.
pub fn grim_argv(rect: Option<RegionRect>, output_path: &str) -> Vec<String> {
    let mut argv = vec!["grim".to_string()];
    if let Some(r) = rect {
        argv.push("-g".to_string());
        argv.push(r.to_slurp_geometry());
    }
    argv.push(output_path.to_string());
    argv
}

pub fn slurp_argv(format: Option<&str>) -> Vec<String> {
    let mut argv = vec!["slurp".to_string()];
    if let Some(fmt) = format {
        argv.push("-f".to_string());
        argv.push(fmt.to_string());
    }
    argv
}

pub fn tesseract_argv(image_path: &str, lang: &str) -> Vec<String> {
    vec![
        "tesseract".to_string(),
        image_path.to_string(),
        "stdout".to_string(),
        "-l".to_string(),
        lang.to_string(),
    ]
}

pub fn wf_recorder_argv(
    rect: Option<RegionRect>,
    output_path: &str,
    system_audio: bool,
    microphone: bool,
) -> Vec<String> {
    let mut argv = vec!["wf-recorder".to_string()];
    if let Some(r) = rect {
        argv.push("-g".to_string());
        argv.push(r.to_slurp_geometry());
    }
    if system_audio || microphone {
        argv.push("--audio".to_string());
    }
    argv.push("-f".to_string());
    argv.push(output_path.to_string());
    argv
}

pub fn wl_copy_argv(mime: &str) -> Vec<String> {
    vec![
        "wl-copy".to_string(),
        "--type".to_string(),
        mime.to_string(),
    ]
}

#[derive(Debug, Clone)]
pub struct RegionSelectorState {
    pub open: bool,
    pub action: SnipAction,
    pub mode: SelectionMode,
    pub use_circle_for_search: bool,
    pub system_audio: bool,
    pub microphone: bool,
    pub ocr_lang: String,
    pub temp_image_path: String,
    pub save_video_path: String,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub drag_start: Option<(f32, f32)>,
    pub selection: Option<RegionRect>,
    pub snap_targets: Vec<SnapTarget>,
    pub hovered_target: Option<SnapTarget>,
}

impl Default for RegionSelectorState {
    fn default() -> Self {
        Self {
            open: false,
            action: SnipAction::Copy,
            mode: SelectionMode::RectCorners,
            use_circle_for_search: false,
            system_audio: false,
            microphone: false,
            ocr_lang: "eng".to_string(),
            temp_image_path: "/tmp/hyprlithic-region.png".to_string(),
            save_video_path: "/tmp/hyprlithic-recording.mp4".to_string(),
            cursor_x: 0.0,
            cursor_y: 0.0,
            drag_start: None,
            selection: None,
            snap_targets: Vec::new(),
            hovered_target: None,
        }
    }
}

impl RegionSelectorState {
    pub fn region_screenshot(&mut self) {
        self.open_with(SnipAction::Copy, SelectionMode::RectCorners);
    }

    pub fn region_search(&mut self) {
        let mode = if self.use_circle_for_search {
            SelectionMode::Circle
        } else {
            SelectionMode::RectCorners
        };
        self.open_with(SnipAction::Search, mode);
    }

    pub fn region_ocr(&mut self) {
        self.open_with(SnipAction::CharRecognition, SelectionMode::RectCorners);
    }

    pub fn region_qr(&mut self) {
        self.open_with(SnipAction::QrCode, SelectionMode::RectCorners);
    }

    pub fn region_record(&mut self) {
        self.open_with(SnipAction::Record, SelectionMode::RectCorners);
    }

    pub fn region_record_with_sound(&mut self) {
        self.system_audio = true;
        self.open_with(SnipAction::RecordWithSound, SelectionMode::RectCorners);
    }

    fn open_with(&mut self, action: SnipAction, mode: SelectionMode) {
        self.open = true;
        self.action = action;
        self.mode = mode;
        self.drag_start = None;
        self.selection = None;
    }

    pub fn set_action(&mut self, action: SnipAction) {
        self.action = action;
        if action.is_recording() && self.mode == SelectionMode::Circle {
            self.mode = SelectionMode::RectCorners;
        }
    }

    pub fn set_mode(&mut self, mode: SelectionMode) {
        if self.action.is_recording() && mode == SelectionMode::Circle {
            return;
        }
        self.mode = mode;
    }

    pub fn set_snap_targets(&mut self, targets: Vec<SnapTarget>) {
        self.snap_targets = targets;
        self.update_hovered_target();
    }

    pub fn begin_drag(&mut self, x: f32, y: f32) {
        self.cursor_x = x;
        self.cursor_y = y;
        self.drag_start = Some((x, y));
        self.selection = None;
    }

    pub fn update_pointer(&mut self, x: f32, y: f32) {
        self.cursor_x = x;
        self.cursor_y = y;
        if let Some((sx, sy)) = self.drag_start {
            self.selection = Some(RegionRect::from_points(sx, sy, x, y));
        } else {
            self.update_hovered_target();
        }
    }

    pub fn end_drag(&mut self, x: f32, y: f32) {
        self.cursor_x = x;
        self.cursor_y = y;
        if let Some((sx, sy)) = self.drag_start.take() {
            let rect = RegionRect::from_points(sx, sy, x, y);
            if rect.is_empty() {
                self.update_hovered_target();
                self.selection = self.hovered_target.as_ref().map(|t| t.rect);
            } else {
                self.selection = Some(rect);
            }
        }
    }

    fn update_hovered_target(&mut self) {
        // Prefer smaller (window) targets over full outputs when overlapping.
        self.hovered_target = self
            .snap_targets
            .iter()
            .filter(|t| t.rect.contains(self.cursor_x, self.cursor_y))
            .min_by(|a, b| {
                let area_a = a.rect.width * a.rect.height;
                let area_b = b.rect.width * b.rect.height;
                a.is_output
                    .cmp(&b.is_output)
                    .then_with(|| area_a.total_cmp(&area_b))
            })
            .cloned();
    }

    pub fn cancel(&mut self) -> RegionSelectorAction {
        self.open = false;
        self.drag_start = None;
        self.selection = None;
        RegionSelectorAction::Cancel
    }

    pub fn confirm(&mut self) -> RegionSelectorAction {
        let rect = self
            .selection
            .or_else(|| self.hovered_target.as_ref().map(|t| t.rect));
        self.open = false;
        self.drag_start = None;
        let Some(rect) = rect.filter(|r| !r.is_empty()) else {
            return RegionSelectorAction::Cancel;
        };

        match self.action {
            SnipAction::Copy => RegionSelectorAction::RunPipeline {
                steps: vec![grim_argv(Some(rect), "-"), wl_copy_argv("image/png")],
            },
            SnipAction::Edit => RegionSelectorAction::RunPipeline {
                steps: vec![
                    grim_argv(Some(rect), &self.temp_image_path),
                    vec!["swappy".to_string(), "-f".to_string(), self.temp_image_path.clone()],
                ],
            },
            SnipAction::Search => RegionSelectorAction::OpenGoogleLens {
                image_path: self.temp_image_path.clone(),
            },
            SnipAction::CharRecognition => RegionSelectorAction::RunPipeline {
                steps: vec![
                    grim_argv(Some(rect), &self.temp_image_path),
                    tesseract_argv(&self.temp_image_path, &self.ocr_lang),
                    wl_copy_argv("text/plain"),
                ],
            },
            SnipAction::QrCode => RegionSelectorAction::RunPipeline {
                steps: vec![
                    grim_argv(Some(rect), &self.temp_image_path),
                    vec![
                        "zbarimg".to_string(),
                        "-q".to_string(),
                        "--raw".to_string(),
                        self.temp_image_path.clone(),
                    ],
                    wl_copy_argv("text/plain"),
                ],
            },
            SnipAction::Record | SnipAction::RecordWithSound => RegionSelectorAction::RunPipeline {
                steps: vec![wf_recorder_argv(
                    Some(rect),
                    &self.save_video_path,
                    self.system_audio || self.action == SnipAction::RecordWithSound,
                    self.microphone,
                )],
            },
        }
    }

    pub fn layout(&self) -> RegionSelectorLayout {
        RegionSelectorLayout {
            open: self.open,
            action: self.action,
            mode: self.mode,
            cursor_x: self.cursor_x,
            cursor_y: self.cursor_y,
            selection: self.selection,
            snapped_target: self.hovered_target.clone(),
            recording: self.action.is_recording(),
            system_audio: self.system_audio,
            microphone: self.microphone,
        }
    }
}
