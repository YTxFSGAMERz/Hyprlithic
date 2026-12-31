//! All 7 overlay widget tools matching `modules/ii/overlay/*`.
//!
//! Pure Rust `std` state machines, config/code parsers, geometry descriptors,
//! and shell-free argv builders — zero stubs.

/// 1. Crosshair tool (`overlay/crosshair/CrosshairContent.qml`).
pub const DEFAULT_CROSSHAIR_CODE: &str =
    "c;0;u;FFFFFF;h;1;o;0.5;t;1;d;0;a;1;z;2;0a;0.8;0l;6;0v;6;0g;0;0t;2;0o;3;1b;1;1a;0.35;1l;2;1v;2;1g;0;1t;2;1o;10";

pub const CROSSHAIR_COLOR_MAP: &[&str] = &[
    "#FFFFFF", // 0
    "#00FF00", // 1
    "#7FFF00", // 2
    "#DFFF00", // 3
    "#FFFF00", // 4
    "#00FFFF", // 5
    "#FF00FF", // 6
    "#FF0000", // 7
];

#[derive(Debug, Clone, PartialEq)]
pub struct CrosshairRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: String,
    pub opacity: f32,
    pub border_width: u32,
    pub border_opacity: f32,
    pub z_order: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CrosshairState {
    pub color_index: u8,
    pub color_code: String,
    pub outline: bool,
    pub outline_opacity: f32,
    pub outline_thickness: u32,
    pub center_dot: bool,
    pub center_dot_opacity: f32,
    pub center_dot_size: u32,
    pub inner_lines: bool,
    pub inner_line_opacity: f32,
    pub inner_line_length: u32,
    pub inner_line_vertical_length: u32,
    pub inner_line_unbind_axes: bool,
    pub inner_line_thickness: u32,
    pub inner_line_offset: u32,
    pub outer_lines: bool,
    pub outer_line_opacity: f32,
    pub outer_line_length: u32,
    pub outer_line_vertical_length: u32,
    pub outer_line_unbind_axes: bool,
    pub outer_line_thickness: u32,
    pub outer_line_offset: u32,
}

impl Default for CrosshairState {
    fn default() -> Self {
        let mut s = Self {
            color_index: 0,
            color_code: "#FFFFFF".to_string(),
            outline: true,
            outline_opacity: 0.5,
            outline_thickness: 1,
            center_dot: false,
            center_dot_opacity: 1.0,
            center_dot_size: 2,
            inner_lines: true,
            inner_line_opacity: 0.8,
            inner_line_length: 6,
            inner_line_vertical_length: 6,
            inner_line_unbind_axes: false,
            inner_line_thickness: 2,
            inner_line_offset: 3,
            outer_lines: true,
            outer_line_opacity: 0.35,
            outer_line_length: 2,
            outer_line_vertical_length: 2,
            outer_line_unbind_axes: false,
            outer_line_thickness: 2,
            outer_line_offset: 10,
        };
        s.apply_code(DEFAULT_CROSSHAIR_CODE);
        s
    }
}

impl CrosshairState {
    pub fn from_code(code: &str) -> Self {
        let mut s = Self::default();
        s.apply_code(code);
        s
    }

    pub fn reload_from_code(&mut self, code: &str) {
        *self = Self::default();
        self.apply_code(code);
    }

