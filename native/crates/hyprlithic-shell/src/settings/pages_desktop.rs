//! Desktop settings pages:
//! - `BarConfig` (incl. `DashboardBarWidgets` reordering, `cornerStyle`, `borderless`, `tooltips`)
//! - `BackgroundConfig` (wallpaper, glass params, `Collage`, desktop widgets)
//! - `HyprlandConfig` (Hyprland-only; Niri intentionally skipped)
//! - `ServicesConfig`

use super::{ConfigValue, DrawNode, SettingsAction};

/// Bar screen edge position encoded by `(bar.bottom, bar.vertical)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarPosition {
    Top,
    Bottom,
    Left,
    Right,
}

impl BarPosition {
    pub const fn to_flags(self) -> (bool, bool) {
        match self {
            Self::Top => (false, false),
            Self::Bottom => (true, false),
            Self::Left => (false, true),
            Self::Right => (true, true),
        }
    }

    pub const fn from_flags(bottom: bool, vertical: bool) -> Self {
        match (bottom, vertical) {
            (false, false) => Self::Top,
            (true, false) => Self::Bottom,
            (false, true) => Self::Left,
            (true, true) => Self::Right,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn from_config_str(s: &str) -> Option<Self> {
        match s {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// Bar `cornerStyle` matching `Config.qml` and `welcome.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BarCornerStyle {
    Hug = 0,
    Float = 1,
    Rect = 2,
    M3 = 3,
    M3Hug = 4,
    Panel = 5,
    SplitHug = 6,
}

impl BarCornerStyle {
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Hug,
            1 => Self::Float,
            2 => Self::Rect,
            3 => Self::M3,
            4 => Self::M3Hug,
            5 => Self::Panel,
            6 => Self::SplitHug,
            _ => Self::Hug,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hug => "hug",
            Self::Float => "float",
            Self::Rect => "rect",
            Self::M3 => "m3",
            Self::M3Hug => "m3_hug",
            Self::Panel => "panel",
            Self::SplitHug => "split_hug",
        }
    }
}

/// Bar group container style (`bar.borderless`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarBorderlessStyle {
    Transparent,
    Pills,
    Separated,
    Segmented,
}

impl BarBorderlessStyle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transparent => "transparent",
            Self::Pills => "pills",
            Self::Separated => "separated",
            Self::Segmented => "segmented",
        }
    }

    pub fn from_config_str(s: &str) -> Option<Self> {
        match s {
            "transparent" => Some(Self::Transparent),
            "pills" => Some(Self::Pills),
            "separated" => Some(Self::Separated),
            "segmented" => Some(Self::Segmented),
            _ => None,
        }
    }
}

/// Zone inside the bar layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarZone {
    Left,
    Middle,
    Right,
}

/// Bar widget metadata mirroring `DashboardBarWidgets.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarWidgetInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub multiple_allowed: bool,
}

/// All 24 bar widgets from `DashboardBarWidgets.qml`.
pub const BAR_WIDGETS: [BarWidgetInfo; 24] = [
    BarWidgetInfo { id: "leftSidebarButton", name: "Left Sidebar Button", icon: "left_panel_open", multiple_allowed: false },
    BarWidgetInfo { id: "workspaces", name: "Workspaces", icon: "steppers", multiple_allowed: false },
    BarWidgetInfo { id: "weatherBar", name: "Weather", icon: "flare", multiple_allowed: false },
    BarWidgetInfo { id: "liveWallpaper", name: "Live wallpaper", icon: "play_pause", multiple_allowed: false },
    BarWidgetInfo { id: "media", name: "Media", icon: "music_note", multiple_allowed: false },
    BarWidgetInfo { id: "resources", name: "Resources", icon: "empty_dashboard", multiple_allowed: false },
    BarWidgetInfo { id: "systemIcons", name: "System Icons", icon: "info", multiple_allowed: false },
    BarWidgetInfo { id: "networkSpeed", name: "Network Speed", icon: "network_check", multiple_allowed: false },
    BarWidgetInfo { id: "clockWidget", name: "Clock", icon: "schedule", multiple_allowed: false },
    BarWidgetInfo { id: "utilButtons", name: "Util Buttons", icon: "toggle_on", multiple_allowed: false },
    BarWidgetInfo { id: "sysTray", name: "Tray", icon: "inbox", multiple_allowed: false },
    BarWidgetInfo { id: "batteryIndicator", name: "Battery", icon: "battery_android_frame_full", multiple_allowed: false },
    BarWidgetInfo { id: "bluetooth", name: "Bluetooth", icon: "bluetooth", multiple_allowed: false },
    BarWidgetInfo { id: "activeWindow", name: "Active Window", icon: "subtitles", multiple_allowed: false },
    BarWidgetInfo { id: "powerButton", name: "Power Button", icon: "power_settings_new", multiple_allowed: false },
    BarWidgetInfo { id: "updatesCount", name: "Updates", icon: "deployed_code_update", multiple_allowed: false },
    BarWidgetInfo { id: "docktoPanel", name: "Dock to Panel", icon: "apps", multiple_allowed: false },
    BarWidgetInfo { id: "visualizer", name: "Visualizer", icon: "graphic_eq", multiple_allowed: true },
    BarWidgetInfo { id: "hyprlandXkbIndicator", name: "Keyboard Layout", icon: "keyboard", multiple_allowed: false },
    BarWidgetInfo { id: "divisor", name: "Divider", icon: "horizontal_distribute", multiple_allowed: true },
    BarWidgetInfo { id: "launcherButton", name: "Launcher Button", icon: "search", multiple_allowed: false },
    BarWidgetInfo { id: "dynamicIsland", name: "Dynamic Island", icon: "nest_wifi_pro", multiple_allowed: false },
    BarWidgetInfo { id: "aiUsage", name: "AI Usage", icon: "neurology", multiple_allowed: false },
    BarWidgetInfo { id: "avatar", name: "Avatar", icon: "account_circle", multiple_allowed: false },
];

