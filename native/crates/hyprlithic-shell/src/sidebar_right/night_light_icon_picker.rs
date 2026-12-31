//! Hyprsunset Night Light / Eye Protection dialog and Distro Icon Picker dialog.
//!
//! Mirrors `nightLight/NightLightDialog.qml` and `iconPicker/IconPickerDialog.qml`.

pub const NIGHT_LIGHT_TEMP_MIN_K: u16 = 1200;
pub const NIGHT_LIGHT_TEMP_MAX_K: u16 = 6500;
pub const GAMMA_MIN_PERCENT: u8 = 20;
pub const GAMMA_MAX_PERCENT: u8 = 100;
pub const BRIGHTNESS_MIN: f32 = 0.05;
pub const BRIGHTNESS_MAX: f32 = 1.0;

/// Automatic night light schedule (supports overnight wrap, e.g. 20:00 -> 06:00).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoSchedule {
    pub enabled: bool,
    pub start_hour: u8,
    pub start_minute: u8,
    pub end_hour: u8,
    pub end_minute: u8,
}

impl Default for AutoSchedule {
    fn default() -> Self {
        Self {
            enabled: false,
            start_hour: 20,
            start_minute: 0,
            end_hour: 6,
            end_minute: 0,
        }
    }
}

impl AutoSchedule {
    pub fn set_start(&mut self, hour: u8, minute: u8) {
        self.start_hour = hour.min(23);
        self.start_minute = minute.min(59);
    }

    pub fn set_end(&mut self, hour: u8, minute: u8) {
        self.end_hour = hour.min(23);
        self.end_minute = minute.min(59);
    }

    pub fn is_active_at(&self, hour: u8, minute: u8) -> bool {
        if !self.enabled {
            return false;
        }
        let now = (hour.min(23) as u16) * 60 + (minute.min(59) as u16);
        let start = (self.start_hour as u16) * 60 + (self.start_minute as u16);
        let end = (self.end_hour as u16) * 60 + (self.end_minute as u16);
        if start == end {
            true
        } else if start < end {
            now >= start && now < end
        } else {
            now >= start || now < end
        }
    }

    pub fn format_window(&self) -> String {
        format!(
            "{:02}:{:02} – {:02}:{:02}",
            self.start_hour, self.start_minute, self.end_hour, self.end_minute
        )
    }
}

/// Actions emitted by the Night Light / Eye Protection dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum NightLightAction {
    SetEnabled(bool),
    SetAutoSchedule(AutoSchedule),
    SetTemperatureK(u16),
    SetGammaPercent(u8),
    SetBrightness(f32),
    SetAntiFlashbangShader(bool),
    SetAntiFlashbangBrightness(bool),
}

/// State of the Hyprsunset Night Light & Eye Protection dialog.
#[derive(Debug, Clone)]
pub struct NightLightState {
    pub enabled: bool,
    pub auto_schedule: AutoSchedule,
    pub color_temperature_k: u16,
    pub gamma_percent: u8,
    pub brightness: f32,
    pub anti_flashbang_shader: bool,
    pub anti_flashbang_brightness: bool,
}

impl Default for NightLightState {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_schedule: AutoSchedule::default(),
            color_temperature_k: 4500,
            gamma_percent: 100,
            brightness: 1.0,
            anti_flashbang_shader: false,
            anti_flashbang_brightness: false,
        }
    }
}

impl NightLightState {
    pub fn toggle_enabled(&mut self) -> NightLightAction {
        self.enabled = !self.enabled;
        NightLightAction::SetEnabled(self.enabled)
    }

    pub fn set_temperature_k(&mut self, temp_k: u16) -> NightLightAction {
        self.color_temperature_k = temp_k.clamp(NIGHT_LIGHT_TEMP_MIN_K, NIGHT_LIGHT_TEMP_MAX_K);
        NightLightAction::SetTemperatureK(self.color_temperature_k)
    }

    pub fn set_gamma_percent(&mut self, gamma: u8) -> NightLightAction {
        self.gamma_percent = gamma.clamp(GAMMA_MIN_PERCENT, GAMMA_MAX_PERCENT);
        NightLightAction::SetGammaPercent(self.gamma_percent)
    }