    pub fn apply_code(&mut self, code: &str) {
        let parts: Vec<&str> = code.split(';').collect();
        let mut i = 0;
        while i + 1 < parts.len() {
            let key = parts[i].trim();
            let val = parts[i + 1].trim();
            i += 2;
            match key {
                "c" => {
                    if let Ok(v) = val.parse::<u8>() {
                        self.color_index = v;
                    }
                }
                "u" => {
                    let hex: String = val.chars().take(6).collect();
                    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        self.color_code = format!("#{}", hex.to_ascii_uppercase());
                    }
                }
                "h" => self.outline = val == "1",
                "o" => {
                    if let Ok(v) = val.parse::<f32>() {
                        self.outline_opacity = v.clamp(0.0, 1.0);
                    }
                }
                "t" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.outline_thickness = v;
                    }
                }
                "d" => self.center_dot = val == "1",
                "a" => {
                    if let Ok(v) = val.parse::<f32>() {
                        self.center_dot_opacity = v.clamp(0.0, 1.0);
                    }
                }
                "z" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.center_dot_size = v;
                    }
                }
                "0a" => {
                    if let Ok(v) = val.parse::<f32>() {
                        self.inner_line_opacity = v.clamp(0.0, 1.0);
                    }
                }
                "0l" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.inner_line_length = v;
                    }
                }
                "0v" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.inner_line_vertical_length = v;
                    }
                }
                "0g" => self.inner_line_unbind_axes = val == "1",
                "0t" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.inner_line_thickness = v;
                    }
                }
                "0o" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.inner_line_offset = v;
                    }
                }
                "1b" => self.outer_lines = val == "1",
                "1a" => {
                    if let Ok(v) = val.parse::<f32>() {
                        self.outer_line_opacity = v.clamp(0.0, 1.0);
                    }
                }
                "1l" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.outer_line_length = v;
                    }
                }
                "1v" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.outer_line_vertical_length = v;
                    }
                }
                "1g" => self.outer_line_unbind_axes = val == "1",
                "1t" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.outer_line_thickness = v;
                    }
                }
                "1o" => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.outer_line_offset = v;
                    }
                }
                _ => {}
            }
        }
        if !self.inner_line_unbind_axes {
            self.inner_line_vertical_length = self.inner_line_length;
        }
        if !self.outer_line_unbind_axes {
            self.outer_line_vertical_length = self.outer_line_length;
        }
    }

    pub fn resolved_color(&self) -> &str {
        if let Some(c) = CROSSHAIR_COLOR_MAP.get(self.color_index as usize) {
            c
        } else if self.color_index == 8 {
            &self.color_code
        } else {
            "#FFFFFF"
        }
    }

    pub fn border_width(&self) -> u32 {
        if self.outline {
            self.outline_thickness
        } else {
            0
        }
    }

    pub fn implicit_size(&self) -> f32 {
        let bw = self.border_width() as f32;
        let inner_off = self.center_dot_size as f32 / 2.0 + 1.0 + self.inner_line_offset as f32;
        let outer_off = self.center_dot_size as f32 / 2.0 + 1.0 + self.outer_line_offset as f32;
        let dot_total = self.center_dot_size as f32 + bw * 2.0;
        let inner_max = self.inner_line_length.max(self.inner_line_vertical_length) as f32;
        let outer_max = self.outer_line_length.max(self.outer_line_vertical_length) as f32;
        let inner_total = (inner_off + inner_max + bw) * 2.0;
        let outer_total = (outer_off + outer_max + bw) * 2.0;
        dot_total.max(inner_total).max(outer_total) + 2.0
    }

    /// Generate draw rectangles centered in a box of `implicit_size() x implicit_size()`.
    pub fn build_rects(&self) -> Vec<CrosshairRect> {
        let size = self.implicit_size();
        let half = size / 2.0;
        let bw = self.border_width();
        let bw_f = bw as f32;
        let color = self.resolved_color().to_string();
        let mut rects = Vec::new();

        if self.center_dot {
            let w = self.center_dot_size as f32 + bw_f * 2.0;
            rects.push(CrosshairRect {
                x: half - w / 2.0,
                y: half - w / 2.0,
                width: w,
                height: w,
                color: color.clone(),
                opacity: self.center_dot_opacity,
                border_width: bw,
                border_opacity: self.outline_opacity,
                z_order: 4,
            });
        }

        if self.inner_lines {
            let off = self.center_dot_size as f32 / 2.0 + 1.0 + self.inner_line_offset as f32;
            push_crosshair_arms(
                &mut rects,
                half,
                off,
                self.inner_line_length,
                self.inner_line_vertical_length,
                self.inner_line_thickness,
                bw,
                &color,
                self.inner_line_opacity,
                self.outline_opacity,
                0,
            );
        }

        if self.outer_lines {
            let off = self.center_dot_size as f32 / 2.0 + 1.0 + self.outer_line_offset as f32;
            push_crosshair_arms(
                &mut rects,
                half,
                off,
                self.outer_line_length,
                self.outer_line_vertical_length,
                self.outer_line_thickness,
                bw,
                &color,
                self.outer_line_opacity,
                self.outline_opacity,
                2,
            );
        }

        rects
    }
}

