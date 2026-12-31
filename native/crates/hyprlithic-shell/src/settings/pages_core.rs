//! Core settings pages: `QuickConfig`, `GeneralConfig`, `InterfaceConfig`,
//! `Profile`, and `About` (including `DotsUpdater` status/check/update hooks).

use super::{ConfigValue, DrawNode, SettingsAction, SettingsStyle};
use super::pages_desktop::BarPosition;

/// `DotsUpdater` lifecycle state mirroring `services/DotsUpdater.qml` + `Updates`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DotsUpdateStatus {
    Idle,
    Checking,
    UpToDate,
    UpdatesAvailable { count: u32 },
    UpdatingDots,
    UpdatingSystem,
    Error(String),
}

impl DotsUpdateStatus {
    pub fn display_text(&self) -> String {
        match self {
            Self::Idle => "Check for updates".to_string(),
            Self::Checking => "Checking...".to_string(),
            Self::UpToDate => "Up to date".to_string(),
            Self::UpdatesAvailable { count } => format!("{count} updates available"),
            Self::UpdatingDots => "Updating Hyprlithic dots...".to_string(),
            Self::UpdatingSystem => "Running system update...".to_string(),
            Self::Error(msg) => format!("Error: {msg}"),
        }
    }
}

/// System info snapshot shown in `About.qml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfoSnapshot {
    pub distro_name: String,
    pub kernel_version: String,
    pub cpu: String,
    pub gpu: String,
    pub memory: String,
    pub disk: String,
    pub shell: String,
    pub packages: String,
    pub uptime: String,
}

impl Default for SystemInfoSnapshot {
    fn default() -> Self {
        Self {
            distro_name: "Linux".to_string(),
            kernel_version: String::new(),
            cpu: String::new(),
            gpu: String::new(),
            memory: String::new(),
            disk: String::new(),
            shell: String::new(),
            packages: String::new(),
            uptime: String::new(),
        }
    }
}

/// `QuickConfig.qml` state.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickConfigState {
    pub wallpaper_path: String,
    pub thumbnail_path: String,
    pub palette_type: String,
    pub fake_screen_rounding: u8,
    pub bar_position: BarPosition,
    pub bar_corner_style: u8,
    pub bar_borderless: String,
    pub settings_style: SettingsStyle,
}

impl Default for QuickConfigState {
    fn default() -> Self {
        Self {
            wallpaper_path: String::new(),
            thumbnail_path: String::new(),
            palette_type: "scheme-tonal-spot".to_string(),
            fake_screen_rounding: 2,
            bar_position: BarPosition::Top,
            bar_corner_style: 0,
            bar_borderless: "pills".to_string(),
            settings_style: SettingsStyle::Default,
        }
    }
}

/// `GeneralConfig.qml` state.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneralConfigState {
    pub time_format: String,
    pub second_precision: bool,
    pub show_date: bool,
    pub pomodoro_focus_min: i64,
    pub pomodoro_break_min: i64,
    pub pomodoro_long_break_min: i64,
    pub pomodoro_cycles_before_long: i64,
    pub night_light_auto: bool,
    pub night_light_temp_k: i64,
    pub anti_flashbang: bool,
    pub faster_touchpad_scroll: bool,
    pub touchpad_sensitivity_pct: i64,
    pub dead_pixel_workaround: bool,
    pub battery_low: i64,
    pub battery_critical: i64,
    pub battery_full: i64,
    pub battery_auto_suspend: bool,
    pub audio_protection_enable: bool,
    pub audio_max_allowed: i64,
    pub audio_max_allowed_increase: i64,
    pub sounds_battery: bool,
    pub sounds_pomodoro: bool,
    pub language_ui: String,
    pub work_safety_clipboard: bool,
    pub work_safety_wallpaper: bool,
}