pub fn bar_widget_by_id(id: &str) -> Option<&'static BarWidgetInfo> {
    BAR_WIDGETS.iter().find(|w| w.id == id)
}

/// Three-zone bar widget layout supporting reordering and cross-zone moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarLayout {
    pub left: Vec<String>,
    pub middle: Vec<String>,
    pub right: Vec<String>,
}

impl Default for BarLayout {
    fn default() -> Self {
        Self {
            left: vec![
                "leftSidebarButton".to_string(),
                "workspaces".to_string(),
                "activeWindow".to_string(),
            ],
            middle: vec![
                "weatherBar".to_string(),
                "clockWidget".to_string(),
                "media".to_string(),
            ],
            right: vec![
                "sysTray".to_string(),
                "utilButtons".to_string(),
                "resources".to_string(),
                "batteryIndicator".to_string(),
                "systemIcons".to_string(),
            ],
        }
    }
}

impl BarLayout {
    pub fn zone(&self, zone: BarZone) -> &[String] {
        match zone {
            BarZone::Left => &self.left,
            BarZone::Middle => &self.middle,
            BarZone::Right => &self.right,
        }
    }

    fn zone_mut(&mut self, zone: BarZone) -> &mut Vec<String> {
        match zone {
            BarZone::Left => &mut self.left,
            BarZone::Middle => &mut self.middle,
            BarZone::Right => &mut self.right,
        }
    }

    pub fn contains(&self, widget_id: &str) -> bool {
        self.left.iter().any(|w| w == widget_id)
            || self.middle.iter().any(|w| w == widget_id)
            || self.right.iter().any(|w| w == widget_id)
    }

    /// Checks `DashboardBarWidgets.multipleAllowed` (`visualizer`, `divisor`).
    pub fn can_add(&self, widget_id: &str) -> bool {
        let Some(info) = bar_widget_by_id(widget_id) else {
            return false;
        };
        info.multiple_allowed || !self.contains(widget_id)
    }

    pub fn add(&mut self, zone: BarZone, widget_id: &str) -> Option<SettingsAction> {
        if !self.can_add(widget_id) {
            return None;
        }
        self.zone_mut(zone).push(widget_id.to_string());
        Some(SettingsAction::AddBarWidget {
            zone,
            widget_id: widget_id.to_string(),
        })
    }

    pub fn remove(&mut self, zone: BarZone, index: usize) -> Option<SettingsAction> {
        let list = self.zone_mut(zone);
        if index >= list.len() {
            return None;
        }
        list.remove(index);
        Some(SettingsAction::RemoveBarWidget { zone, index })
    }

    pub fn reorder(
        &mut self,
        zone: BarZone,
        from_index: usize,
        to_index: usize,
    ) -> Option<SettingsAction> {
        let list = self.zone_mut(zone);
        if from_index >= list.len() || to_index >= list.len() || from_index == to_index {
            return None;
        }
        let item = list.remove(from_index);
        list.insert(to_index, item);
        Some(SettingsAction::ReorderBarWidgets {
            zone,
            widgets: list.clone(),
        })
    }

    pub fn move_widget(
        &mut self,
        from_zone: BarZone,
        from_index: usize,
        to_zone: BarZone,
        to_index: usize,
    ) -> Option<SettingsAction> {
        if from_zone == to_zone {
            return self.reorder(from_zone, from_index, to_index);
        }
        let src_len = self.zone(from_zone).len();
        if from_index >= src_len {
            return None;
        }
        let item = self.zone_mut(from_zone).remove(from_index);
        let dst = self.zone_mut(to_zone);
        let clamped_to = to_index.min(dst.len());
        dst.insert(clamped_to, item);
        Some(SettingsAction::MoveBarWidget {
            from_zone,
            from_index,
            to_zone,
            to_index: clamped_to,
        })
    }
}

/// Bar tooltip configuration (`bar.tooltips.*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarTooltipConfig {
    pub enable: bool,
    pub click_to_show: bool,
    pub style: String,
}

impl Default for BarTooltipConfig {
    fn default() -> Self {
        Self {
            enable: true,
            click_to_show: false,
            style: "default".to_string(),
        }
    }
}