#[allow(clippy::too_many_arguments)]
fn push_crosshair_arms(
    out: &mut Vec<CrosshairRect>,
    half: f32,
    offset: f32,
    horiz_len: u32,
    vert_len: u32,
    thickness: u32,
    bw: u32,
    color: &str,
    opacity: f32,
    border_opacity: f32,
    base_z: u8,
) {
    let bw_f = bw as f32;
    let thick_f = thickness as f32 + bw_f * 2.0;
    let odd = thickness % 2 == 1;

    if horiz_len > 0 {
        let len_f = horiz_len as f32 + bw_f * 2.0;
        out.push(CrosshairRect {
            x: half + offset - bw_f,
            y: half - thick_f / 2.0,
            width: len_f,
            height: thick_f,
            color: color.to_string(),
            opacity,
            border_width: bw,
            border_opacity,
            z_order: base_z,
        });
        let corr = if odd { 1.0 } else { 0.0 };
        out.push(CrosshairRect {
            x: half - offset - horiz_len as f32 - bw_f - corr,
            y: half - thick_f / 2.0,
            width: len_f,
            height: thick_f,
            color: color.to_string(),
            opacity,
            border_width: bw,
            border_opacity,
            z_order: base_z,
        });
    }

    if vert_len > 0 {
        let len_f = vert_len as f32 + bw_f * 2.0;
        out.push(CrosshairRect {
            x: half - thick_f / 2.0,
            y: half + offset - bw_f,
            width: thick_f,
            height: len_f,
            color: color.to_string(),
            opacity,
            border_width: bw,
            border_opacity,
            z_order: base_z + 1,
        });
        let corr = if odd { 1.0 } else { 0.0 };
        out.push(CrosshairRect {
            x: half - thick_f / 2.0,
            y: half - offset - vert_len as f32 - bw_f - corr,
            width: thick_f,
            height: len_f,
            color: color.to_string(),
            opacity,
            border_width: bw,
            border_opacity,
            z_order: base_z + 1,
        });
    }
}

/// 2. FPS Limiter tool (`overlay/fpsLimiter/FpsLimiterContent.qml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpsLimiterStatus {
    Normal,
    Success,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FpsLimiterState {
    pub input: String,
    pub active_limit: Option<u32>,
    pub status: FpsLimiterStatus,
    pub mangohud_config_path: String,
}

impl Default for FpsLimiterState {
    fn default() -> Self {
        Self {
            input: String::new(),
            active_limit: None,
            status: FpsLimiterStatus::Normal,
            mangohud_config_path: "~/.config/MangoHud/MangoHud.conf".to_string(),
        }
    }
}

impl FpsLimiterState {
    pub fn set_input(&mut self, text: &str) {
        self.input = text.to_string();
    }

    pub fn apply(&mut self) -> Result<(u32, Vec<String>), &'static str> {
        let trimmed = self.input.trim();
        let value = match trimmed.parse::<u32>() {
            Ok(v) => v,
            Err(_) => {
                self.status = FpsLimiterStatus::Error;
                self.input.clear();
                return Err("Enter a valid number");
            }
        };
        self.active_limit = Some(value);
        self.status = FpsLimiterStatus::Success;
        self.input.clear();
        Ok((value, Self::reload_mangohud_argv()))
    }

    pub fn reset_status(&mut self) {
        self.status = FpsLimiterStatus::Normal;
    }

    pub fn icon_name(&self) -> &'static str {
        match self.status {
            FpsLimiterStatus::Error => "close",
            FpsLimiterStatus::Success => "check",
            FpsLimiterStatus::Normal => "save",
        }
    }

    pub fn placeholder(&self) -> &'static str {
        match self.status {
            FpsLimiterStatus::Error => "Enter a valid number",
            _ => "Set FPS limit",
        }
    }

    pub fn update_mangohud_config(existing: &str, fps_limit: u32) -> String {
        let mut found = false;
        let mut lines: Vec<String> = existing
            .lines()
            .map(|line| {
                if line.starts_with("fps_limit=") {
                    found = true;
                    format!("fps_limit={fps_limit}")
                } else {
                    line.to_string()
                }
            })
            .collect();
        if !found {
            lines.push(format!("fps_limit={fps_limit}"));
        }
        let mut out = lines.join("\n");
        out.push('\n');
        out
    }

    pub fn reload_mangohud_argv() -> Vec<String> {
        vec![
            "pkill".to_string(),
            "-SIGUSR2".to_string(),
            "mangohud".to_string(),
        ]
    }
}