impl Default for GeneralConfigState {
    fn default() -> Self {
        Self {
            time_format: "hh:mm".to_string(),
            second_precision: false,
            show_date: true,
            pomodoro_focus_min: 25,
            pomodoro_break_min: 5,
            pomodoro_long_break_min: 15,
            pomodoro_cycles_before_long: 4,
            night_light_auto: false,
            night_light_temp_k: 4000,
            anti_flashbang: false,
            faster_touchpad_scroll: false,
            touchpad_sensitivity_pct: 100,
            dead_pixel_workaround: false,
            battery_low: 20,
            battery_critical: 5,
            battery_full: 100,
            battery_auto_suspend: false,
            audio_protection_enable: false,
            audio_max_allowed: 100,
            audio_max_allowed_increase: 10,
            sounds_battery: true,
            sounds_pomodoro: true,
            language_ui: "auto".to_string(),
            work_safety_clipboard: false,
            work_safety_wallpaper: false,
        }
    }
}

/// `InterfaceConfig.qml` state.
#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceConfigState {
    pub theme_mode: String,
    pub smart_theme: bool,
    pub extra_background_tint: bool,
    pub transparency_enable: bool,
    pub transparency_auto: bool,
    pub background_transparency: f32,
    pub content_transparency: f32,
    pub wallpaper_theming_apps: bool,
    pub wallpaper_theming_qt: bool,
    pub wallpaper_theming_terminal: bool,
    pub settings_style: SettingsStyle,
    pub settings_border_size: i64,
    pub settings_border_color: String,
    pub sidebar_media_enable: bool,
    pub sidebar_media_art_colors: bool,
    pub sidebar_quick_toggles_style: String,
    pub sidebar_quick_toggles_columns: i64,
    pub sidebar_quick_sliders_enable: bool,
    pub hot_corners_enable: bool,
    pub overview_enable: bool,
    pub overview_style: String,
    pub overview_rows: i64,
    pub overview_columns: i64,
    pub overview_scale_pct: i64,
    pub dock_enable: bool,
    pub dock_height: i64,
    pub dock_magnify: bool,
    pub dock_hover_to_reveal: bool,
    pub dock_pinned_on_startup: bool,
    pub dock_monochrome_icons: bool,
    pub lock_use_hyprlock: bool,
    pub lock_blur_enable: bool,
    pub lock_center_clock: bool,
    pub lock_require_password_power: bool,
    pub show_shell_titlebar: bool,
    pub center_shell_title: bool,
}

impl Default for InterfaceConfigState {
    fn default() -> Self {
        Self {
            theme_mode: "smart".to_string(),
            smart_theme: true,
            extra_background_tint: true,
            transparency_enable: true,
            transparency_auto: false,
            background_transparency: 0.11,
            content_transparency: 0.57,
            wallpaper_theming_apps: true,
            wallpaper_theming_qt: true,
            wallpaper_theming_terminal: true,
            settings_style: SettingsStyle::Default,
            settings_border_size: 1,
            settings_border_color: "outlineVariant".to_string(),
            sidebar_media_enable: true,
            sidebar_media_art_colors: false,
            sidebar_quick_toggles_style: "android".to_string(),
            sidebar_quick_toggles_columns: 4,
            sidebar_quick_sliders_enable: true,
            hot_corners_enable: true,
            overview_enable: true,
            overview_style: "default".to_string(),
            overview_rows: 2,
            overview_columns: 5,
            overview_scale_pct: 18,
            dock_enable: true,
            dock_height: 52,
            dock_magnify: true,
            dock_hover_to_reveal: true,
            dock_pinned_on_startup: false,
            dock_monochrome_icons: false,
            lock_use_hyprlock: false,
            lock_blur_enable: true,
            lock_center_clock: true,
            lock_require_password_power: true,
            show_shell_titlebar: true,
            center_shell_title: false,
        }
    }
}

/// Active tab inside `Profile.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfilePresetTab {
    Downloaded,
    Imported,
    BrowseOnline,
}

/// `Profile.qml` state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileState {
    pub display_name: String,
    pub description_text: String,
    pub avatar_path: String,
    pub avatar_picture: String,
    pub active_preset_tab: ProfilePresetTab,
}