/// `BarConfig.qml` state.
#[derive(Debug, Clone, PartialEq)]
pub struct BarConfigState {
    pub layout: BarLayout,
    pub position: BarPosition,
    pub corner_style: BarCornerStyle,
    pub borderless: BarBorderlessStyle,
    pub show_background: bool,
    pub float_style_shadow: bool,
    pub show_frame: bool,
    pub frame_thickness: i64,
    pub follow_frame_color: bool,
    pub center_only_reserve_frame: bool,
    pub verbose: bool,
    pub auto_hide_enable: bool,
    pub auto_hide_hover_width: i64,
    pub auto_hide_push_windows: bool,
    pub tooltips: BarTooltipConfig,
    pub workspaces_shown: i64,
    pub workspaces_show_app_icons: bool,
    pub workspaces_always_show_numbers: bool,
    pub battery_style: String,
    pub battery_show_percentage: bool,
    pub battery_show_charging: bool,
    pub media_always_visible: bool,
    pub media_only_title: bool,
    pub media_show_lyrics: bool,
    pub media_max_width: i64,
    pub divider_style: String,
    pub divider_spacing: i64,
}

impl Default for BarConfigState {
    fn default() -> Self {
        Self {
            layout: BarLayout::default(),
            position: BarPosition::Top,
            corner_style: BarCornerStyle::Hug,
            borderless: BarBorderlessStyle::Pills,
            show_background: true,
            float_style_shadow: true,
            show_frame: false,
            frame_thickness: 4,
            follow_frame_color: false,
            center_only_reserve_frame: false,
            verbose: false,
            auto_hide_enable: false,
            auto_hide_hover_width: 4,
            auto_hide_push_windows: false,
            tooltips: BarTooltipConfig::default(),
            workspaces_shown: 5,
            workspaces_show_app_icons: true,
            workspaces_always_show_numbers: false,
            battery_style: "bar".to_string(),
            battery_show_percentage: true,
            battery_show_charging: true,
            media_always_visible: false,
            media_only_title: false,
            media_show_lyrics: false,
            media_max_width: 240,
            divider_style: "rect".to_string(),
            divider_spacing: 12,
        }
    }
}

/// Liquid Glass shader parameters (`background.widgets.glass.*`).
#[derive(Debug, Clone, PartialEq)]
pub struct GlassParams {
    pub enable: bool,
    pub tint: String,
    pub tint_strength: f32,
    pub rim_width: f32,
    pub pull: f32,
    pub split: f32,
    pub haze: f32,
    pub vividness: f32,
    pub sheen: f32,
}

impl Default for GlassParams {
    fn default() -> Self {
        Self {
            enable: true,
            tint: "transparent".to_string(),
            tint_strength: 0.1,
            rim_width: 18.0,
            pull: 32.0,
            split: 0.08,
            haze: 2.0,
            vividness: 1.35,
            sheen: 0.75,
        }
    }
}

impl GlassParams {
    /// Mirrors `About.qml` "Reset glass defaults" button.
    pub fn reset_defaults(&mut self) {
        let enable = self.enable;
        *self = Self::default();
        self.enable = enable;
    }
}

/// Wallpaper Collage settings (`background.collage.*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollageConfig {
    pub enable: bool,
    pub layout_name: String,
    pub gap: i64,
    pub margin: i64,
    pub radius: i64,
}

impl Default for CollageConfig {
    fn default() -> Self {
        Self {
            enable: false,
            layout_name: "grid-2x2".to_string(),
            gap: 12,
            margin: 16,
            radius: 16,
        }
    }
}

/// `BackgroundConfig.qml` state.
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundConfigState {
    pub wallpaper_path: String,
    pub lock_wall: String,
    pub enable_wallpaper_preview: bool,
    pub hide_when_fullscreen: bool,
    pub show_blur: bool,
    pub blur_radius: f32,
    pub split_ratio: String,
    pub split_side: String,
    pub centered_wallpaper: bool,
    pub centered_wallpaper_size: f32,
    pub live_wallpaper_pause_on_battery: bool,
    pub live_wallpaper_pause_below_pct: i64,
    pub parallax_workspace: bool,
    pub parallax_sidebar: bool,
    pub parallax_vertical: bool,
    pub parallax_auto_vertical: bool,
    pub collage: CollageConfig,
    pub glass: GlassParams,
    pub clock_enable: bool,
    pub clock_style: String,
    pub clock_locked_style: String,
    pub quote_enable: bool,
    pub custom_image_enable: bool,
    pub image_card_enable: bool,
    pub widgets_locked: bool,
    pub widgets_shadow: bool,
    pub widgets_blur: bool,
    pub widgets_blur_radius: f32,
    pub show_grid: bool,
    pub show_snap_lines: bool,
}