/// 3. Floating Image tool (`overlay/floatingImage/FloatingImage.qml`).
#[derive(Debug, Clone, PartialEq)]
pub struct FloatingImageState {
    pub image_source: String,
    pub scale_factor: f32,
    pub image_width: u32,
    pub image_height: u32,
}

impl Default for FloatingImageState {
    fn default() -> Self {
        Self {
            image_source: String::new(),
            scale_factor: 1.0,
            image_width: 0,
            image_height: 0,
        }
    }
}

impl FloatingImageState {
    pub const MIN_SCALE: f32 = 0.1;
    pub const MAX_SCALE: f32 = 5.0;

    pub fn set_source(&mut self, source: &str) {
        self.image_source = source.to_string();
    }

    pub fn set_loaded_dimensions(&mut self, width: u32, height: u32) {
        self.image_width = width;
        self.image_height = height;
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale_factor = scale.clamp(Self::MIN_SCALE, Self::MAX_SCALE);
    }

    pub fn wheel_zoom(&mut self, delta_y: f32) {
        if delta_y > 0.0 {
            self.set_scale(((self.scale_factor + 0.1) * 10.0).round() / 10.0);
        } else if delta_y < 0.0 {
            self.set_scale(((self.scale_factor - 0.1) * 10.0).round() / 10.0);
        }
    }

    pub fn scaled_size(&self) -> (f32, f32) {
        (
            self.image_width as f32 * self.scale_factor,
            self.image_height as f32 * self.scale_factor,
        )
    }
}

/// 4. Notes tool (`overlay/notes/NotesContent.qml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyListEntry {
    pub content: String,
    pub start: usize,
    pub end: usize,
    pub line_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesState {
    pub content: String,
    pub dirty: bool,
    pub saving: bool,
    pub cursor_pos: usize,
    pub selection_anchor: usize,
    pub just_copied_line: Option<usize>,
}

impl Default for NotesState {
    fn default() -> Self {
        Self {
            content: String::new(),
            dirty: false,
            saving: false,
            cursor_pos: 0,
            selection_anchor: 0,
            just_copied_line: None,
        }
    }
}

impl NotesState {
    pub fn set_content(&mut self, text: &str) {
        self.content = text.to_string();
        self.dirty = true;
        self.saving = true;
        let max = self.content.len();
        self.cursor_pos = self.cursor_pos.min(max);
        self.selection_anchor = self.selection_anchor.min(max);
    }

    pub fn load_content(&mut self, text: &str) {
        self.content = text.to_string();
        self.dirty = false;
        self.saving = false;
        let max = self.content.len();
        self.cursor_pos = self.cursor_pos.min(max);
        self.selection_anchor = self.selection_anchor.min(max);
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
        self.saving = false;
    }

    pub fn status_label(&self) -> &'static str {
        if self.saving || self.dirty {
            "Saving..."
        } else {
            "Saved"
        }
    }

    pub fn set_selection(&mut self, anchor: usize, cursor: usize) {
        let len = self.content.len();
        self.selection_anchor = anchor.min(len);
        self.cursor_pos = cursor.min(len);
    }

    pub fn copy_list_entries(&self) -> Vec<CopyListEntry> {
        let range_start = self.cursor_pos.min(self.selection_anchor);
        let range_end = self.cursor_pos.max(self.selection_anchor);
        let mut entries = Vec::new();
        let mut offset = 0usize;

        for (line_index, raw_line) in self.content.split('\n').enumerate() {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let start = offset;
            let end = start + line.len();
            offset += raw_line.len() + 1;

            let trimmed_start = line.trim_start();
            if let Some(after_dash) = trimmed_start.strip_prefix('-') {
                let first_is_ws = after_dash.chars().next().is_some_and(|c| c.is_whitespace());
                if first_is_ws {
                    let body = after_dash.trim();
                    if !body.is_empty() {
                        let intersects = range_end > start && range_start <= end;
                        if !intersects {
                            entries.push(CopyListEntry {
                                content: body.to_string(),
                                start,
                                end,
                                line_index,
                            });
                        }
                    }
                }
            }
        }
        entries
    }

    pub fn copy_entry(&mut self, line_index: usize) -> Option<String> {
        let entry = self
            .copy_list_entries()
            .into_iter()
            .find(|e| e.line_index == line_index)?;
        self.just_copied_line = Some(line_index);
        Some(entry.content)
    }

    pub fn clear_copied_feedback(&mut self) {
        self.just_copied_line = None;
    }
}