impl Default for ProfileState {
    fn default() -> Self {
        Self {
            display_name: String::new(),
            description_text: "::uptime::".to_string(),
            avatar_path: String::new(),
            avatar_picture: String::new(),
            active_preset_tab: ProfilePresetTab::Downloaded,
        }
    }
}

/// `About.qml` state including `DotsUpdater` hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutState {
    pub system_info: SystemInfoSnapshot,
    pub updater_status: DotsUpdateStatus,
    pub repo_path: String,
    pub last_check_epoch_s: Option<u64>,
}

impl Default for AboutState {
    fn default() -> Self {
        Self {
            system_info: SystemInfoSnapshot::default(),
            updater_status: DotsUpdateStatus::Idle,
            repo_path: "~/Documents/GitHub/Hyprlithic".to_string(),
            last_check_epoch_s: None,
        }
    }
}

impl AboutState {
    pub fn begin_check(&mut self) -> SettingsAction {
        self.updater_status = DotsUpdateStatus::Checking;
        SettingsAction::CheckUpdates
    }

    pub fn finish_check(&mut self, update_count: u32, epoch_s: u64) {
        self.last_check_epoch_s = Some(epoch_s);
        self.updater_status = if update_count == 0 {
            DotsUpdateStatus::UpToDate
        } else {
            DotsUpdateStatus::UpdatesAvailable {
                count: update_count,
            }
        };
    }

    pub fn fail_check(&mut self, err: impl Into<String>) {
        self.updater_status = DotsUpdateStatus::Error(err.into());
    }

    pub fn start_dots_update(&mut self) -> SettingsAction {
        self.updater_status = DotsUpdateStatus::UpdatingDots;
        SettingsAction::RunUpdateDots
    }

    pub fn start_system_update(&mut self) -> SettingsAction {
        self.updater_status = DotsUpdateStatus::UpdatingSystem;
        SettingsAction::RunSystemUpdate
    }

    pub fn restart_shell(&self) -> SettingsAction {
        SettingsAction::RestartShell
    }
}

/// Combined state for all core settings pages.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CorePagesState {
    pub quick: QuickConfigState,
    pub general: GeneralConfigState,
    pub interface: InterfaceConfigState,
    pub profile: ProfileState,
    pub about: AboutState,
}