impl Default for BackgroundConfigState {
    fn default() -> Self {
        Self {
            wallpaper_path: String::new(),
            lock_wall: String::new(),
            enable_wallpaper_preview: true,
            hide_when_fullscreen: false,
            show_blur: false,
            blur_radius: 32.0,
            split_ratio: "50".to_string(),
            split_side: "left".to_string(),
            centered_wallpaper: false,
            centered_wallpaper_size: 560.0,
            live_wallpaper_pause_on_battery: true,
            live_wallpaper_pause_below_pct: 20,
            parallax_workspace: true,
            parallax_sidebar: false,
            parallax_vertical: false,
            parallax_auto_vertical: false,
            collage: CollageConfig::default(),
            glass: GlassParams::default(),
            clock_enable: true,
            clock_style: "digital".to_string(),
            clock_locked_style: "digital".to_string(),
            quote_enable: false,
            custom_image_enable: false,
            image_card_enable: false,
            widgets_locked: false,
            widgets_shadow: true,
            widgets_blur: false,
            widgets_blur_radius: 32.0,
            show_grid: true,
            show_snap_lines: true,
        }
    }
}

/// `HyprlandConfig.qml` state (Hyprland-only; Niri intentionally skipped).
#[derive(Debug, Clone, PartialEq)]
pub struct HyprlandConfigState {
    pub layout: String,
    pub gaps_in: i64,
    pub gaps_out: i64,
    pub border_size: i64,
    pub custom_border_colors: bool,
    pub rounding: i64,
    pub active_opacity_pct: i64,
    pub inactive_opacity_pct: i64,
    pub blur_enabled: bool,
    pub blur_size: i64,
    pub blur_passes: i64,
    pub numlock: bool,
    pub follow_mouse: i64,
    pub repeat_delay_ms: i64,
    pub repeat_rate: i64,
    pub touchpad_natural_scroll: bool,
    pub touchpad_disable_while_typing: bool,
    pub touchpad_clickfinger: bool,
    pub touchpad_scroll_factor_x10: i64,
    pub focus_on_activate: bool,
    pub animations_enable: bool,
    pub animation_preset: String,
    pub idle_lock_s: i64,
    pub idle_screen_off_s: i64,
}

impl Default for HyprlandConfigState {
    fn default() -> Self {
        Self {
            layout: "dwindle".to_string(),
            gaps_in: 5,
            gaps_out: 10,
            border_size: 2,
            custom_border_colors: false,
            rounding: 14,
            active_opacity_pct: 100,
            inactive_opacity_pct: 92,
            blur_enabled: true,
            blur_size: 8,
            blur_passes: 2,
            numlock: true,
            follow_mouse: 1,
            repeat_delay_ms: 250,
            repeat_rate: 40,
            touchpad_natural_scroll: true,
            touchpad_disable_while_typing: true,
            touchpad_clickfinger: false,
            touchpad_scroll_factor_x10: 10,
            focus_on_activate: false,
            animations_enable: true,
            animation_preset: "normal".to_string(),
            idle_lock_s: 300,
            idle_screen_off_s: 600,
        }
    }
}

/// `ServicesConfig.qml` state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServicesConfigState {
    pub ai_tool: String,
    pub ai_vllm_endpoint: String,
    pub ai_system_prompt: String,
    pub music_recognition_timeout_s: i64,
    pub music_recognition_interval_s: i64,
    pub screen_record_save_path: String,
    pub screen_record_system_audio: bool,
    pub screen_record_mic: bool,
    pub screen_snip_save_path: String,
    pub search_sloppy: bool,
    pub search_clipboard_preview: bool,
    pub search_non_app_delay_ms: i64,
    pub omni_file_search: bool,
    pub omni_browser_history: bool,
    pub omni_direct_url: bool,
    pub omni_ai_shortcuts: bool,
    pub omni_spotify: bool,
    pub updates_enable_check: bool,
    pub updates_check_interval_min: i64,
    pub updates_advise_threshold: i64,
    pub updates_urgent_threshold: i64,
    pub media_filter_duplicate_players: bool,
    pub auto_kill_notification_daemons: bool,
    pub auto_kill_trays: bool,
    pub weather_enable_gps: bool,
    pub weather_use_uscs: bool,
    pub weather_fetch_interval_min: i64,
    pub weather_city: String,
}

impl Default for ServicesConfigState {
    fn default() -> Self {
        Self {
            ai_tool: "functions".to_string(),
            ai_vllm_endpoint: String::new(),
            ai_system_prompt: String::new(),
            music_recognition_timeout_s: 30,
            music_recognition_interval_s: 4,
            screen_record_save_path: "~/Videos/Recordings".to_string(),
            screen_record_system_audio: true,
            screen_record_mic: false,
            screen_snip_save_path: "~/Pictures/Screenshots".to_string(),
            search_sloppy: false,
            search_clipboard_preview: true,
            search_non_app_delay_ms: 40,
            omni_file_search: true,
            omni_browser_history: true,
            omni_direct_url: true,
            omni_ai_shortcuts: true,
            omni_spotify: true,
            updates_enable_check: true,
            updates_check_interval_min: 120,
            updates_advise_threshold: 50,
            updates_urgent_threshold: 200,
            media_filter_duplicate_players: true,
            auto_kill_notification_daemons: true,
            auto_kill_trays: false,
            weather_enable_gps: true,
            weather_use_uscs: false,
            weather_fetch_interval_min: 15,
            weather_city: String::new(),
        }
    }
}