/// 5. Recorder tool (`overlay/recorder/Recorder.qml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderCommand {
    ScreenshotRegion,
    ScreenshotFullscreen,
    RecordRegion,
    RecordScreen,
    OpenRecordingsFolder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecorderState {
    pub save_path: String,
    pub record_script_path: String,
    pub recording: bool,
}

impl Default for RecorderState {
    fn default() -> Self {
        Self {
            save_path: "~/Videos/Recordings".to_string(),
            record_script_path: "record.sh".to_string(),
            recording: false,
        }
    }
}

impl RecorderState {
    pub fn build_command_argv(&self, cmd: RecorderCommand) -> Vec<String> {
        match cmd {
            RecorderCommand::ScreenshotRegion => vec![
                "hyprlithic-ipc".to_string(),
                "region".to_string(),
                "screenshot".to_string(),
            ],
            RecorderCommand::ScreenshotFullscreen => {
                vec!["grim".to_string(), "-".to_string()]
            }
            RecorderCommand::RecordRegion => vec![
                "hyprlithic-ipc".to_string(),
                "region".to_string(),
                "recordWithSound".to_string(),
            ],
            RecorderCommand::RecordScreen => vec![
                self.record_script_path.clone(),
                "--fullscreen".to_string(),
                "--sound".to_string(),
            ],
            RecorderCommand::OpenRecordingsFolder => {
                vec!["xdg-open".to_string(), self.save_path.clone()]
            }
        }
    }
}

/// 6. Resources tool (`overlay/resources/Resources.qml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceTab {
    Cpu,
    Ram,
    Swap,
    Igpu,
    Dgpu,
    Battery,
    Network,
}

impl ResourceTab {
    pub const ALL: [ResourceTab; 7] = [
        ResourceTab::Cpu,
        ResourceTab::Ram,
        ResourceTab::Swap,
        ResourceTab::Igpu,
        ResourceTab::Dgpu,
        ResourceTab::Battery,
        ResourceTab::Network,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(ResourceTab::Cpu)
    }

    pub fn label(self) -> &'static str {
        match self {
            ResourceTab::Cpu => "CPU",
            ResourceTab::Ram => "RAM",
            ResourceTab::Swap => "Swap",
            ResourceTab::Igpu => "iGPU",
            ResourceTab::Dgpu => "dGPU",
            ResourceTab::Battery => "Battery",
            ResourceTab::Network => "Network",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            ResourceTab::Cpu => "planner_review",
            ResourceTab::Ram => "memory",
            ResourceTab::Swap => "swap_horiz",
            ResourceTab::Igpu => "developer_board",
            ResourceTab::Dgpu => "videogame_asset",
            ResourceTab::Battery => "battery_full",
            ResourceTab::Network => "speed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResourceSeries {
    pub tab: ResourceTab,
    pub history: Vec<f32>,
    pub max_available: String,
    pub value_text: Option<String>,
    pub suspended: bool,
}

impl ResourceSeries {
    pub fn new(tab: ResourceTab, max_available: &str) -> Self {
        Self {
            tab,
            history: Vec::new(),
            max_available: max_available.to_string(),
            value_text: None,
            suspended: false,
        }
    }

    pub fn push_sample(&mut self, value: f32, max_len: usize) {
        self.history.push(value.clamp(0.0, 1.0));
        if self.history.len() > max_len {
            let drain = self.history.len() - max_len;
            self.history.drain(0..drain);
        }
    }