impl CorePagesState {
    pub fn apply_config(&mut self, path: &str, value: &ConfigValue) -> bool {
        match (path, value) {
            // Quick / shared
            ("background.wallpaperPath", ConfigValue::Str(s)) => {
                self.quick.wallpaper_path = s.clone();
                true
            }
            ("background.thumbnailPath", ConfigValue::Str(s)) => {
                self.quick.thumbnail_path = s.clone();
                true
            }
            ("appearance.palette.type", ConfigValue::Str(s)) => {
                self.quick.palette_type = s.clone();
                true
            }
            ("appearance.fakeScreenRounding", ConfigValue::Int(n)) => {
                self.quick.fake_screen_rounding = (*n).clamp(0, 2) as u8;
                true
            }
            ("settings.style", ConfigValue::Str(s)) => {
                if let Some(style) = SettingsStyle::from_config_str(s) {
                    self.quick.settings_style = style;
                    self.interface.settings_style = style;
                    true
                } else {
                    false
                }
            }
            // General
            ("time.format", ConfigValue::Str(s)) => {
                self.general.time_format = s.clone();
                true
            }
            ("time.secondPrecision", ConfigValue::Bool(b)) => {
                self.general.second_precision = *b;
                true
            }
            ("time.showDate", ConfigValue::Bool(b)) => {
                self.general.show_date = *b;
                true
            }
            ("time.pomodoro.focus", ConfigValue::Int(n)) => {
                self.general.pomodoro_focus_min = (*n).clamp(5, 120);
                true
            }
            ("time.pomodoro.breakTime", ConfigValue::Int(n)) => {
                self.general.pomodoro_break_min = (*n).clamp(1, 60);
                true
            }
            ("time.pomodoro.longBreak", ConfigValue::Int(n)) => {
                self.general.pomodoro_long_break_min = (*n).clamp(5, 60);
                true
            }
            ("time.pomodoro.cyclesBeforeLongBreak", ConfigValue::Int(n)) => {
                self.general.pomodoro_cycles_before_long = (*n).clamp(1, 10);
                true
            }
            ("light.night.automatic", ConfigValue::Bool(b)) => {
                self.general.night_light_auto = *b;
                true
            }
            ("light.night.colorTemperature", ConfigValue::Int(n)) => {
                self.general.night_light_temp_k = (*n).clamp(1500, 6500);
                true
            }
            ("light.antiFlashbang.enable", ConfigValue::Bool(b)) => {
                self.general.anti_flashbang = *b;
                true
            }
            ("interactions.scrolling.fasterTouchpadScroll", ConfigValue::Bool(b)) => {
                self.general.faster_touchpad_scroll = *b;
                true
            }
            ("interactions.scrolling.touchpadSensitivity", ConfigValue::Int(n)) => {
                self.general.touchpad_sensitivity_pct = (*n).clamp(50, 800);
                true
            }
            ("interactions.deadPixelWorkaround.enable", ConfigValue::Bool(b)) => {
                self.general.dead_pixel_workaround = *b;
                true
            }
            ("battery.low", ConfigValue::Int(n)) => {
                self.general.battery_low = (*n).clamp(0, 100);
                true
            }
            ("battery.critical", ConfigValue::Int(n)) => {
                self.general.battery_critical = (*n).clamp(0, 100);
                true
            }
            ("battery.full", ConfigValue::Int(n)) => {
                self.general.battery_full = (*n).clamp(0, 101);
                true
            }
            ("battery.automaticSuspend", ConfigValue::Bool(b)) => {
                self.general.battery_auto_suspend = *b;
                true
            }
            ("audio.protection.enable", ConfigValue::Bool(b)) => {
                self.general.audio_protection_enable = *b;
                true
            }
            ("audio.protection.maxAllowed", ConfigValue::Int(n)) => {
                self.general.audio_max_allowed = (*n).clamp(0, 200);
                true
            }
            ("audio.protection.maxAllowedIncrease", ConfigValue::Int(n)) => {
                self.general.audio_max_allowed_increase = (*n).clamp(0, 100);
                true
            }
            ("sounds.battery", ConfigValue::Bool(b)) => {
                self.general.sounds_battery = *b;
                true
            }
            ("sounds.pomodoro", ConfigValue::Bool(b)) => {
                self.general.sounds_pomodoro = *b;
                true
            }
            ("language.ui", ConfigValue::Str(s)) => {
                self.general.language_ui = s.clone();
                true
            }
            ("workSafety.enable.clipboard", ConfigValue::Bool(b)) => {
                self.general.work_safety_clipboard = *b;
                true
            }
            ("workSafety.enable.wallpaper", ConfigValue::Bool(b)) => {
                self.general.work_safety_wallpaper = *b;
                true
            }
            // Interface
            ("appearance.themeMode", ConfigValue::Str(s)) => {
                self.interface.theme_mode = s.clone();
                true
            }
            ("appearance.smartTheme", ConfigValue::Bool(b)) => {
                self.interface.smart_theme = *b;
                true
            }
            ("appearance.extraBackgroundTint", ConfigValue::Bool(b)) => {
                self.interface.extra_background_tint = *b;
                true
            }
            ("appearance.transparency.enable", ConfigValue::Bool(b)) => {
                self.interface.transparency_enable = *b;
                true
            }
            ("appearance.transparency.automatic", ConfigValue::Bool(b)) => {
                self.interface.transparency_auto = *b;
                true
            }
            ("appearance.transparency.backgroundTransparency", ConfigValue::Float(f)) => {
                self.interface.background_transparency = (*f as f32).clamp(0.0, 0.6);
                true
            }
            ("appearance.transparency.contentTransparency", ConfigValue::Float(f)) => {
                self.interface.content_transparency = (*f as f32).clamp(0.0, 1.0);
                true
            }
            ("appearance.wallpaperTheming.enableAppsAndShell", ConfigValue::Bool(b)) => {
                self.interface.wallpaper_theming_apps = *b;
                true
            }
            ("appearance.wallpaperTheming.enableQtApps", ConfigValue::Bool(b)) => {
                self.interface.wallpaper_theming_qt = *b;
                true
            }
            ("appearance.wallpaperTheming.enableTerminal", ConfigValue::Bool(b)) => {
                self.interface.wallpaper_theming_terminal = *b;
                true
            }
            ("settings.borderSize", ConfigValue::Int(n)) => {
                self.interface.settings_border_size = (*n).clamp(0, 10);
                true
            }
            ("settings.borderColor", ConfigValue::Str(s)) => {
                self.interface.settings_border_color = s.clone();
                true
            }
            ("sidebar.media.enable", ConfigValue::Bool(b)) => {
                self.interface.sidebar_media_enable = *b;
                true
            }
            ("sidebar.media.artColors", ConfigValue::Bool(b)) => {
                self.interface.sidebar_media_art_colors = *b;
                true
            }
            ("sidebar.quickToggles.style", ConfigValue::Str(s)) => {
                self.interface.sidebar_quick_toggles_style = s.clone();
                true
            }
            ("sidebar.quickToggles.android.columns", ConfigValue::Int(n)) => {
                self.interface.sidebar_quick_toggles_columns = (*n).clamp(1, 8);
                true
            }
            ("sidebar.quickSliders.enable", ConfigValue::Bool(b)) => {
                self.interface.sidebar_quick_sliders_enable = *b;
                true
            }
            ("sidebar.cornerOpen.enable", ConfigValue::Bool(b)) => {
                self.interface.hot_corners_enable = *b;
                true
            }
            ("overview.enable", ConfigValue::Bool(b)) => {
                self.interface.overview_enable = *b;
                true
            }
            ("overview.style", ConfigValue::Str(s)) => {
                self.interface.overview_style = s.clone();
                true
            }
            ("overview.rows", ConfigValue::Int(n)) => {
                self.interface.overview_rows = (*n).clamp(1, 20);
                true
            }
            ("overview.columns", ConfigValue::Int(n)) => {
                self.interface.overview_columns = (*n).clamp(1, 20);
                true
            }
            ("overview.scale", ConfigValue::Int(n)) => {
                self.interface.overview_scale_pct = (*n).clamp(1, 100);
                true
            }
            ("dock.enable", ConfigValue::Bool(b)) => {
                self.interface.dock_enable = *b;
                true
            }
            ("dock.height", ConfigValue::Int(n)) => {
                self.interface.dock_height = (*n).clamp(36, 100);
                true
            }
            ("dock.magnify", ConfigValue::Bool(b)) => {
                self.interface.dock_magnify = *b;
                true
            }
            ("dock.hoverToReveal", ConfigValue::Bool(b)) => {
                self.interface.dock_hover_to_reveal = *b;
                true
            }
            ("dock.pinnedOnStartup", ConfigValue::Bool(b)) => {
                self.interface.dock_pinned_on_startup = *b;
                true
            }
            ("dock.monochromeIcons", ConfigValue::Bool(b)) => {
                self.interface.dock_monochrome_icons = *b;
                true
            }
            ("lock.useHyprlock", ConfigValue::Bool(b)) => {
                self.interface.lock_use_hyprlock = *b;
                true
            }
            ("lock.blur.enable", ConfigValue::Bool(b)) => {
                self.interface.lock_blur_enable = *b;
                true
            }
            ("lock.centerClock", ConfigValue::Bool(b)) => {
                self.interface.lock_center_clock = *b;
                true
            }
            ("lock.security.requirePasswordToPower", ConfigValue::Bool(b)) => {
                self.interface.lock_require_password_power = *b;
                true
            }
            ("windows.showTitlebar", ConfigValue::Bool(b)) => {
                self.interface.show_shell_titlebar = *b;
                true
            }
            ("windows.centerTitle", ConfigValue::Bool(b)) => {
                self.interface.center_shell_title = *b;
                true
            }
            // Profile
            ("profile.displayName", ConfigValue::Str(s)) => {
                self.profile.display_name = s.clone();
                true
            }
            ("profile.descriptionText", ConfigValue::Str(s)) => {
                self.profile.description_text = s.clone();
                true
            }
            ("profile.avatarPath", ConfigValue::Str(s)) => {
                self.profile.avatar_path = s.clone();
                true
            }
            ("profile.avatarPicture", ConfigValue::Str(s)) => {
                self.profile.avatar_picture = s.clone();
                true
            }
            _ => false,
        }
    }