/// Combined state for Bar, Desktop/Background, Hyprland, and Services pages.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesktopPagesState {
    pub bar: BarConfigState,
    pub background: BackgroundConfigState,
    pub hyprland: HyprlandConfigState,
    pub services: ServicesConfigState,
}

impl DesktopPagesState {
    pub fn apply_config(&mut self, path: &str, value: &ConfigValue) -> bool {
        match (path, value) {
            // Bar
            ("bar.cornerStyle", ConfigValue::Int(n)) => {
                self.bar.corner_style = BarCornerStyle::from_u8((*n).clamp(0, 6) as u8);
                true
            }
            ("bar.borderless", ConfigValue::Str(s)) => {
                if let Some(style) = BarBorderlessStyle::from_config_str(s) {
                    self.bar.borderless = style;
                    true
                } else {
                    false
                }
            }
            ("bar.bottom", ConfigValue::Bool(b)) => {
                let (_, v) = self.bar.position.to_flags();
                self.bar.position = BarPosition::from_flags(*b, v);
                true
            }
            ("bar.vertical", ConfigValue::Bool(v)) => {
                let (b, _) = self.bar.position.to_flags();
                self.bar.position = BarPosition::from_flags(b, *v);
                true
            }
            ("bar.showBackground", ConfigValue::Bool(b)) => {
                self.bar.show_background = *b;
                true
            }
            ("bar.floatStyleShadow", ConfigValue::Bool(b)) => {
                self.bar.float_style_shadow = *b;
                true
            }
            ("bar.showFrame", ConfigValue::Bool(b)) => {
                self.bar.show_frame = *b;
                true
            }
            ("bar.frameThickness", ConfigValue::Int(n)) => {
                self.bar.frame_thickness = (*n).clamp(2, 10);
                true
            }
            ("bar.followFrameColor", ConfigValue::Bool(b)) => {
                self.bar.follow_frame_color = *b;
                true
            }
            ("bar.centerOnlyReserveFrame", ConfigValue::Bool(b)) => {
                self.bar.center_only_reserve_frame = *b;
                true
            }
            ("bar.verbose", ConfigValue::Bool(b)) => {
                self.bar.verbose = *b;
                true
            }
            ("bar.autoHide.enable", ConfigValue::Bool(b)) => {
                self.bar.auto_hide_enable = *b;
                true
            }
            ("bar.tooltips.enable", ConfigValue::Bool(b)) => {
                self.bar.tooltips.enable = *b;
                true
            }
            ("bar.tooltips.clickToShow", ConfigValue::Bool(b)) => {
                self.bar.tooltips.click_to_show = *b;
                true
            }
            ("bar.tooltips.style", ConfigValue::Str(s)) => {
                self.bar.tooltips.style = s.clone();
                true
            }
            // Background / Collage / Glass
            ("background.wallpaperPath", ConfigValue::Str(s)) => {
                self.background.wallpaper_path = s.clone();
                true
            }
            ("background.lockWall", ConfigValue::Str(s)) => {
                self.background.lock_wall = s.clone();
                true
            }
            ("background.showBlur", ConfigValue::Bool(b)) => {
                self.background.show_blur = *b;
                true
            }
            ("background.blurRadius", ConfigValue::Float(f)) => {
                self.background.blur_radius = (*f as f32).clamp(1.0, 64.0);
                true
            }
            ("background.collage.enable", ConfigValue::Bool(b)) => {
                self.background.collage.enable = *b;
                true
            }
            ("background.collage.gap", ConfigValue::Int(n)) => {
                self.background.collage.gap = (*n).clamp(0, 64);
                true
            }
            ("background.collage.margin", ConfigValue::Int(n)) => {
                self.background.collage.margin = (*n).clamp(0, 96);
                true
            }
            ("background.collage.radius", ConfigValue::Int(n)) => {
                self.background.collage.radius = (*n).clamp(0, 64);
                true
            }
            ("background.widgets.glass.enable", ConfigValue::Bool(b)) => {
                self.background.glass.enable = *b;
                true
            }
            ("background.widgets.glass.tint", ConfigValue::Str(s)) => {
                self.background.glass.tint = s.clone();
                true
            }
            ("background.widgets.glass.tintStrength", ConfigValue::Float(f)) => {
                self.background.glass.tint_strength = (*f as f32).clamp(0.0, 1.0);
                true
            }
            ("background.widgets.glass.rimWidth", ConfigValue::Float(f)) => {
                self.background.glass.rim_width = (*f as f32).clamp(0.0, 64.0);
                true
            }
            ("background.widgets.glass.pull", ConfigValue::Float(f)) => {
                self.background.glass.pull = (*f as f32).clamp(0.0, 80.0);
                true
            }
            ("background.widgets.glass.split", ConfigValue::Float(f)) => {
                self.background.glass.split = (*f as f32).clamp(0.0, 0.5);
                true
            }
            ("background.widgets.glass.haze", ConfigValue::Float(f)) => {
                self.background.glass.haze = (*f as f32).clamp(0.0, 20.0);
                true
            }
            ("background.widgets.glass.vividness", ConfigValue::Float(f)) => {
                self.background.glass.vividness = (*f as f32).clamp(0.5, 2.5);
                true
            }
            ("background.widgets.glass.sheen", ConfigValue::Float(f)) => {
                self.background.glass.sheen = (*f as f32).clamp(0.0, 1.5);
                true
            }
            ("background.widgets.clock.enable", ConfigValue::Bool(b)) => {
                self.background.clock_enable = *b;
                true
            }
            ("background.widgets.clock.style", ConfigValue::Str(s)) => {
                self.background.clock_style = s.clone();
                true
            }
            ("background.widgetsLocked", ConfigValue::Bool(b)) => {
                self.background.widgets_locked = *b;
                true
            }
            ("background.widgets.shadow", ConfigValue::Bool(b)) => {
                self.background.widgets_shadow = *b;
                true
            }
            ("background.widgets.blurWidgets", ConfigValue::Bool(b)) => {
                self.background.widgets_blur = *b;
                true
            }
            // Hyprland
            ("hyprland.general.layout", ConfigValue::Str(s)) => {
                self.hyprland.layout = s.clone();
                true
            }
            ("hyprland.general.gapsIn", ConfigValue::Int(n)) => {
                self.hyprland.gaps_in = (*n).clamp(0, 40);
                true
            }
            ("hyprland.general.gapsOut", ConfigValue::Int(n)) => {
                self.hyprland.gaps_out = (*n).clamp(0, 60);
                true
            }
            ("hyprland.general.borderSize", ConfigValue::Int(n)) => {
                self.hyprland.border_size = (*n).clamp(0, 10);
                true
            }
            ("hyprland.general.borderColor.enable", ConfigValue::Bool(b)) => {
                self.hyprland.custom_border_colors = *b;
                true
            }
            ("hyprland.decoration.rounding", ConfigValue::Int(n)) => {
                self.hyprland.rounding = (*n).clamp(0, 30);
                true
            }
            ("hyprland.decoration.blur.enabled", ConfigValue::Bool(b)) => {
                self.hyprland.blur_enabled = *b;
                true
            }
            ("hyprland.decoration.blur.size", ConfigValue::Int(n)) => {
                self.hyprland.blur_size = (*n).clamp(1, 20);
                true
            }
            ("hyprland.decoration.blur.passes", ConfigValue::Int(n)) => {
                self.hyprland.blur_passes = (*n).clamp(1, 6);
                true
            }
            ("hyprland.animations.enable", ConfigValue::Bool(b)) => {
                self.hyprland.animations_enable = *b;
                true
            }
            ("hyprland.animations.animation", ConfigValue::Str(s)) => {
                self.hyprland.animation_preset = s.clone();
                true
            }
            // Services
            ("ai.tool", ConfigValue::Str(s)) => {
                self.services.ai_tool = s.clone();
                true
            }
            ("search.sloppy", ConfigValue::Bool(b)) => {
                self.services.search_sloppy = *b;
                true
            }
            ("search.clipboardPreviewPopup", ConfigValue::Bool(b)) => {
                self.services.search_clipboard_preview = *b;
                true
            }
            ("updates.enableCheck", ConfigValue::Bool(b)) => {
                self.services.updates_enable_check = *b;
                true
            }
            ("bar.weather.enableGPS", ConfigValue::Bool(b)) => {
                self.services.weather_enable_gps = *b;
                true
            }
            ("bar.weather.useUSCS", ConfigValue::Bool(b)) => {
                self.services.weather_use_uscs = *b;
                true
            }
            ("bar.weather.city", ConfigValue::Str(s)) => {
                self.services.weather_city = s.clone();
                true
            }
            _ => false,
        }
    }