    pub fn latest_text(&self) -> String {
        if let Some(ref text) = self.value_text {
            return text.clone();
        }
        let pct = self.history.last().copied().unwrap_or(0.0) * 100.0;
        format!("{pct:.1}%")
    }

    pub fn max_label(&self) -> String {
        if self.suspended && self.tab == ResourceTab::Dgpu {
            "Sleeping".to_string()
        } else {
            format!("of {}", self.max_available)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResourcesToolState {
    pub active_tab: ResourceTab,
    pub history_length: usize,
    pub series: [ResourceSeries; 7],
}

impl Default for ResourcesToolState {
    fn default() -> Self {
        Self {
            active_tab: ResourceTab::Cpu,
            history_length: 60,
            series: [
                ResourceSeries::new(ResourceTab::Cpu, "100%"),
                ResourceSeries::new(ResourceTab::Ram, "16 GiB"),
                ResourceSeries::new(ResourceTab::Swap, "8 GiB"),
                ResourceSeries::new(ResourceTab::Igpu, "100%"),
                ResourceSeries::new(ResourceTab::Dgpu, "100%"),
                ResourceSeries::new(ResourceTab::Battery, "100%"),
                ResourceSeries::new(ResourceTab::Network, "1 Gbps"),
            ],
        }
    }
}

impl ResourcesToolState {
    pub fn select_tab(&mut self, tab: ResourceTab) {
        self.active_tab = tab;
    }

    pub fn push_sample(&mut self, tab: ResourceTab, value: f32) {
        self.series[tab.index()].push_sample(value, self.history_length);
    }

    pub fn active_series(&self) -> &ResourceSeries {
        &self.series[self.active_tab.index()]
    }

    pub fn format_speed(bytes_per_sec: f64) -> String {
        if bytes_per_sec >= 1_000_000_000.0 {
            format!("{:.1} GB/s", bytes_per_sec / 1_000_000_000.0)
        } else if bytes_per_sec >= 1_000_000.0 {
            format!("{:.1} MB/s", bytes_per_sec / 1_000_000.0)
        } else if bytes_per_sec >= 1_000.0 {
            format!("{:.1} KB/s", bytes_per_sec / 1_000.0)
        } else {
            format!("{bytes_per_sec:.0} B/s")
        }
    }
}

/// 7. Volume Mixer tool (`overlay/volumeMixer/VolumeMixer.qml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeMixerTab {
    Output = 0,
    Input = 1,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioChannel {
    pub id: u32,
    pub name: String,
    pub app_name: String,
    pub is_sink: bool,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VolumeMixerState {
    pub active_tab: VolumeMixerTab,
    pub channels: Vec<AudioChannel>,
}

impl Default for VolumeMixerState {
    fn default() -> Self {
        Self {
            active_tab: VolumeMixerTab::Output,
            channels: Vec::new(),
        }
    }
}

impl VolumeMixerState {
    pub fn set_tab(&mut self, tab: VolumeMixerTab) {
        self.active_tab = tab;
    }

    pub fn visible_channels(&self) -> Vec<&AudioChannel> {
        let want_sink = self.active_tab == VolumeMixerTab::Output;
        self.channels
            .iter()
            .filter(|c| c.is_sink == want_sink)
            .collect()
    }

    pub fn set_volume(&mut self, id: u32, volume: f32) -> Option<f32> {
        let ch = self.channels.iter_mut().find(|c| c.id == id)?;
        ch.volume = volume.clamp(0.0, 1.5);
        Some(ch.volume)
    }

    pub fn toggle_mute(&mut self, id: u32) -> Option<bool> {
        let ch = self.channels.iter_mut().find(|c| c.id == id)?;
        ch.muted = !ch.muted;
        Some(ch.muted)
    }

    pub fn set_volume_argv(id: u32, volume: f32) -> Vec<String> {
        let clamped = volume.clamp(0.0, 1.5);
        vec![
            "wpctl".to_string(),
            "set-volume".to_string(),
            id.to_string(),
            format!("{clamped:.2}"),
        ]
    }

    pub fn toggle_mute_argv(id: u32) -> Vec<String> {
        vec![
            "wpctl".to_string(),
            "set-mute".to_string(),
            id.to_string(),
            "toggle".to_string(),
        ]
    }
}