    pub fn build_quick_view(&self) -> Vec<DrawNode> {
        let q = &self.quick;
        vec![
            DrawNode::Section {
                title: "Wallpaper & Colors".to_string(),
                icon: "palette".to_string(),
            },
            DrawNode::Text {
                label: "Wallpaper".to_string(),
                value: if q.wallpaper_path.is_empty() {
                    "Unset".to_string()
                } else {
                    q.wallpaper_path.clone()
                },
            },
            DrawNode::Select {
                label: "Palette type".to_string(),
                config_path: "appearance.palette.type".to_string(),
                selected: q.palette_type.clone(),
                options: vec![
                    "scheme-tonal-spot".to_string(),
                    "scheme-fruit-salad".to_string(),
                    "scheme-expressive".to_string(),
                    "scheme-monochrome".to_string(),
                    "scheme-neutral".to_string(),
                    "scheme-rainbow".to_string(),
                    "scheme-vibrant".to_string(),
                ],
            },
            DrawNode::Select {
                label: "Bar position".to_string(),
                config_path: "bar.bottom".to_string(),
                selected: q.bar_position.as_str().to_string(),
                options: vec![
                    "top".to_string(),
                    "bottom".to_string(),
                    "left".to_string(),
                    "right".to_string(),
                ],
            },
            DrawNode::Select {
                label: "Settings style".to_string(),
                config_path: "settings.style".to_string(),
                selected: q.settings_style.as_config_str().to_string(),
                options: vec![
                    "default".to_string(),
                    "minimal".to_string(),
                    "dashboard".to_string(),
                ],
            },
        ]
    }