    pub fn build_bar_view(&self) -> Vec<DrawNode> {
        let b = &self.bar;
        let mut nodes = vec![
            DrawNode::Section {
                title: "Positioning & Styles".to_string(),
                icon: "view_quilt".to_string(),
            },
            DrawNode::Select {
                label: "Bar position".to_string(),
                config_path: "bar.bottom".to_string(),
                selected: b.position.as_str().to_string(),
                options: vec![
                    "top".to_string(),
                    "bottom".to_string(),
                    "left".to_string(),
                    "right".to_string(),
                ],
            },
            DrawNode::Select {
                label: "Corner style".to_string(),
                config_path: "bar.cornerStyle".to_string(),
                selected: b.corner_style.as_str().to_string(),
                options: vec![
                    "hug".to_string(),
                    "float".to_string(),
                    "rect".to_string(),
                    "m3".to_string(),
                    "m3_hug".to_string(),
                    "panel".to_string(),
                    "split_hug".to_string(),
                ],
            },
            DrawNode::Select {
                label: "Group style".to_string(),
                config_path: "bar.borderless".to_string(),
                selected: b.borderless.as_str().to_string(),
                options: vec![
                    "transparent".to_string(),
                    "pills".to_string(),
                    "separated".to_string(),
                    "segmented".to_string(),
                ],
            },
            DrawNode::Toggle {
                label: "Show Background".to_string(),
                config_path: "bar.showBackground".to_string(),
                value: b.show_background,
            },
            DrawNode::Toggle {
                label: "Float style shadow".to_string(),
                config_path: "bar.floatStyleShadow".to_string(),
                value: b.float_style_shadow,
            },
            DrawNode::Toggle {
                label: "Autohide".to_string(),
                config_path: "bar.autoHide.enable".to_string(),
                value: b.auto_hide_enable,
            },
            DrawNode::Section {
                title: "Tooltips".to_string(),
                icon: "tooltip".to_string(),
            },
            DrawNode::Toggle {
                label: "Tooltips".to_string(),
                config_path: "bar.tooltips.enable".to_string(),
                value: b.tooltips.enable,
            },
            DrawNode::Toggle {
                label: "Click to show".to_string(),
                config_path: "bar.tooltips.clickToShow".to_string(),
                value: b.tooltips.click_to_show,
            },
            DrawNode::Select {
                label: "Tooltip style".to_string(),
                config_path: "bar.tooltips.style".to_string(),
                selected: b.tooltips.style.clone(),
                options: vec!["default".to_string(), "morph".to_string()],
            },
            DrawNode::Section {
                title: "Bar layout".to_string(),
                icon: "view_column".to_string(),
            },
        ];

        for (zone, list) in [
            (BarZone::Left, &b.layout.left),
            (BarZone::Middle, &b.layout.middle),
            (BarZone::Right, &b.layout.right),
        ] {
            for (index, id) in list.iter().enumerate() {
                let info = bar_widget_by_id(id);
                nodes.push(DrawNode::WidgetChip {
                    zone,
                    index,
                    id: id.clone(),
                    name: info.map(|w| w.name).unwrap_or(id.as_str()).to_string(),
                    icon: info.map(|w| w.icon).unwrap_or("widgets").to_string(),
                });
            }
        }
        nodes
    }

