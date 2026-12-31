//! Service snapshot structs consumed cleanly by all bar widgets, Dynamic Island, and popups.
//! Decouples rendering & layout from live D-Bus / Wayland / subprocess I/O so everything stays
//! zero-stub and 100% testable headlessly.

#![allow(dead_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerProfile {
    PowerSaver,
    #[default]
    Balanced,
    Performance,
}

impl PowerProfile {
    pub const fn icon(self) -> &'static str {
        match self {
            Self::PowerSaver => "energy_savings_leaf",
            Self::Balanced => "airwave",
            Self::Performance => "local_fire_department",
        }
    }

    pub const fn next(self, has_performance: bool) -> Self {
        match (self, has_performance) {
            (Self::PowerSaver, true) => Self::Balanced,
            (Self::Balanced, true) => Self::Performance,
            (Self::Performance, true) => Self::PowerSaver,
            (Self::Balanced, false) => Self::PowerSaver,
            (_, false) => Self::Balanced,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorkspaceEntry {
    pub id: i32,
    pub occupied: bool,
    pub urgent: bool,
    pub is_special: bool,
    pub window_icons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HyprSnapshot {
    pub active_workspace_id: i32,
    pub active_special_workspace: String,
    pub active_window_app_id: String,
    pub active_window_title: String,
    pub active_xkb_layout: String,
    pub workspaces: Vec<WorkspaceEntry>,
    pub fake_workspace_id: Option<i32>,
}

impl Default for HyprSnapshot {
    fn default() -> Self {
        Self {
            active_workspace_id: 1,
            active_special_workspace: String::new(),
            active_window_app_id: String::new(),
            active_window_title: String::new(),
            active_xkb_layout: "US".into(),
            workspaces: (1..=10)
                .map(|id| WorkspaceEntry {
                    id,
                    occupied: id == 1,
                    urgent: false,
                    is_special: false,
                    window_icons: Vec::new(),
                })
                .collect(),
            fake_workspace_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResourcesSnapshot {
    pub ram_used_kb: u64,
    pub ram_total_kb: u64,
    pub swap_used_kb: u64,
    pub swap_total_kb: u64,
    pub disk_used_kb: u64,
    pub disk_total_kb: u64,
    pub cpu_usage: f32,
    pub cpu_temp_c: f32,
    pub cpu_ghz: f32,
    pub igpu_available: bool,
    pub igpu_usage: f32,
    pub igpu_temp_c: f32,
    pub igpu_mem_used_mb: f32,
    pub igpu_mem_total_mb: f32,
    pub dgpu_available: bool,
    pub dgpu_suspended: bool,
    pub dgpu_usage: f32,
    pub dgpu_temp_c: f32,
    pub dgpu_mem_used_mb: f32,
    pub dgpu_mem_total_mb: f32,
    pub net_usage_ratio: f32,
    pub net_down_bps: f64,
    pub net_up_bps: f64,
    pub net_total_bps: f64,
    pub reclaim_running: bool,
}

impl ResourcesSnapshot {
    pub fn ram_ratio(&self) -> f32 {
        if self.ram_total_kb == 0 {
            0.0
        } else {
            (self.ram_used_kb as f32 / self.ram_total_kb as f32).clamp(0.0, 1.0)
        }
    }

    pub fn swap_ratio(&self) -> f32 {
        if self.swap_total_kb == 0 {
            0.0
        } else {
            (self.swap_used_kb as f32 / self.swap_total_kb as f32).clamp(0.0, 1.0)
        }
    }

    pub fn disk_ratio(&self) -> f32 {
        if self.disk_total_kb == 0 {
            0.0
        } else {
            (self.disk_used_kb as f32 / self.disk_total_kb as f32).clamp(0.0, 1.0)
        }
    }
}

/// Battery snapshot fixing the `ResourcesPopup.qml` `isFullyCharged` mismatch by exposing
/// `is_full` and `is_full_and_charging` cleanly.
#[derive(Debug, Clone, PartialEq)]
pub struct BatterySnapshot {
    pub available: bool,
    pub percentage: f32,
    /// UPower charge state: 1=Charging, 2=Discharging, 4=FullyCharged.
    pub charge_state: u8,
    pub is_charging: bool,
    pub is_plugged_in: bool,
    pub is_full: bool,
    pub is_full_and_charging: bool,
    pub is_low: bool,
    pub is_critical: bool,
    pub energy_rate_w: f32,
    pub health_pct: f32,
    pub charge_cycles: u32,
    pub time_to_full_s: u64,
    pub time_to_empty_s: u64,
    pub power_profile: PowerProfile,
    pub has_performance_profile: bool,
}

impl Default for BatterySnapshot {
    fn default() -> Self {
        Self {
            available: false,
            percentage: 0.0,
            charge_state: 0,
            is_charging: false,
            is_plugged_in: false,
            is_full: false,
            is_full_and_charging: false,
            is_low: false,
            is_critical: false,
            energy_rate_w: 0.0,
            health_pct: 0.0,
            charge_cycles: 0,
            time_to_full_s: 0,
            time_to_empty_s: 0,
            power_profile: PowerProfile::Balanced,
            has_performance_profile: true,
        }
    }
}

impl BatterySnapshot {
    pub fn is_low_and_not_charging(&self) -> bool {
        self.available && self.is_low && !self.is_charging
    }

    pub fn is_critical_and_not_charging(&self) -> bool {
        self.available && self.is_critical && !self.is_charging
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PeripheralBatteryDevice {
    pub name: String,
    pub icon: String,
    pub percentage: f32,
    pub is_low: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BluetoothDevice {
    pub name: String,
    pub icon: String,
    pub battery: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BluetoothSnapshot {
    pub enabled: bool,
    pub connected_devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetworkSnapshot {
    pub ethernet: bool,
    /// `"connected"`, `"connecting"`, `"limited"`, `"disabled"`, `"disconnected"`.
    pub wifi_status: String,
    pub network_name: String,
    pub network_strength: u8,
    pub material_symbol: String,
    pub interface_name: String,
    pub ip_address: String,
    pub public_ip_address: String,
    pub gateway: String,
    pub mac_address: String,
}

impl Default for NetworkSnapshot {
    fn default() -> Self {
        Self {
            ethernet: false,
            wifi_status: "disconnected".into(),
            network_name: String::new(),
            network_strength: 0,
            material_symbol: "signal_wifi_off".into(),
            interface_name: String::new(),
            ip_address: String::new(),
            public_ip_address: String::new(),
            gateway: String::new(),
            mac_address: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioSnapshot {
    pub sink_volume: f32,
    pub sink_muted: bool,
    pub source_muted: bool,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            sink_volume: 0.5,
            sink_muted: false,
            source_muted: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BrightnessSnapshot {
    pub level: f32,
    pub gamma: f32,
    pub temperature_active: bool,
}

impl Default for BrightnessSnapshot {
    fn default() -> Self {
        Self {
            level: 0.5,
            gamma: 50.0,
            temperature_active: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotificationItem {
    pub id: u32,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotificationSnapshot {
    pub silent: bool,
    pub unread: usize,
    pub popups: Vec<NotificationItem>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaSnapshot {
    pub has_player: bool,
    pub is_playing: bool,
    pub track_title: String,
    pub track_artist: String,
    pub track_art_url: String,
    pub position_ratio: f32,
    pub can_go_previous: bool,
    pub can_go_next: bool,
}

impl MediaSnapshot {
    pub fn has_media(&self) -> bool {
        self.has_player && (!self.track_title.is_empty() || self.is_playing)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiSessionInfo {
    pub name: String,
    pub busy: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiProviderUsage {
    pub name: String,
    pub icon: String,
    pub is_codex: bool,
    pub available: bool,
    pub percentage: f32,
    pub tokens: u64,
    pub token_limit: u64,
    pub resets_at_epoch_s: i64,
    pub weekly_percentage: f32,
    pub weekly_resets_at_epoch_s: i64,
    pub sessions: Vec<AiSessionInfo>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiUsageSnapshot {
    pub providers: Vec<AiProviderUsage>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeatherSnapshot {
    pub city: String,
    pub temp: String,
    pub temp_feels_like: String,
    pub description: String,
    pub icon_name: String,
    pub sunrise: String,
    pub sunset: String,
    pub rain_chance: String,
    pub wind: String,
    pub precipitation: String,
    pub humidity: String,
    pub visibility: String,
    pub pressure: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpdatesSnapshot {
    pub count: usize,
    pub checking: bool,
    pub error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayToggleType {
    Checkmark,
    Radio,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrayMenuNode {
    pub id: i32,
    pub label: String,
    pub icon: String,
    pub enabled: bool,
    pub is_separator: bool,
    pub toggle_type: Option<TrayToggleType>,
    pub checked: bool,
    pub children: Vec<TrayMenuNode>,
}

/// Straight RGBA8 bitmap decoded from SNI `IconPixmap` awaiting GPU texture upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayIconRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl TrayIconRgba {
    pub fn is_valid(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return false;
        }
        (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4))
            == Some(self.rgba.len())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrayItemSnapshot {
    pub id: String,
    pub title: String,
    pub tooltip: String,
    pub icon: String,
    /// Optional straight RGBA8 icon bitmap from SNI `IconPixmap`.
    pub icon_rgba: Option<TrayIconRgba>,
    /// Uploaded GL texture handle (e.g. from `TextureStore`) when ready.
    pub texture_id: Option<u32>,
    pub pinned: bool,
    pub menu: Vec<TrayMenuNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimerKind {
    #[default]
    None,
    Pomodoro,
    Countdown,
    Stopwatch,
}

impl TimerKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Pomodoro => "pomodoro",
            Self::Countdown => "countdown",
            Self::Stopwatch => "stopwatch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimerSnapshot {
    pub pomodoro_running: bool,
    pub pomodoro_break: bool,
    pub pomodoro_seconds_left: u64,
    pub countdown_running: bool,
    pub countdown_seconds_left: u64,
    pub stopwatch_running: bool,
    pub stopwatch_centiseconds: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TodoItem {
    pub content: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarDay {
    pub weekday_short: String,
    pub day_num: u8,
    pub is_today: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DateTimeSnapshot {
    pub time_str: String,
    pub short_date: String,
    pub long_date: String,
    pub month_name: String,
    pub year: i32,
    pub uptime: String,
    pub week_days: Vec<CalendarDay>,
    pub epoch_s: i64,
}

impl Default for DateTimeSnapshot {
    fn default() -> Self {
        Self {
            time_str: "12:00".into(),
            short_date: "01/01".into(),
            long_date: "Thu, Jan 1".into(),
            month_name: "January".into(),
            year: 2026,
            uptime: "0m".into(),
            week_days: Vec::new(),
            epoch_s: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSnapshot {
    pub display_name: String,
    pub description_text: String,
    pub avatar_picture: String,
    pub avatar_presets: Vec<String>,
    pub home_dir: String,
    pub user_name: String,
}

impl Default for ProfileSnapshot {
    fn default() -> Self {
        Self {
            display_name: "User".into(),
            description_text: "Hyprlithic".into(),
            avatar_picture: String::new(),
            avatar_presets: Vec::new(),
            home_dir: "/home/user".into(),
            user_name: "user".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LiveWallpaperSnapshot {
    pub active: bool,
    pub paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsdIndicatorType {
    #[default]
    Volume,
    Brightness,
    Gamma,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarGlobalState {
    pub bar_open: bool,
    pub screen_locked: bool,
    pub startup_lock_pending: bool,
    pub osd_open: bool,
    pub osd_indicator_type: OsdIndicatorType,
    pub di_session_open: bool,
    pub is_recording: bool,
    pub sidebar_left_open: bool,
    pub sidebar_right_open: bool,
    pub sidebar_left_response_pending: bool,
    pub super_down: bool,
    pub wallpaper_is_light: bool,
    pub has_captured_window: bool,
    pub wallpaper_vibrancy: f32,
    pub compositor_supports_bg_effect: bool,
    pub compositor_supports_screencopy: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarSnapshot {
    pub hypr: HyprSnapshot,
    pub resources: ResourcesSnapshot,
    pub battery: BatterySnapshot,
    pub peripheral_low_batteries: Vec<PeripheralBatteryDevice>,
    pub bluetooth: BluetoothSnapshot,
    pub network: NetworkSnapshot,
    pub audio: AudioSnapshot,
    pub brightness: BrightnessSnapshot,
    pub notifications: NotificationSnapshot,
    pub media: MediaSnapshot,
    pub ai_usage: AiUsageSnapshot,
    pub weather: WeatherSnapshot,
    pub updates: UpdatesSnapshot,
    pub tray_items: Vec<TrayItemSnapshot>,
    pub timers: TimerSnapshot,
    pub todos: Vec<TodoItem>,
    pub datetime: DateTimeSnapshot,
    pub profile: ProfileSnapshot,
    pub live_wallpaper: LiveWallpaperSnapshot,
    pub visualizer_levels: Vec<f32>,
    pub visualizer_points: Vec<f32>,
    pub globals: BarGlobalState,
}