    pub fn build_general_view(&self) -> Vec<DrawNode> {
        let g = &self.general;
        vec![
            DrawNode::Section {
                title: "Time".to_string(),
                icon: "schedule".to_string(),
            },
            DrawNode::Select {
                label: "Format".to_string(),
                config_path: "time.format".to_string(),
                selected: g.time_format.clone(),
                options: vec![
                    "hh:mm".to_string(),
                    "h:mm ap".to_string(),
                    "h:mm AP".to_string(),
                ],
            },
            DrawNode::Toggle {
                label: "Second precision".to_string(),
                config_path: "time.secondPrecision".to_string(),
                value: g.second_precision,
            },
            DrawNode::Toggle {
                label: "Show date".to_string(),
                config_path: "time.showDate".to_string(),
                value: g.show_date,
            },
            DrawNode::Section {
                title: "Pomodoro".to_string(),
                icon: "timer".to_string(),
            },
            DrawNode::SpinBox {
                label: "Focus (min)".to_string(),
                config_path: "time.pomodoro.focus".to_string(),
                value: g.pomodoro_focus_min,
                min: 5,
                max: 120,
                step: 5,
            },
            DrawNode::SpinBox {
                label: "Break (min)".to_string(),
                config_path: "time.pomodoro.breakTime".to_string(),
                value: g.pomodoro_break_min,
                min: 1,
                max: 60,
                step: 1,
            },
            DrawNode::Section {
                title: "Night Light".to_string(),
                icon: "nightlight".to_string(),
            },
            DrawNode::Toggle {
                label: "Automatic night light".to_string(),
                config_path: "light.night.automatic".to_string(),
                value: g.night_light_auto,
            },
            DrawNode::SpinBox {
                label: "Color temperature (K)".to_string(),
                config_path: "light.night.colorTemperature".to_string(),
                value: g.night_light_temp_k,
                min: 1500,
                max: 6500,
                step: 100,
            },
            DrawNode::Toggle {
                label: "Anti-flashbang".to_string(),
                config_path: "light.antiFlashbang.enable".to_string(),
                value: g.anti_flashbang,
            },
            DrawNode::Section {
                title: "Battery & Audio".to_string(),
                icon: "battery_full".to_string(),
            },
            DrawNode::SpinBox {
                label: "Low warning".to_string(),
                config_path: "battery.low".to_string(),
                value: g.battery_low,
                min: 0,
                max: 100,
                step: 5,
            },
            DrawNode::SpinBox {
                label: "Critical warning".to_string(),
                config_path: "battery.critical".to_string(),
                value: g.battery_critical,
                min: 0,
                max: 100,
                step: 5,
            },
            DrawNode::Toggle {
                label: "Automatic suspend".to_string(),
                config_path: "battery.automaticSuspend".to_string(),
                value: g.battery_auto_suspend,
            },
            DrawNode::Toggle {
                label: "Earbang protection".to_string(),
                config_path: "audio.protection.enable".to_string(),
                value: g.audio_protection_enable,
            },
        ]
    }