    pub fn build_background_view(&self) -> Vec<DrawNode> {
        let bg = &self.background;
        vec![
            DrawNode::Section {
                title: "Wallpaper".to_string(),
                icon: "wallpaper".to_string(),
            },
            DrawNode::Text {
                label: "Wallpaper path".to_string(),
                value: bg.wallpaper_path.clone(),
            },
            DrawNode::Toggle {
                label: "Blur wall".to_string(),
                config_path: "background.showBlur".to_string(),
                value: bg.show_blur,
            },
            DrawNode::Slider {
                label: "Blur Size".to_string(),
                config_path: "background.blurRadius".to_string(),
                value: bg.blur_radius,
                min: 1.0,
                max: 64.0,
            },
            DrawNode::Section {
                title: "Collage".to_string(),
                icon: "grid_view".to_string(),
            },
            DrawNode::Toggle {
                label: "Enable collage".to_string(),
                config_path: "background.collage.enable".to_string(),
                value: bg.collage.enable,
            },
            DrawNode::SpinBox {
                label: "Collage gap".to_string(),
                config_path: "background.collage.gap".to_string(),
                value: bg.collage.gap,
                min: 0,
                max: 64,
                step: 2,
            },
            DrawNode::SpinBox {
                label: "Collage radius".to_string(),
                config_path: "background.collage.radius".to_string(),
                value: bg.collage.radius,
                min: 0,
                max: 64,
                step: 2,
            },
            DrawNode::Section {
                title: "Liquid Glass".to_string(),
                icon: "water_drop".to_string(),
            },
            DrawNode::Toggle {
                label: "Enable Liquid Glass".to_string(),
                config_path: "background.widgets.glass.enable".to_string(),
                value: bg.glass.enable,
            },
            DrawNode::Slider {
                label: "Tint strength".to_string(),
                config_path: "background.widgets.glass.tintStrength".to_string(),
                value: bg.glass.tint_strength,
                min: 0.0,
                max: 1.0,
            },
            DrawNode::Slider {
                label: "Rim width".to_string(),
                config_path: "background.widgets.glass.rimWidth".to_string(),
                value: bg.glass.rim_width,
                min: 0.0,
                max: 64.0,
            },
            DrawNode::Slider {
                label: "Pull".to_string(),
                config_path: "background.widgets.glass.pull".to_string(),
                value: bg.glass.pull,
                min: 0.0,
                max: 80.0,
            },
            DrawNode::Slider {
                label: "Haze".to_string(),
                config_path: "background.widgets.glass.haze".to_string(),
                value: bg.glass.haze,
                min: 0.0,
                max: 20.0,
            },
            DrawNode::Section {
                title: "Desktop Widgets".to_string(),
                icon: "widgets".to_string(),
            },
            DrawNode::Toggle {
                label: "Clock".to_string(),
                config_path: "background.widgets.clock.enable".to_string(),
                value: bg.clock_enable,
            },
            DrawNode::Toggle {
                label: "Quote".to_string(),
                config_path: "background.widgets.clock.quote.enable".to_string(),
                value: bg.quote_enable,
            },
            DrawNode::Toggle {
                label: "Lock widget positions".to_string(),
                config_path: "background.widgetsLocked".to_string(),
                value: bg.widgets_locked,
            },
        ]
    }