    pub fn set_brightness(&mut self, value: f32) -> NightLightAction {
        self.brightness = value.clamp(BRIGHTNESS_MIN, BRIGHTNESS_MAX);
        NightLightAction::SetBrightness(self.brightness)
    }

    pub fn toggle_auto_schedule(&mut self) -> NightLightAction {
        self.auto_schedule.enabled = !self.auto_schedule.enabled;
        NightLightAction::SetAutoSchedule(self.auto_schedule)
    }

    pub fn set_schedule_window(
        &mut self,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
    ) -> NightLightAction {
        self.auto_schedule.set_start(start_hour, start_minute);
        self.auto_schedule.set_end(end_hour, end_minute);
        NightLightAction::SetAutoSchedule(self.auto_schedule)
    }

    pub fn toggle_anti_flashbang_shader(&mut self) -> NightLightAction {
        self.anti_flashbang_shader = !self.anti_flashbang_shader;
        NightLightAction::SetAntiFlashbangShader(self.anti_flashbang_shader)
    }

    pub fn toggle_anti_flashbang_brightness(&mut self) -> NightLightAction {
        self.anti_flashbang_brightness = !self.anti_flashbang_brightness;
        NightLightAction::SetAntiFlashbangBrightness(self.anti_flashbang_brightness)
    }
}

/// An icon entry available in the Icon Picker grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconEntry {
    pub name: String,
    pub filename: String,
    pub category: String,
    pub tags: Vec<String>,
}

/// Actions emitted by the Icon Picker dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconPickerAction {
    SelectIcon(String),
    ResetIcon,
    SetColorize(bool),
    Close,
}

/// State of the Icon Picker dialog (`assets/icons/*.svg` grid + search).
#[derive(Debug, Clone)]
pub struct IconPickerState {
    pub icons: Vec<IconEntry>,
    pub query: String,
    pub colorize: bool,
    pub selected_icon: Option<String>,
    pub grid_cols: usize,
    pub focused_index: usize,
}

impl Default for IconPickerState {
    fn default() -> Self {
        Self {
            icons: Vec::new(),
            query: String::new(),
            colorize: true,
            selected_icon: None,
            grid_cols: 5,
            focused_index: 0,
        }
    }
}

impl IconPickerState {
    pub fn filtered_icons(&self) -> Vec<&IconEntry> {
        let q = self.query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.icons.iter().collect();
        }
        self.icons
            .iter()
            .filter(|icon| {
                icon.name.to_ascii_lowercase().contains(&q)
                    || icon.category.to_ascii_lowercase().contains(&q)
                    || icon
                        .tags
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.focused_index = 0;
    }

    pub fn move_focus_horizontal(&mut self, delta: isize) {
        let len = self.filtered_icons().len();
        if len == 0 {
            self.focused_index = 0;
            return;
        }
        let next = self.focused_index as isize + delta;
        self.focused_index = next.clamp(0, (len - 1) as isize) as usize;
    }

    pub fn move_focus_vertical(&mut self, rows: isize) {
        let cols = self.grid_cols.max(1) as isize;
        self.move_focus_horizontal(rows * cols);
    }

    pub fn confirm_focused(&mut self) -> Option<IconPickerAction> {
        let name = self.filtered_icons().get(self.focused_index)?.name.clone();
        self.selected_icon = Some(name.clone());
        Some(IconPickerAction::SelectIcon(name))
    }

    pub fn select_by_name(&mut self, name: &str) -> Option<IconPickerAction> {
        let icon = self.icons.iter().find(|i| i.name == name)?;
        self.selected_icon = Some(icon.name.clone());
        Some(IconPickerAction::SelectIcon(icon.name.clone()))
    }

    pub fn toggle_colorize(&mut self) -> IconPickerAction {
        self.colorize = !self.colorize;
        IconPickerAction::SetColorize(self.colorize)
    }

    pub fn reset(&mut self) -> IconPickerAction {
        self.selected_icon = None;
        IconPickerAction::ResetIcon
    }
}