    pub fn build_interface_view(&self) -> Vec<DrawNode> {
        let i = &self.interface;
        vec![
            DrawNode::Section {
                title: "Theme & Transparency".to_string(),
                icon: "contrast".to_string(),
            },
            DrawNode::Select {
                label: "Theme mode".to_string(),
                config_path: "appearance.themeMode".to_string(),
                selected: i.theme_mode.clone(),
                options: vec!["smart".to_string(), "dark".to_string(), "light".to_string()],
            },
            DrawNode::Toggle {
                label: "Transparency".to_string(),
                config_path: "appearance.transparency.enable".to_string(),
                value: i.transparency_enable,
            },
            DrawNode::Slider {
                label: "Background transparency".to_string(),
                config_path: "appearance.transparency.backgroundTransparency".to_string(),
                value: i.background_transparency,
                min: 0.0,
                max: 0.6,
            },
            DrawNode::Slider {
                label: "Content transparency".to_string(),
                config_path: "appearance.transparency.contentTransparency".to_string(),
                value: i.content_transparency,
                min: 0.0,
                max: 1.0,
            },
            DrawNode::Section {
                title: "Settings Panel".to_string(),
                icon: "settings".to_string(),
            },
            DrawNode::Select {
                label: "Style".to_string(),
                config_path: "settings.style".to_string(),
                selected: i.settings_style.as_config_str().to_string(),
                options: vec![
                    "default".to_string(),
                    "minimal".to_string(),
                    "dashboard".to_string(),
                ],
            },
            DrawNode::SpinBox {
                label: "Border width".to_string(),
                config_path: "settings.borderSize".to_string(),
                value: i.settings_border_size,
                min: 0,
                max: 10,
                step: 1,
            },
            DrawNode::Section {
                title: "Overview, Dock & Lock Screen".to_string(),
                icon: "dock_to_bottom".to_string(),
            },
            DrawNode::Toggle {
                label: "Overview".to_string(),
                config_path: "overview.enable".to_string(),
                value: i.overview_enable,
            },
            DrawNode::Toggle {
                label: "Dock".to_string(),
                config_path: "dock.enable".to_string(),
                value: i.dock_enable,
            },
            DrawNode::Toggle {
                label: "Dock magnification".to_string(),
                config_path: "dock.magnify".to_string(),
                value: i.dock_magnify,
            },
            DrawNode::Toggle {
                label: "Use Hyprlock".to_string(),
                config_path: "lock.useHyprlock".to_string(),
                value: i.lock_use_hyprlock,
            },
            DrawNode::Toggle {
                label: "Lock screen blur".to_string(),
                config_path: "lock.blur.enable".to_string(),
                value: i.lock_blur_enable,
            },
        ]
    }

