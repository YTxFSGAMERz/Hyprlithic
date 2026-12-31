//! Bar configuration schema (all 84 `bar.*` keys + related `appearance.*` & `glass.*` keys),
//! `WidgetId` registry, and `Appearance.qml`-faithful theme token derivation.

#![allow(dead_code)]

use crate::bar::types::{Rgba, clamp01, mix_color, soften_for_oled, solve_overlay_color, transparentize};

/// Bar `cornerStyle` enum (`Config.qml:460`). Active `config.json` uses `SplitHug (6)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum CornerStyle {
    Hug = 0,
    Float = 1,
    PlainRect = 2,
    Material = 3,
    MaterialHug = 4,
    Panel = 5,
    #[default]
    SplitHug = 6,
}

impl CornerStyle {
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Hug,
            1 => Self::Float,
            2 => Self::PlainRect,
            3 => Self::Material,
            4 => Self::MaterialHug,
            5 => Self::Panel,
            _ => Self::SplitHug,
        }
    }

    pub const fn is_material(self) -> bool {
        matches!(self, Self::Material | Self::MaterialHug)
    }

    pub const fn is_material_hug(self) -> bool {
        matches!(self, Self::MaterialHug)
    }

    pub const fn is_split_hug(self) -> bool {
        matches!(self, Self::SplitHug)
    }

    pub const fn has_tabs(self) -> bool {
        matches!(self, Self::MaterialHug | Self::SplitHug)
    }

    pub const fn use_tab_wrapper(self) -> bool {
        matches!(self, Self::Material | Self::MaterialHug | Self::SplitHug)
    }

    pub const fn is_panel(self) -> bool {
        matches!(self, Self::Panel)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderlessMode {
    #[default]
    Pills,
    Separated,
    Segmented,
    Transparent,
}

impl BorderlessMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pills => "pills",
            Self::Separated => "separated",
            Self::Segmented => "segmented",
            Self::Transparent => "transparent",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "separated" => Self::Separated,
            "segmented" => Self::Segmented,
            "transparent" => Self::Transparent,
            _ => Self::Pills,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TooltipStyle {
    Default,
    #[default]
    Morph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DividerStyle {
    #[default]
    Rect,
    Dot,
    Space,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResourceStyle {
    #[default]
    Filled,
    Outline,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatteryStyle {
    #[default]
    Bar,
    Ring,
    Icon,
    Number,
    Ios,
    Macos,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceStyle {
    #[default]
    Default,
    Gnome,
    Dots,
    Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceIndicatorStyle {
    #[default]
    Dot,
    Icon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualizerStyle {
    #[default]
    Dots,
    Wave,
    None,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WidgetStyleOverride {
    pub mode: String,
    pub widget: String,
    pub color: Option<String>,
    pub border_color: Option<String>,
    pub radius: Option<f32>,
    pub padding: Option<f32>,
    pub border_width: Option<f32>,
}

impl WidgetStyleOverride {
    pub fn is_empty(&self) -> bool {
        self.color.is_none()
            && self.border_color.is_none()
            && self.radius.is_none()
            && self.padding.is_none()
            && self.border_width.is_none()
    }
}

/// All bar widget identifiers. `docktoPanel` was removed by user request and maps to `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    LauncherButton,
    LeftSidebarButton,
    Workspaces,
    ActiveWindow,
    ClockWidget,
    Resources,
    NetworkSpeed,
    BatteryIndicator,
    Bluetooth,
    SystemIcons,
    SysTray,
    Media,
    AiUsage,
    WeatherBar,
    UpdatesCount,
    UtilButtons,
    LiveWallpaper,
    Visualizer,
    HyprlandXkbIndicator,
    NotificationUnreadCount,
    Avatar,
    PowerButton,
    Divisor,
    DynamicIsland,
}

impl WidgetId {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "launcherButton" => Some(Self::LauncherButton),
            "leftSidebarButton" => Some(Self::LeftSidebarButton),
            "workspaces" => Some(Self::Workspaces),
            "activeWindow" => Some(Self::ActiveWindow),
            "clockWidget" => Some(Self::ClockWidget),
            "resources" => Some(Self::Resources),
            "networkSpeed" => Some(Self::NetworkSpeed),
            "batteryIndicator" => Some(Self::BatteryIndicator),
            "bluetooth" => Some(Self::Bluetooth),
            "systemIcons" => Some(Self::SystemIcons),
            "sysTray" => Some(Self::SysTray),
            "media" => Some(Self::Media),
            "aiUsage" => Some(Self::AiUsage),
            "weatherBar" => Some(Self::WeatherBar),
            "updatesCount" => Some(Self::UpdatesCount),
            "utilButtons" => Some(Self::UtilButtons),
            "liveWallpaper" => Some(Self::LiveWallpaper),
            "visualizer" => Some(Self::Visualizer),
            "hyprlandXkbIndicator" => Some(Self::HyprlandXkbIndicator),
            "notificationUnreadCount" => Some(Self::NotificationUnreadCount),
            "avatar" => Some(Self::Avatar),
            "powerButton" => Some(Self::PowerButton),
            "divisor" => Some(Self::Divisor),
            "dynamicIsland" => Some(Self::DynamicIsland),
            "docktoPanel" => None,
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LauncherButton => "launcherButton",
            Self::LeftSidebarButton => "leftSidebarButton",
            Self::Workspaces => "workspaces",
            Self::ActiveWindow => "activeWindow",
            Self::ClockWidget => "clockWidget",
            Self::Resources => "resources",
            Self::NetworkSpeed => "networkSpeed",
            Self::BatteryIndicator => "batteryIndicator",
            Self::Bluetooth => "bluetooth",
            Self::SystemIcons => "systemIcons",
            Self::SysTray => "sysTray",
            Self::Media => "media",
            Self::AiUsage => "aiUsage",
            Self::WeatherBar => "weatherBar",
            Self::UpdatesCount => "updatesCount",
            Self::UtilButtons => "utilButtons",
            Self::LiveWallpaper => "liveWallpaper",
            Self::Visualizer => "visualizer",
            Self::HyprlandXkbIndicator => "hyprlandXkbIndicator",
            Self::NotificationUnreadCount => "notificationUnreadCount",
            Self::Avatar => "avatar",
            Self::PowerButton => "powerButton",
            Self::Divisor => "divisor",
            Self::DynamicIsland => "dynamicIsland",
        }
    }

    /// Widgets that handle right-click themselves emit style editor on right-hold instead.
    pub const fn right_click_free(self) -> bool {
        !matches!(
            self,
            Self::UpdatesCount
                | Self::WeatherBar
                | Self::Bluetooth
                | Self::Workspaces
                | Self::SysTray
                | Self::Media
        )
    }

    pub const fn paints_material_pill(self, is_material: bool) -> bool {
        if !is_material {
            return false;
        }
        !matches!(
            self,
            Self::Workspaces
                | Self::Divisor
                | Self::PowerButton
                | Self::LeftSidebarButton
                | Self::ActiveWindow
                | Self::DynamicIsland
                | Self::Avatar
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarLayoutsConfig {
    pub left_layout: Vec<String>,
    pub middle_layout: Vec<String>,
    pub right_layout: Vec<String>,
}

impl Default for BarLayoutsConfig {
    /// Active `config/hyprlithic/config.json` layout.
    fn default() -> Self {
        Self {
            left_layout: vec![
                "launcherButton".into(),
                "workspaces".into(),
                "activeWindow".into(),
            ],
            middle_layout: vec!["clockWidget".into(), "resources".into()],
            right_layout: vec![
                "utilButtons".into(),
                "sysTray".into(),
                "liveWallpaper".into(),
                "systemIcons".into(),
                "powerButton".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarAutoHideConfig {
    pub enable: bool,
    pub hover_region_width: f32,
    pub push_windows: bool,
    pub show_when_pressing_super_enable: bool,
    pub show_when_pressing_super_delay_ms: u64,
}

impl Default for BarAutoHideConfig {
    fn default() -> Self {
        Self {
            enable: false,
            hover_region_width: 2.0,
            push_windows: false,
            show_when_pressing_super_enable: true,
            show_when_pressing_super_delay_ms: 140,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarAiUsageConfig {
    pub claude_enabled: bool,
    pub codex_enabled: bool,
    pub token_limit: u64,
    pub update_interval_s: u64,
}

impl Default for BarAiUsageConfig {
    fn default() -> Self {
        Self {
            claude_enabled: true,
            codex_enabled: true,
            token_limit: 1_000_000,
            update_interval_s: 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarBatteryConfig {
    pub show_charging: bool,
    pub show_percentage: bool,
    pub style: BatteryStyle,
}

impl Default for BarBatteryConfig {
    fn default() -> Self {
        Self {
            show_charging: true,
            show_percentage: true,
            style: BatteryStyle::Bar,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarDividerConfig {
    pub spacing: f32,
    pub style: DividerStyle,
}

impl Default for BarDividerConfig {
    fn default() -> Self {
        Self {
            spacing: 20.0,
            style: DividerStyle::Rect,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarDynamicIslandConfig {
    pub left_widget: String,
    pub right_widget: String,
    pub show_media_controls: bool,
    pub visualizer_style: VisualizerStyle,
}

impl Default for BarDynamicIslandConfig {
    fn default() -> Self {
        Self {
            left_widget: "none".into(),
            right_widget: "none".into(),
            show_media_controls: false,
            visualizer_style: VisualizerStyle::Dots,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarMediaConfig {
    pub always_visible: bool,
    pub max_width: f32,
    pub min_width: f32,
    pub only_title: bool,
    pub preferred_player: String,
    pub show_lyrics: bool,
}

impl Default for BarMediaConfig {
    fn default() -> Self {
        Self {
            always_visible: false,
            max_width: 280.0,
            min_width: 100.0,
            only_title: false,
            preferred_player: String::new(),
            show_lyrics: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarResourcesConfig {
    pub always_show_battery: bool,
    pub always_show_cpu: bool,
    pub always_show_cpu_temp: bool,
    pub always_show_dgpu: bool,
    pub always_show_disk: bool,
    pub always_show_igpu: bool,
    pub always_show_network: bool,
    pub always_show_ram: bool,
    pub always_show_swap: bool,
    pub cpu_warning_threshold: u8,
    pub memory_warning_threshold: u8,
    pub show_value: bool,
    pub style: ResourceStyle,
    pub swap_warning_threshold: u8,
}

impl Default for BarResourcesConfig {
    fn default() -> Self {
        Self {
            always_show_battery: true,
            always_show_cpu: true,
            always_show_cpu_temp: true,
            always_show_dgpu: true,
            always_show_disk: true,
            always_show_igpu: true,
            always_show_network: true,
            always_show_ram: true,
            always_show_swap: true,
            cpu_warning_threshold: 90,
            memory_warning_threshold: 95,
            show_value: true,
            style: ResourceStyle::Filled,
            swap_warning_threshold: 85,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarTooltipsConfig {
    pub click_to_show: bool,
    pub enable: bool,
    pub style: TooltipStyle,
}

impl Default for BarTooltipsConfig {
    fn default() -> Self {
        Self {
            click_to_show: true,
            enable: true,
            style: TooltipStyle::Morph,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarUtilButtonsConfig {
    pub is_recording: bool,
    pub show_color_picker: bool,
    pub show_dark_mode_toggle: bool,
    pub show_keyboard_toggle: bool,
    pub show_mic_toggle: bool,
    pub show_performance_profile_toggle: bool,
    pub show_screen_record: bool,
    pub show_screen_snip: bool,
    pub show_wallpaper_toggle: bool,
}

impl Default for BarUtilButtonsConfig {
    fn default() -> Self {
        Self {
            is_recording: false,
            show_color_picker: true,
            show_dark_mode_toggle: true,
            show_keyboard_toggle: true,
            show_mic_toggle: true,
            show_performance_profile_toggle: true,
            show_screen_record: true,
            show_screen_snip: true,
            show_wallpaper_toggle: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarWeatherConfig {
    pub city: String,
    pub enable: bool,
    pub enable_gps: bool,
    pub fetch_interval_min: u32,
    pub use_uscs: bool,
}

impl Default for BarWeatherConfig {
    fn default() -> Self {
        Self {
            city: String::new(),
            enable: false,
            enable_gps: true,
            fetch_interval_min: 10,
            use_uscs: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarWorkspacesConfig {
    pub always_show_numbers: bool,
    pub indicator_style: WorkspaceIndicatorStyle,
    pub monochrome_icons: bool,
    pub number_map: Vec<String>,
    pub show_app_icons: bool,
    pub show_number_delay_ms: u64,
    pub shown: usize,
    pub style: WorkspaceStyle,
    pub use_nerd_font: bool,
}

impl Default for BarWorkspacesConfig {
    fn default() -> Self {
        Self {
            always_show_numbers: true,
            indicator_style: WorkspaceIndicatorStyle::Dot,
            monochrome_icons: true,
            number_map: vec!["1".into(), "2".into()],
            show_app_icons: false,
            show_number_delay_ms: 300,
            shown: 10,
            style: WorkspaceStyle::Default,
            use_nerd_font: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlassConfig {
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

impl Default for GlassConfig {
    fn default() -> Self {
        Self {
            enable: true,
            tint: "transparent".into(),
            tint_strength: 0.08,
            rim_width: 18.0,
            pull: 32.0,
            split: 0.08,
            haze: 2.0,
            vividness: 1.35,
            sheen: 0.78,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceConfig {
    pub extra_background_tint: bool,
    pub smart_theme: bool,
    pub theme_mode: String,
    pub ui_background: String,
    pub transparency_enable: bool,
    pub transparency_automatic: bool,
    pub background_transparency: f32,
    pub content_transparency: f32,
    pub font_main: String,
    pub font_numbers: String,
    pub font_title: String,
    pub font_expressive: String,
    pub font_icon_nerd: String,
    pub font_monospace: String,
    pub font_reading: String,
    pub font_icon_material: String,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            extra_background_tint: true,
            smart_theme: true,
            theme_mode: "smart".into(),
            ui_background: "themed".into(),
            transparency_enable: true,
            transparency_automatic: true,
            background_transparency: 0.11589096,
            content_transparency: 0.57,
            font_main: "Google Sans Flex".into(),
            font_numbers: "Google Sans Flex".into(),
            font_title: "Google Sans Flex".into(),
            font_expressive: "Space Grotesk".into(),
            font_icon_nerd: "JetBrains Mono NF".into(),
            font_monospace: "JetBrains Mono NF".into(),
            font_reading: "Readex Pro".into(),
            font_icon_material: "Material Symbols Lite".into(),
        }
    }
}

/// Complete bar configuration mirroring `config/hyprlithic/config.json` active values.
#[derive(Debug, Clone, PartialEq)]
pub struct BarConfig {
    pub ai_usage: BarAiUsageConfig,
    pub auto_hide: BarAutoHideConfig,
    pub battery: BarBatteryConfig,
    pub borderless: BorderlessMode,
    pub bottom: bool,
    pub center_only_reserve_frame: bool,
    pub corner_style: CornerStyle,
    pub divider: BarDividerConfig,
    pub dynamic_island: BarDynamicIslandConfig,
    pub float_style_shadow: bool,
    pub follow_frame_color: bool,
    pub frame_color: String,
    pub frame_thickness: f32,
    pub group_color: String,
    pub notifications_show_unread_count: bool,
    pub layouts: BarLayoutsConfig,
    pub media: BarMediaConfig,
    pub resources: BarResourcesConfig,
    pub screen_list: Vec<String>,
    pub show_background: bool,
    pub show_frame: bool,
    pub tooltips: BarTooltipsConfig,
    pub top_left_icon: String,
    pub util_buttons: BarUtilButtonsConfig,
    pub verbose: bool,
    pub vertical: bool,
    pub weather: BarWeatherConfig,
    pub widget_styles: Vec<WidgetStyleOverride>,
    pub workspaces: BarWorkspacesConfig,
    pub glass: GlassConfig,
    pub appearance: AppearanceConfig,
    pub time_show_date: bool,
    pub tray_monochrome_icons: bool,
    pub hyprland_gaps_out: f32,
    pub dead_pixel_workaround: bool,
    pub corner_open_bottom: bool,
    pub corner_open_width: f32,
    pub corner_open_height: f32,
    pub distro_icon: String,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            ai_usage: BarAiUsageConfig::default(),
            auto_hide: BarAutoHideConfig::default(),
            battery: BarBatteryConfig::default(),
            borderless: BorderlessMode::Pills,
            bottom: false,
            center_only_reserve_frame: false,
            corner_style: CornerStyle::SplitHug,
            divider: BarDividerConfig::default(),
            dynamic_island: BarDynamicIslandConfig::default(),
            float_style_shadow: true,
            follow_frame_color: false,
            frame_color: "black".into(),
            frame_thickness: 10.0,
            group_color: "layer1".into(),
            notifications_show_unread_count: false,
            layouts: BarLayoutsConfig::default(),
            media: BarMediaConfig::default(),
            resources: BarResourcesConfig::default(),
            screen_list: Vec::new(),
            show_background: true,
            show_frame: false,
            tooltips: BarTooltipsConfig::default(),
            top_left_icon: "spark".into(),
            util_buttons: BarUtilButtonsConfig::default(),
            verbose: true,
            vertical: false,
            weather: BarWeatherConfig::default(),
            widget_styles: Vec::new(),
            workspaces: BarWorkspacesConfig::default(),
            glass: GlassConfig::default(),
            appearance: AppearanceConfig::default(),
            time_show_date: true,
            tray_monochrome_icons: true,
            hyprland_gaps_out: 5.0,
            dead_pixel_workaround: false,
            corner_open_bottom: false,
            corner_open_width: 120.0,
            corner_open_height: 40.0,
            distro_icon: "google-gemini-symbolic".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRounding {
    pub unsharpen: f32,
    pub unsharpenmore: f32,
    pub verysmall: f32,
    pub small: f32,
    pub normal: f32,
    pub large: f32,
    pub verylarge: f32,
    pub full: f32,
    pub screen_rounding: f32,
    pub window_rounding: f32,
}

impl Default for BarRounding {
    fn default() -> Self {
        Self {
            unsharpen: 2.0,
            unsharpenmore: 6.0,
            verysmall: 8.0,
            small: 12.0,
            normal: 17.0,
            large: 23.0,
            verylarge: 30.0,
            full: 9999.0,
            screen_rounding: 23.0,
            window_rounding: 18.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarFontSizes {
    pub smallest: f32,
    pub smaller: f32,
    pub smallie: f32,
    pub small: f32,
    pub normal: f32,
    pub large: f32,
    pub larger: f32,
    pub huge: f32,
    pub hugeass: f32,
    pub title: f32,
}

impl Default for BarFontSizes {
    fn default() -> Self {
        Self {
            smallest: 10.0,
            smaller: 12.0,
            smallie: 13.0,
            small: 15.0,
            normal: 16.0,
            large: 17.0,
            larger: 19.0,
            huge: 22.0,
            hugeass: 23.0,
            title: 22.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarSizes {
    pub base_bar_height: f32,
    pub base_vertical_bar_width: f32,
    pub hyprland_gaps_out: f32,
    pub elevation_margin: f32,
    pub osd_width: f32,
    pub bar_center_side_module_width: f32,
    pub bar_center_side_module_width_shortened: f32,
    pub bar_center_side_module_width_hella_shortened: f32,
    pub bar_shorten_threshold: f32,
    pub bar_hella_shorten_threshold: f32,
}

impl Default for BarSizes {
    fn default() -> Self {
        Self {
            base_bar_height: 40.0,
            base_vertical_bar_width: 46.0,
            hyprland_gaps_out: 5.0,
            elevation_margin: 10.0,
            osd_width: 180.0,
            bar_center_side_module_width: 360.0,
            bar_center_side_module_width_shortened: 280.0,
            bar_center_side_module_width_hella_shortened: 190.0,
            bar_shorten_threshold: 1200.0,
            bar_hella_shorten_threshold: 1000.0,
        }
    }
}

impl BarSizes {
    /// Exact `Appearance.sizes.barHeight`: 40 default, 50 Float (1), 44 MaterialHug/Panel/SplitHug (4/5/6).
    pub fn bar_height(self, corner_style: CornerStyle) -> f32 {
        match corner_style {
            CornerStyle::Float => self.base_bar_height + self.hyprland_gaps_out * 2.0,
            CornerStyle::MaterialHug | CornerStyle::Panel | CornerStyle::SplitHug => {
                self.base_bar_height + 4.0
            }
            _ => self.base_bar_height,
        }
    }

    pub fn vertical_bar_width(self, corner_style: CornerStyle) -> f32 {
        if corner_style == CornerStyle::Float {
            self.base_vertical_bar_width + self.hyprland_gaps_out * 2.0
        } else {
            self.base_vertical_bar_width
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct M3Palette {
    pub darkmode: bool,
    pub background: Rgba,
    pub on_background: Rgba,
    pub surface: Rgba,
    pub surface_container_low: Rgba,
    pub surface_container: Rgba,
    pub surface_container_high: Rgba,
    pub surface_container_highest: Rgba,
    pub on_surface: Rgba,
    pub on_surface_variant: Rgba,
    pub inverse_surface: Rgba,
    pub inverse_on_surface: Rgba,
    pub outline: Rgba,
    pub outline_variant: Rgba,
    pub shadow: Rgba,
    pub scrim: Rgba,
    pub primary: Rgba,
    pub on_primary: Rgba,
    pub primary_container: Rgba,
    pub on_primary_container: Rgba,
    pub secondary: Rgba,
    pub on_secondary: Rgba,
    pub secondary_container: Rgba,
    pub on_secondary_container: Rgba,
    pub tertiary: Rgba,
    pub on_tertiary: Rgba,
    pub tertiary_container: Rgba,
    pub on_tertiary_container: Rgba,
    pub error: Rgba,
    pub on_error: Rgba,
    pub error_container: Rgba,
    pub on_error_container: Rgba,
    pub success: Rgba,
    pub on_success: Rgba,
}

impl Default for M3Palette {
    /// Exact dark-mode defaults from `Appearance.qml`.
    fn default() -> Self {
        let hex = |s: &str| Rgba::from_hex(s).unwrap_or(Rgba::BLACK);
        Self {
            darkmode: true,
            background: hex("#141313"),
            on_background: hex("#e6e1e1"),
            surface: hex("#141313"),
            surface_container_low: hex("#1c1b1c"),
            surface_container: hex("#201f20"),
            surface_container_high: hex("#2b2a2a"),
            surface_container_highest: hex("#363435"),
            on_surface: hex("#e6e1e1"),
            on_surface_variant: hex("#cbc5ca"),
            inverse_surface: hex("#e6e1e1"),
            inverse_on_surface: hex("#313030"),
            outline: hex("#948f94"),
            outline_variant: hex("#49464a"),
            shadow: hex("#000000"),
            scrim: hex("#000000"),
            primary: hex("#cbc4cb"),
            on_primary: hex("#322f34"),
            primary_container: hex("#2d2a2f"),
            on_primary_container: hex("#bcb6bc"),
            secondary: hex("#cac5c8"),
            on_secondary: hex("#323032"),
            secondary_container: hex("#4d4b4d"),
            on_secondary_container: hex("#ece6e9"),
            tertiary: hex("#d1c3c6"),
            on_tertiary: hex("#372e30"),
            tertiary_container: hex("#31292b"),
            on_tertiary_container: hex("#c1b4b7"),
            error: hex("#ffb4ab"),
            on_error: hex("#690005"),
            error_container: hex("#93000a"),
            on_error_container: hex("#ffdad6"),
            success: hex("#B5CCBA"),
            on_success: hex("#213528"),
        }
    }
}

/// Exact `Appearance.qml` quadratic `autoBackgroundTransparency`.
pub fn auto_background_transparency(wallpaper_vibrancy: f32, darkmode: bool) -> f32 {
    let x = clamp01(wallpaper_vibrancy);
    let y = 0.5768 * (x * x) - 0.759 * x + 0.2896;
    y.clamp(0.0, 0.22) - if darkmode { 0.0 } else { 0.12 }
}

/// Exact `Appearance.qml` `contentTransparency` formula (note auto=0.9 overrides glass=0.6).
pub fn content_transparency(automatic: bool, cfg_value: f32, glass_enable: bool) -> f32 {
    let glass: f32 = if glass_enable { 0.6 } else { 0.0 };
    let base = if automatic { 0.9 } else { cfg_value };
    glass.max(base)
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarTheme {
    pub m3: M3Palette,
    pub rounding: BarRounding,
    pub sizes: BarSizes,
    pub fonts: BarFontSizes,
    pub background_transparency: f32,
    pub content_transparency: f32,
    pub col_layer0_base: Rgba,
    pub col_layer0: Rgba,
    pub col_layer0_border: Rgba,
    pub col_layer0_hover: Rgba,
    pub col_layer0_active: Rgba,
    pub col_on_layer0: Rgba,
    pub col_layer1_base: Rgba,
    pub col_layer1: Rgba,
    pub col_layer1_hover: Rgba,
    pub col_layer1_active: Rgba,
    pub col_on_layer1: Rgba,
    pub col_on_layer1_inactive: Rgba,
    pub col_layer2: Rgba,
    pub col_on_layer2: Rgba,
    pub col_ui_background: Rgba,
    pub col_ui_popup_background: Rgba,
    pub col_surface_container: Rgba,
    pub col_surface_container_low: Rgba,
    pub col_surface_container_high: Rgba,
    pub col_surface_container_highest: Rgba,
    pub col_primary: Rgba,
    pub col_on_primary: Rgba,
    pub col_primary_container: Rgba,
    pub col_on_primary_container: Rgba,
    pub col_secondary: Rgba,
    pub col_on_secondary: Rgba,
    pub col_secondary_container: Rgba,
    pub col_on_secondary_container: Rgba,
    pub col_tertiary: Rgba,
    pub col_on_tertiary: Rgba,
    pub col_tertiary_container: Rgba,
    pub col_on_tertiary_container: Rgba,
    pub col_error: Rgba,
    pub col_on_error: Rgba,
    pub col_error_container: Rgba,
    pub col_on_error_container: Rgba,
    pub col_success: Rgba,
    pub col_tooltip: Rgba,
    pub col_on_tooltip: Rgba,
    pub col_shadow: Rgba,
    pub col_scrim: Rgba,
    pub col_subtext: Rgba,
    pub font_main: String,
    pub font_numbers: String,
    pub font_expressive: String,
    pub font_icon_material: String,
}

impl Default for BarTheme {
    fn default() -> Self {
        Self::derive(
            M3Palette::default(),
            &AppearanceConfig::default(),
            &GlassConfig::default(),
            0.35,
        )
    }
}

impl BarTheme {
    /// Derives all `Appearance.colors.*` tokens.
    /// Fixes `Appearance.qml:139-140` bug where `colLayer0Hover`/`Active` accidentally passed
    /// `contentTransparency` as a 4th arg to `mix()` leaving `transparentize()` at alpha 0.
    pub fn derive(
        m3: M3Palette,
        appearance: &AppearanceConfig,
        glass: &GlassConfig,
        wallpaper_vibrancy: f32,
    ) -> Self {
        let oled = appearance.ui_background == "oled";
        let bg_t = if appearance.transparency_enable {
            if appearance.transparency_automatic {
                auto_background_transparency(wallpaper_vibrancy, m3.darkmode)
            } else {
                appearance.background_transparency
            }
        } else {
            0.0
        };
        let content_t = content_transparency(
            appearance.transparency_automatic,
            appearance.content_transparency,
            glass.enable,
        );
        let overlay_a = clamp01(1.0 - content_t);

        let col_layer0_base = if appearance.extra_background_tint {
            mix_color(m3.background, m3.primary, 0.99)
        } else {
            m3.background
        };
        let col_layer0 = transparentize(col_layer0_base, bg_t);
        let col_on_layer0 = m3.on_background;
        let col_layer0_border = mix_color(m3.outline_variant, col_layer0, 0.4);
        // Fixed from Appearance.qml bug: preserve alpha instead of collapsing to 0.
        let col_layer0_hover = transparentize(mix_color(col_layer0, col_on_layer0, 0.90), content_t);
        let col_layer0_active = transparentize(mix_color(col_layer0, col_on_layer0, 0.80), content_t);

        let col_layer1_base = m3.surface_container_low;
        let col_layer1 = solve_overlay_color(col_layer0_base, col_layer1_base, overlay_a);
        let col_on_layer1 = m3.on_surface;
        let col_on_layer1_inactive = mix_color(col_on_layer1, col_layer1, 0.45);
        let col_layer1_hover = transparentize(mix_color(col_layer1, col_on_layer1, 0.92), content_t);
        let col_layer1_active = transparentize(mix_color(col_layer1, col_on_layer1, 0.85), content_t);

        let col_layer2 = solve_overlay_color(col_layer1_base, m3.surface_container, overlay_a);
        let col_on_layer2 = m3.on_surface;

        let col_ui_background = if oled {
            transparentize(Rgba::BLACK, bg_t)
        } else {
            col_layer0
        };
        let col_ui_popup_background = if oled { Rgba::BLACK } else { col_layer1_base };

        let col_primary = if glass.enable {
            transparentize(m3.primary, 0.1)
        } else {
            m3.primary
        };

        let col_primary_container = soften_for_oled(m3.primary_container, oled);
        let col_secondary_container = soften_for_oled(m3.secondary_container, oled);
        let col_tertiary_container = soften_for_oled(m3.tertiary_container, oled);

        Self {
            m3,
            rounding: BarRounding::default(),
            sizes: BarSizes::default(),
            fonts: BarFontSizes::default(),
            background_transparency: bg_t,
            content_transparency: content_t,
            col_layer0_base,
            col_layer0,
            col_layer0_border,
            col_layer0_hover,
            col_layer0_active,
            col_on_layer0,
            col_layer1_base,
            col_layer1,
            col_layer1_hover,
            col_layer1_active,
            col_on_layer1,
            col_on_layer1_inactive,
            col_layer2,
            col_on_layer2,
            col_ui_background,
            col_ui_popup_background,
            col_surface_container: m3.surface_container,
            col_surface_container_low: m3.surface_container_low,
            col_surface_container_high: m3.surface_container_high,
            col_surface_container_highest: m3.surface_container_highest,
            col_primary,
            col_on_primary: m3.on_primary,
            col_primary_container,
            col_on_primary_container: m3.on_primary_container,
            col_secondary: m3.secondary,
            col_on_secondary: m3.on_secondary,
            col_secondary_container,
            col_on_secondary_container: m3.on_secondary_container,
            col_tertiary: m3.tertiary,
            col_on_tertiary: m3.on_tertiary,
            col_tertiary_container,
            col_on_tertiary_container: m3.on_tertiary_container,
            col_error: m3.error,
            col_on_error: m3.on_error,
            col_error_container: m3.error_container,
            col_on_error_container: m3.on_error_container,
            col_success: m3.success,
            col_tooltip: m3.inverse_surface,
            col_on_tooltip: m3.inverse_on_surface,
            col_shadow: transparentize(m3.shadow, 0.7),
            col_scrim: transparentize(m3.scrim, 0.5),
            col_subtext: m3.on_surface_variant,
            font_main: appearance.font_main.clone(),
            font_numbers: appearance.font_numbers.clone(),
            font_expressive: appearance.font_expressive.clone(),
            font_icon_material: appearance.font_icon_material.clone(),
        }
    }

    pub fn get_color_from_name(&self, name: &str) -> Rgba {
        match name {
            "primary" => self.col_primary,
            "secondary" => self.col_secondary,
            "tertiary" => self.col_tertiary,
            "primaryContainer" => self.col_primary_container,
            "secondaryContainer" => self.col_secondary_container,
            "tertiaryContainer" => self.col_tertiary_container,
            "layer0" => self.col_layer0,
            "layer1" => self.col_layer1,
            "layer0Border" => self.col_layer0_border,
            "black" => Rgba::BLACK,
            _ => self.col_primary_container,
        }
    }

    pub fn resolve_color_name(&self, name: &str) -> Option<Rgba> {
        match name {
            "transparent" => Some(Rgba::TRANSPARENT),
            "layer0" => Some(self.col_layer0),
            "layer1" => Some(self.col_layer1),
            "layer2" => Some(self.col_layer2),
            "layer0Border" => Some(self.col_layer0_border),
            "surfaceContainer" => Some(self.col_surface_container),
            "primary" => Some(self.col_primary),
            "onPrimary" => Some(self.col_on_primary),
            "primaryContainer" => Some(self.col_primary_container),
            "onPrimaryContainer" => Some(self.col_on_primary_container),
            "secondary" => Some(self.col_secondary),
            "onSecondary" => Some(self.col_on_secondary),
            "secondaryContainer" => Some(self.col_secondary_container),
            "onSecondaryContainer" => Some(self.col_on_secondary_container),
            "tertiary" => Some(self.col_tertiary),
            "onTertiary" => Some(self.col_on_tertiary),
            "tertiaryContainer" => Some(self.col_tertiary_container),
            "onTertiaryContainer" => Some(self.col_on_tertiary_container),
            "error" => Some(self.col_error),
            "onError" => Some(self.col_on_error),
            "errorContainer" => Some(self.col_error_container),
            "onErrorContainer" => Some(self.col_on_error_container),
            "onLayer0" => Some(self.col_on_layer0),
            "onLayer1" => Some(self.col_on_layer1),
            "onSurface" => Some(self.m3.on_surface),
            "black" => Some(Rgba::BLACK),
            _ => None,
        }
    }

    pub fn on_color_for_override(&self, color_name: &str) -> Rgba {
        let on_name = match color_name {
            "surfaceContainer" => "onSurface".to_string(),
            "onError" => "error".to_string(),
            "onLayer0" => "layer0".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("on{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        };
        self.resolve_color_name(&on_name)
            .unwrap_or(self.col_on_layer1)
    }

    /// Smart light-mode glass text override matching `BarGroup.qml`: forces `#111111` on light wallpapers.
    pub fn bar_content_color(
        &self,
        style_color: Option<&str>,
        glass_enabled: bool,
        smart_mode: bool,
        wallpaper_is_light: bool,
        default_color: Rgba,
    ) -> (Rgba, bool) {
        let has_override = matches!(style_color, Some(c) if c != "transparent" && !c.is_empty());
        if !has_override && glass_enabled && smart_mode && wallpaper_is_light {
            return (Rgba::from_hex("#111111").unwrap(), true);
        }
        if has_override && let Some(name) = style_color {
            return (self.on_color_for_override(name), true);
        }
        (default_color, false)
    }

    /// Smart light-mode glass contrast for popups matching `StyledPopup.qml`.
    pub fn popup_fg_colors(&self, has_captured_window: bool) -> (Rgba, Rgba) {
        if has_captured_window && !self.m3.darkmode {
            (
                Rgba::WHITE,
                Rgba::from_hex("#D0D0D8").unwrap_or(Rgba::WHITE),
            )
        } else {
            (self.col_on_layer1, self.m3.on_surface_variant)
        }
    }

    /// Exact `FrostedGlass.qml` wash color/opacity computation.
    pub fn glass_wash(&self, glass: &GlassConfig, smart_mode: bool, fallback_tint: Rgba) -> Rgba {
        let tint_override = glass.tint != "transparent" && !glass.tint.is_empty();
        let smart_contrast = smart_mode && !tint_override && fallback_tint.a <= 0.0;
        let color = if tint_override {
            self.get_color_from_name(&glass.tint)
        } else if smart_contrast {
            self.col_layer0_base
        } else {
            fallback_tint
        };
        let opacity = if tint_override {
            glass.tint_strength
        } else if smart_contrast {
            0.04
        } else {
            fallback_tint.a
        };
        color.with_alpha(opacity)
    }
}