    pub fn build_hyprland_view(&self) -> Vec<DrawNode> {
        let h = &self.hyprland;
        vec![
            DrawNode::Section {
                title: "Layout (Hyprland only)".to_string(),
                icon: "select_window_2".to_string(),
            },
            DrawNode::Select {
                label: "Tiling Layout".to_string(),
                config_path: "hyprland.general.layout".to_string(),
                selected: h.layout.clone(),
                options: vec![
                    "dwindle".to_string(),
                    "master".to_string(),
                    "scrolling".to_string(),
                ],
            },
            DrawNode::SpinBox {
                label: "Gaps In".to_string(),
                config_path: "hyprland.general.gapsIn".to_string(),
                value: h.gaps_in,
                min: 0,
                max: 40,
                step: 1,
            },
            DrawNode::SpinBox {
                label: "Gaps Out".to_string(),
                config_path: "hyprland.general.gapsOut".to_string(),
                value: h.gaps_out,
                min: 0,
                max: 60,
                step: 1,
            },
            DrawNode::SpinBox {
                label: "Border Size".to_string(),
                config_path: "hyprland.general.borderSize".to_string(),
                value: h.border_size,
                min: 0,
                max: 10,
                step: 1,
            },
            DrawNode::Toggle {
                label: "Custom border colors".to_string(),
                config_path: "hyprland.general.borderColor.enable".to_string(),
                value: h.custom_border_colors,
            },
            DrawNode::Section {
                title: "Visual & Aesthetics".to_string(),
                icon: "blur_on".to_string(),
            },
            DrawNode::SpinBox {
                label: "Window Rounding".to_string(),
                config_path: "hyprland.decoration.rounding".to_string(),
                value: h.rounding,
                min: 0,
                max: 30,
                step: 1,
            },
            DrawNode::Toggle {
                label: "Blur".to_string(),
                config_path: "hyprland.decoration.blur.enabled".to_string(),
                value: h.blur_enabled,
            },
            DrawNode::SpinBox {
                label: "Blur Size".to_string(),
                config_path: "hyprland.decoration.blur.size".to_string(),
                value: h.blur_size,
                min: 1,
                max: 20,
                step: 1,
            },
            DrawNode::SpinBox {
                label: "Blur Passes".to_string(),
                config_path: "hyprland.decoration.blur.passes".to_string(),
                value: h.blur_passes,
                min: 1,
                max: 6,
                step: 1,
            },
            DrawNode::Section {
                title: "Animations".to_string(),
                icon: "animation".to_string(),
            },
            DrawNode::Toggle {
                label: "Enable".to_string(),
                config_path: "hyprland.animations.enable".to_string(),
                value: h.animations_enable,
            },
            DrawNode::Select {
                label: "Presets".to_string(),
                config_path: "hyprland.animations.animation".to_string(),
                selected: h.animation_preset.clone(),
                options: vec![
                    "fast".to_string(),
                    "normal".to_string(),
                    "niri".to_string(),
                ],
            },
        ]
    }

    pub fn build_services_view(&self) -> Vec<DrawNode> {
        let s = &self.services;
        vec![
            DrawNode::Section {
                title: "AI".to_string(),
                icon: "smart_toy".to_string(),
            },
            DrawNode::Select {
                label: "AI tool mode".to_string(),
                config_path: "ai.tool".to_string(),
                selected: s.ai_tool.clone(),
                options: vec![
                    "functions".to_string(),
                    "search".to_string(),
                    "none".to_string(),
                ],
            },
            DrawNode::Section {
                title: "Search & Omni-search".to_string(),
                icon: "search".to_string(),
            },
            DrawNode::Toggle {
                label: "Sloppy (Levenshtein) search".to_string(),
                config_path: "search.sloppy".to_string(),
                value: s.search_sloppy,
            },
            DrawNode::Toggle {
                label: "Clipboard preview popups".to_string(),
                config_path: "search.clipboardPreviewPopup".to_string(),
                value: s.search_clipboard_preview,
            },
            DrawNode::Toggle {
                label: "File & folder search (/)".to_string(),
                config_path: "search.omni.enableFileSearch".to_string(),
                value: s.omni_file_search,
            },
            DrawNode::Section {
                title: "Updates & Weather".to_string(),
                icon: "cloud".to_string(),
            },
            DrawNode::Toggle {
                label: "Enable update checks".to_string(),
                config_path: "updates.enableCheck".to_string(),
                value: s.updates_enable_check,
            },
            DrawNode::Toggle {
                label: "Enable GPS based location".to_string(),
                config_path: "bar.weather.enableGPS".to_string(),
                value: s.weather_enable_gps,
            },
            DrawNode::Toggle {
                label: "Fahrenheit unit".to_string(),
                config_path: "bar.weather.useUSCS".to_string(),
                value: s.weather_use_uscs,
            },
        ]
    }
}