    pub fn build_profile_view(&self) -> Vec<DrawNode> {
        let p = &self.profile;
        vec![
            DrawNode::Section {
                title: "Identity".to_string(),
                icon: "person".to_string(),
            },
            DrawNode::Text {
                label: "Display name".to_string(),
                value: p.display_name.clone(),
            },
            DrawNode::Text {
                label: "Description".to_string(),
                value: p.description_text.clone(),
            },
            DrawNode::Text {
                label: "Avatar".to_string(),
                value: p.avatar_path.clone(),
            },
            DrawNode::Section {
                title: "Presets".to_string(),
                icon: "bookmarks".to_string(),
            },
            DrawNode::Select {
                label: "Preset source".to_string(),
                config_path: "profile.onlinePresets".to_string(),
                selected: match p.active_preset_tab {
                    ProfilePresetTab::Downloaded => "downloaded",
                    ProfilePresetTab::Imported => "imported",
                    ProfilePresetTab::BrowseOnline => "browse",
                }
                .to_string(),
                options: vec![
                    "downloaded".to_string(),
                    "imported".to_string(),
                    "browse".to_string(),
                ],
            },
        ]
    }

    pub fn build_about_view(&self) -> Vec<DrawNode> {
        let a = &self.about;
        let info = &a.system_info;
        vec![
            DrawNode::Section {
                title: "System".to_string(),
                icon: "info".to_string(),
            },
            DrawNode::Text {
                label: "Distro".to_string(),
                value: info.distro_name.clone(),
            },
            DrawNode::Text {
                label: "Kernel".to_string(),
                value: if info.kernel_version.is_empty() {
                    "Loading...".to_string()
                } else {
                    info.kernel_version.clone()
                },
            },
            DrawNode::Text {
                label: "CPU".to_string(),
                value: info.cpu.clone(),
            },
            DrawNode::Text {
                label: "GPU".to_string(),
                value: info.gpu.clone(),
            },
            DrawNode::Text {
                label: "Memory".to_string(),
                value: info.memory.clone(),
            },
            DrawNode::Text {
                label: "Updates".to_string(),
                value: a.updater_status.display_text(),
            },
            DrawNode::Section {
                title: "Config & Shell Actions".to_string(),
                icon: "build".to_string(),
            },
            DrawNode::Button {
                label: "Check Updates".to_string(),
                icon: "update".to_string(),
                action: SettingsAction::CheckUpdates,
            },
            DrawNode::Button {
                label: "Update Dots".to_string(),
                icon: "system_update_alt".to_string(),
                action: SettingsAction::RunUpdateDots,
            },
            DrawNode::Button {
                label: "System Update".to_string(),
                icon: "upgrade".to_string(),
                action: SettingsAction::RunSystemUpdate,
            },
            DrawNode::Button {
                label: "Backup config.json".to_string(),
                icon: "save".to_string(),
                action: SettingsAction::BackupConfig,
            },
            DrawNode::Button {
                label: "Open config folder".to_string(),
                icon: "folder_open".to_string(),
                action: SettingsAction::OpenConfigFolder,
            },
            DrawNode::Button {
                label: "Restart shell".to_string(),
                icon: "restart_alt".to_string(),
                action: SettingsAction::RestartShell,
            },
            DrawNode::Button {
                label: "Reset glass defaults".to_string(),
                icon: "water_drop".to_string(),
                action: SettingsAction::ResetGlassDefaults,
            },
            DrawNode::Button {
                label: "Expand all sections".to_string(),
                icon: "unfold_more".to_string(),
                action: SettingsAction::ExpandAllSections,
            },
        ]
    }
}
