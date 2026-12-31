//! Full typed schema for `~/.config/hyprlithic/config.json`.
//!
//! Defaults match `config/hyprlithic/config.json` (and `spec-bar.md` §5 for any
//! `bar.resources.alwaysShow*` keys omitted in the rewrite worktree copy).
//! `ConfigDocument` preserves the original ordered JSON DOM so every unknown
//! top-level or nested key survives atomic writes losslessly.

use crate::atomic_write;
use crate::json::JsonValue;
use std::fs;
use std::path::Path;

fn b(obj: &JsonValue, k: &str, d: bool) -> bool {
    obj.get_bool(k).unwrap_or(d)
}
fn i(obj: &JsonValue, k: &str, d: i64) -> i64 {
    obj.get_i64(k).unwrap_or(d)
}
fn u(obj: &JsonValue, k: &str, d: u64) -> u64 {
    obj.get_u64(k).unwrap_or(d)
}
fn f(obj: &JsonValue, k: &str, d: f64) -> f64 {
    obj.get_f64(k).unwrap_or(d)
}
fn s(obj: &JsonValue, k: &str, d: &str) -> String {
    obj.get_str(k).map(str::to_string).unwrap_or_else(|| d.to_string())
}
fn sv(obj: &JsonValue, k: &str, d: &[&str]) -> Vec<String> {
    obj.get_string_vec(k)
        .unwrap_or_else(|| d.iter().map(|x| (*x).to_string()).collect())
}
fn child<'a>(obj: &'a JsonValue, k: &str) -> &'a JsonValue {
    static EMPTY: JsonValue = JsonValue::Null;
    obj.get(k).unwrap_or(&EMPTY)
}

// ---------------------------------------------------------------------------
// appearance.* (36 leaf keys)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceFontsConfig {
    pub expressive: String,
    pub icon_nerd: String,
    pub main: String,
    pub monospace: String,
    pub numbers: String,
    pub reading: String,
    pub title: String,
}

impl Default for AppearanceFontsConfig {
    fn default() -> Self {
        Self {
            expressive: "Space Grotesk".into(),
            icon_nerd: "JetBrains Mono NF".into(),
            main: "Google Sans Flex".into(),
            monospace: "JetBrains Mono NF".into(),
            numbers: "Google Sans Flex".into(),
            reading: "Readex Pro".into(),
            title: "Google Sans Flex".into(),
        }
    }
}

impl AppearanceFontsConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            expressive: s(v, "expressive", &d.expressive),
            icon_nerd: s(v, "iconNerd", &d.icon_nerd),
            main: s(v, "main", &d.main),
            monospace: s(v, "monospace", &d.monospace),
            numbers: s(v, "numbers", &d.numbers),
            reading: s(v, "reading", &d.reading),
            title: s(v, "title", &d.title),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("expressive", JsonValue::from_str_val(&self.expressive));
        v.set_key("iconNerd", JsonValue::from_str_val(&self.icon_nerd));
        v.set_key("main", JsonValue::from_str_val(&self.main));
        v.set_key("monospace", JsonValue::from_str_val(&self.monospace));
        v.set_key("numbers", JsonValue::from_str_val(&self.numbers));
        v.set_key("reading", JsonValue::from_str_val(&self.reading));
        v.set_key("title", JsonValue::from_str_val(&self.title));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceIconsConfig {
    pub dark_variant: String,
    pub dynamic_color: bool,
    pub follow_scheme: bool,
    pub keep_generated: u64,
    pub light_variant: String,
    pub prevent_breeze_override: bool,
    pub theme: String,
}

impl Default for AppearanceIconsConfig {
    fn default() -> Self {
        Self {
            dark_variant: String::new(),
            dynamic_color: true,
            follow_scheme: true,
            keep_generated: 6,
            light_variant: String::new(),
            prevent_breeze_override: true,
            theme: "breeze-dark".into(),
        }
    }
}

impl AppearanceIconsConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            dark_variant: s(v, "darkVariant", &d.dark_variant),
            dynamic_color: b(v, "dynamicColor", d.dynamic_color),
            follow_scheme: b(v, "followScheme", d.follow_scheme),
            keep_generated: u(v, "keepGenerated", d.keep_generated),
            light_variant: s(v, "lightVariant", &d.light_variant),
            prevent_breeze_override: b(v, "preventBreezeOverride", d.prevent_breeze_override),
            theme: s(v, "theme", &d.theme),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("darkVariant", JsonValue::from_str_val(&self.dark_variant));
        v.set_key("dynamicColor", JsonValue::from_bool(self.dynamic_color));
        v.set_key("followScheme", JsonValue::from_bool(self.follow_scheme));
        v.set_key("keepGenerated", JsonValue::from_u64(self.keep_generated));
        v.set_key("lightVariant", JsonValue::from_str_val(&self.light_variant));
        v.set_key("preventBreezeOverride", JsonValue::from_bool(self.prevent_breeze_override));
        v.set_key("theme", JsonValue::from_str_val(&self.theme));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppearancePaletteConfig {
    pub accent_color: String,
    pub named_scheme: String,
    pub named_scheme_primary: String,
    pub named_scheme_secondary: String,
    pub palette_type: String,
}

impl Default for AppearancePaletteConfig {
    fn default() -> Self {
        Self {
            accent_color: String::new(),
            named_scheme: String::new(),
            named_scheme_primary: String::new(),
            named_scheme_secondary: String::new(),
            palette_type: "auto".into(),
        }
    }
}

impl AppearancePaletteConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            accent_color: s(v, "accentColor", &d.accent_color),
            named_scheme: s(v, "namedScheme", &d.named_scheme),
            named_scheme_primary: s(v, "namedSchemePrimary", &d.named_scheme_primary),
            named_scheme_secondary: s(v, "namedSchemeSecondary", &d.named_scheme_secondary),
            palette_type: s(v, "type", &d.palette_type),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("accentColor", JsonValue::from_str_val(&self.accent_color));
        v.set_key("namedScheme", JsonValue::from_str_val(&self.named_scheme));
        v.set_key("namedSchemePrimary", JsonValue::from_str_val(&self.named_scheme_primary));
        v.set_key("namedSchemeSecondary", JsonValue::from_str_val(&self.named_scheme_secondary));
        v.set_key("type", JsonValue::from_str_val(&self.palette_type));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransparencyConfig {
    pub automatic: bool,
    pub background_transparency: f64,
    pub content_transparency: f64,
    pub enable: bool,
}

impl Default for TransparencyConfig {
    fn default() -> Self {
        Self {
            automatic: true,
            background_transparency: 0.11589095744680851,
            content_transparency: 0.57,
            enable: true,
        }
    }
}

impl TransparencyConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            automatic: b(v, "automatic", d.automatic),
            background_transparency: f(v, "backgroundTransparency", d.background_transparency),
            content_transparency: f(v, "contentTransparency", d.content_transparency),
            enable: b(v, "enable", d.enable),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("automatic", JsonValue::from_bool(self.automatic));
        v.set_key(
            "backgroundTransparency",
            JsonValue::from_f64(self.background_transparency),
        );
        v.set_key(
            "contentTransparency",
            JsonValue::from_f64(self.content_transparency),
        );
        v.set_key("enable", JsonValue::from_bool(self.enable));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TerminalGenerationProps {
    pub force_dark_mode: bool,
    pub harmonize_threshold: f64,
    pub harmony: f64,
    pub term_fg_boost: f64,
}

impl Default for TerminalGenerationProps {
    fn default() -> Self {
        Self {
            force_dark_mode: false,
            harmonize_threshold: 100.0,
            harmony: 0.6,
            term_fg_boost: 0.35,
        }
    }
}

impl TerminalGenerationProps {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            force_dark_mode: b(v, "forceDarkMode", d.force_dark_mode),
            harmonize_threshold: f(v, "harmonizeThreshold", d.harmonize_threshold),
            harmony: f(v, "harmony", d.harmony),
            term_fg_boost: f(v, "termFgBoost", d.term_fg_boost),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("forceDarkMode", JsonValue::from_bool(self.force_dark_mode));
        v.set_key(
            "harmonizeThreshold",
            JsonValue::from_f64(self.harmonize_threshold),
        );
        v.set_key("harmony", JsonValue::from_f64(self.harmony));
        v.set_key("termFgBoost", JsonValue::from_f64(self.term_fg_boost));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WallpaperThemingConfig {
    pub enable_apps_and_shell: bool,
    pub enable_qt_apps: bool,
    pub enable_terminal: bool,
    pub lock_konsole_colors: bool,
    pub terminal_generation_props: TerminalGenerationProps,
}

impl Default for WallpaperThemingConfig {
    fn default() -> Self {
        Self {
            enable_apps_and_shell: true,
            enable_qt_apps: true,
            enable_terminal: true,
            lock_konsole_colors: true,
            terminal_generation_props: TerminalGenerationProps::default(),
        }
    }
}

impl WallpaperThemingConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            enable_apps_and_shell: b(v, "enableAppsAndShell", d.enable_apps_and_shell),
            enable_qt_apps: b(v, "enableQtApps", d.enable_qt_apps),
            enable_terminal: b(v, "enableTerminal", d.enable_terminal),
            lock_konsole_colors: b(v, "lockKonsoleColors", d.lock_konsole_colors),
            terminal_generation_props: TerminalGenerationProps::from_json(child(
                v,
                "terminalGenerationProps",
            )),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key(
            "enableAppsAndShell",
            JsonValue::from_bool(self.enable_apps_and_shell),
        );
        v.set_key("enableQtApps", JsonValue::from_bool(self.enable_qt_apps));
        v.set_key("enableTerminal", JsonValue::from_bool(self.enable_terminal));
        v.set_key(
            "lockKonsoleColors",
            JsonValue::from_bool(self.lock_konsole_colors),
        );
        self.terminal_generation_props
            .write_to(v.child_object_mut("terminalGenerationProps"));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceConfig {
    pub extra_background_tint: bool,
    pub fake_screen_rounding: i64,
    pub smart_theme: bool,
    pub theme_mode: String,
    pub ui_background: String,
    pub fonts: AppearanceFontsConfig,
    pub icons: AppearanceIconsConfig,
    pub palette: AppearancePaletteConfig,
    pub transparency: TransparencyConfig,
    pub wallpaper_theming: WallpaperThemingConfig,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            extra_background_tint: true,
            fake_screen_rounding: 1,
            smart_theme: true,
            theme_mode: "smart".into(),
            ui_background: "themed".into(),
            fonts: AppearanceFontsConfig::default(),
            icons: AppearanceIconsConfig::default(),
            palette: AppearancePaletteConfig::default(),
            transparency: TransparencyConfig::default(),
            wallpaper_theming: WallpaperThemingConfig::default(),
        }
    }
}

impl AppearanceConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            extra_background_tint: b(v, "extraBackgroundTint", d.extra_background_tint),
            fake_screen_rounding: i(v, "fakeScreenRounding", d.fake_screen_rounding),
            smart_theme: b(v, "smartTheme", d.smart_theme),
            theme_mode: s(v, "themeMode", &d.theme_mode),
            ui_background: s(v, "uiBackground", &d.ui_background),
            fonts: AppearanceFontsConfig::from_json(child(v, "fonts")),
            icons: AppearanceIconsConfig::from_json(child(v, "icons")),
            palette: AppearancePaletteConfig::from_json(child(v, "palette")),
            transparency: TransparencyConfig::from_json(child(v, "transparency")),
            wallpaper_theming: WallpaperThemingConfig::from_json(child(v, "wallpaperTheming")),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key(
            "extraBackgroundTint",
            JsonValue::from_bool(self.extra_background_tint),
        );
        v.set_key(
            "fakeScreenRounding",
            JsonValue::from_i64(self.fake_screen_rounding),
        );
        v.set_key("smartTheme", JsonValue::from_bool(self.smart_theme));
        v.set_key("themeMode", JsonValue::from_str_val(&self.theme_mode));
        self.fonts.write_to(v.child_object_mut("fonts"));
        self.icons.write_to(v.child_object_mut("icons"));
        self.palette.write_to(v.child_object_mut("palette"));
        self.transparency
            .write_to(v.child_object_mut("transparency"));
        v.set_key("uiBackground", JsonValue::from_str_val(&self.ui_background));
        self.wallpaper_theming
            .write_to(v.child_object_mut("wallpaperTheming"));
    }
}

// ---------------------------------------------------------------------------
// bar.* (84 leaf keys)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct BarAiUsageConfig {
    pub claude_enabled: bool,
    pub codex_enabled: bool,
    pub token_limit: u64,
    pub update_interval: u64,
}

impl Default for BarAiUsageConfig {
    fn default() -> Self {
        Self {
            claude_enabled: true,
            codex_enabled: true,
            token_limit: 1_000_000,
            update_interval: 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShowWhenPressingSuperConfig {
    pub delay: u64,
    pub enable: bool,
}

impl Default for ShowWhenPressingSuperConfig {
    fn default() -> Self {
        Self {
            delay: 140,
            enable: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarAutoHideConfig {
    pub enable: bool,
    pub hover_region_width: u64,
    pub push_windows: bool,
    pub show_when_pressing_super: ShowWhenPressingSuperConfig,
}

impl Default for BarAutoHideConfig {
    fn default() -> Self {
        Self {
            enable: false,
            hover_region_width: 2,
            push_windows: false,
            show_when_pressing_super: ShowWhenPressingSuperConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarBatteryConfig {
    pub show_charging: bool,
    pub show_percentage: bool,
    pub style: String,
}

impl Default for BarBatteryConfig {
    fn default() -> Self {
        Self {
            show_charging: true,
            show_percentage: true,
            style: "bar".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarDividerConfig {
    pub spacing: u64,
    pub style: String,
}

impl Default for BarDividerConfig {
    fn default() -> Self {
        Self {
            spacing: 20,
            style: "rect".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarDynamicIslandConfig {
    pub left_widget: String,
    pub right_widget: String,
    pub show_media_controls: bool,
    pub visualizer_style: String,
}

impl Default for BarDynamicIslandConfig {
    fn default() -> Self {
        Self {
            left_widget: "none".into(),
            right_widget: "none".into(),
            show_media_controls: false,
            visualizer_style: "dots".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarIndicatorsConfig {
    pub notifications_show_unread_count: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarLayoutsConfig {
    pub left_layout: Vec<String>,
    pub middle_layout: Vec<String>,
    pub right_layout: Vec<String>,
}

impl Default for BarLayoutsConfig {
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
pub struct BarMediaConfig {
    pub always_visible: bool,
    pub max_width: u64,
    pub min_width: u64,
    pub only_title: bool,
    pub preferred_player: String,
    pub show_lyrics: bool,
}

impl Default for BarMediaConfig {
    fn default() -> Self {
        Self {
            always_visible: false,
            max_width: 280,
            min_width: 100,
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
    pub cpu_warning_threshold: u64,
    pub memory_warning_threshold: u64,
    pub show_value: bool,
    pub style: String,
    pub swap_warning_threshold: u64,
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
            style: "filled".into(),
            swap_warning_threshold: 85,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarTooltipsConfig {
    pub click_to_show: bool,
    pub enable: bool,
    pub style: String,
}

impl Default for BarTooltipsConfig {
    fn default() -> Self {
        Self {
            click_to_show: true,
            enable: true,
            style: "morph".into(),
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
pub struct WeatherConfig {
    pub city: String,
    pub enable: bool,
    pub enable_gps: bool,
    pub fetch_interval: u64,
    pub use_uscs: bool,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            city: String::new(),
            enable: false,
            enable_gps: true,
            fetch_interval: 10,
            use_uscs: true,
        }
    }
}

impl WeatherConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            city: s(v, "city", &d.city),
            enable: b(v, "enable", d.enable),
            enable_gps: b(v, "enableGPS", d.enable_gps),
            fetch_interval: u(v, "fetchInterval", d.fetch_interval),
            use_uscs: b(v, "useUSCS", d.use_uscs),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("city", JsonValue::from_str_val(&self.city));
        v.set_key("enable", JsonValue::from_bool(self.enable));
        v.set_key("enableGPS", JsonValue::from_bool(self.enable_gps));
        v.set_key("fetchInterval", JsonValue::from_u64(self.fetch_interval));
        v.set_key("useUSCS", JsonValue::from_bool(self.use_uscs));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetStyleOverride {
    pub mode: String,
    pub widget: String,
    pub color: Option<String>,
    pub border_color: Option<String>,
    pub radius: Option<f64>,
    pub padding: Option<f64>,
    pub border_width: Option<f64>,
    pub extra: Vec<(String, JsonValue)>,
}

impl WidgetStyleOverride {
    fn from_json(v: &JsonValue) -> Option<Self> {
        let entries = v.as_object()?;
        let mut extra = Vec::new();
        for (k, val) in entries {
            if !matches!(
                k.as_str(),
                "mode" | "widget" | "color" | "borderColor" | "radius" | "padding" | "borderWidth"
            ) {
                extra.push((k.clone(), val.clone()));
            }
        }
        Some(Self {
            mode: s(v, "mode", ""),
            widget: s(v, "widget", ""),
            color: v.get_str("color").map(str::to_string),
            border_color: v.get_str("borderColor").map(str::to_string),
            radius: v.get_f64("radius"),
            padding: v.get_f64("padding"),
            border_width: v.get_f64("borderWidth"),
            extra,
        })
    }
    fn to_json(&self) -> JsonValue {
        let mut obj = JsonValue::empty_object();
        obj.set_key("mode", JsonValue::from_str_val(&self.mode));
        obj.set_key("widget", JsonValue::from_str_val(&self.widget));
        if let Some(c) = &self.color {
            obj.set_key("color", JsonValue::from_str_val(c));
        }
        if let Some(bc) = &self.border_color {
            obj.set_key("borderColor", JsonValue::from_str_val(bc));
        }
        if let Some(r) = self.radius {
            obj.set_key("radius", JsonValue::from_f64(r));
        }
        if let Some(p) = self.padding {
            obj.set_key("padding", JsonValue::from_f64(p));
        }
        if let Some(bw) = self.border_width {
            obj.set_key("borderWidth", JsonValue::from_f64(bw));
        }
        for (k, val) in &self.extra {
            obj.set_key(k, val.clone());
        }
        obj
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarWorkspacesConfig {
    pub always_show_numbers: bool,
    pub indicator_style: String,
    pub monochrome_icons: bool,
    pub number_map: Vec<String>,
    pub show_app_icons: bool,
    pub show_number_delay: u64,
    pub shown: u64,
    pub style: String,
    pub use_nerd_font: bool,
}

impl Default for BarWorkspacesConfig {
    fn default() -> Self {
        Self {
            always_show_numbers: true,
            indicator_style: "dot".into(),
            monochrome_icons: true,
            number_map: vec!["1".into(), "2".into()],
            show_app_icons: false,
            show_number_delay: 300,
            shown: 10,
            style: "default".into(),
            use_nerd_font: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarConfig {
    pub ai_usage: BarAiUsageConfig,
    pub auto_hide: BarAutoHideConfig,
    pub battery: BarBatteryConfig,
    pub borderless: String,
    pub bottom: bool,
    pub center_only_reserve_frame: bool,
    pub corner_style: i64,
    pub divider: BarDividerConfig,
    pub dynamic_island: BarDynamicIslandConfig,
    pub float_style_shadow: bool,
    pub follow_frame_color: bool,
    pub frame_color: String,
    pub frame_thickness: f64,
    pub group_color: String,
    pub indicators: BarIndicatorsConfig,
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
    pub weather: WeatherConfig,
    pub widget_styles: Vec<WidgetStyleOverride>,
    pub workspaces: BarWorkspacesConfig,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            ai_usage: BarAiUsageConfig::default(),
            auto_hide: BarAutoHideConfig::default(),
            battery: BarBatteryConfig::default(),
            borderless: "pills".into(),
            bottom: false,
            center_only_reserve_frame: false,
            corner_style: 6,
            divider: BarDividerConfig::default(),
            dynamic_island: BarDynamicIslandConfig::default(),
            float_style_shadow: true,
            follow_frame_color: false,
            frame_color: "black".into(),
            frame_thickness: 10.0,
            group_color: "layer1".into(),
            indicators: BarIndicatorsConfig::default(),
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
            weather: WeatherConfig::default(),
            widget_styles: Vec::new(),
            workspaces: BarWorkspacesConfig::default(),
        }
    }
}

impl BarConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        let ai = child(v, "aiUsage");
        let ah = child(v, "autoHide");
        let sup = child(ah, "showWhenPressingSuper");
        let bat = child(v, "battery");
        let div = child(v, "divider");
        let di = child(v, "dynamicIsland");
        let ind_n = child(child(v, "indicators"), "notifications");
        let lay = child(v, "layouts");
        let med = child(v, "media");
        let res = child(v, "resources");
        let tip = child(v, "tooltips");
        let ub = child(v, "utilButtons");
        let ws = child(v, "workspaces");
        let widget_styles = v
            .get("widgetStyles")
            .and_then(JsonValue::as_array)
            .map(|arr| arr.iter().filter_map(WidgetStyleOverride::from_json).collect())
            .unwrap_or_default();

        Self {
            ai_usage: BarAiUsageConfig {
                claude_enabled: b(ai, "claudeEnabled", d.ai_usage.claude_enabled),
                codex_enabled: b(ai, "codexEnabled", d.ai_usage.codex_enabled),
                token_limit: u(ai, "tokenLimit", d.ai_usage.token_limit),
                update_interval: u(ai, "updateInterval", d.ai_usage.update_interval),
            },
            auto_hide: BarAutoHideConfig {
                enable: b(ah, "enable", d.auto_hide.enable),
                hover_region_width: u(ah, "hoverRegionWidth", d.auto_hide.hover_region_width),
                push_windows: b(ah, "pushWindows", d.auto_hide.push_windows),
                show_when_pressing_super: ShowWhenPressingSuperConfig {
                    delay: u(sup, "delay", d.auto_hide.show_when_pressing_super.delay),
                    enable: b(sup, "enable", d.auto_hide.show_when_pressing_super.enable),
                },
            },
            battery: BarBatteryConfig {
                show_charging: b(bat, "showCharging", d.battery.show_charging),
                show_percentage: b(bat, "showPercentage", d.battery.show_percentage),
                style: s(bat, "style", &d.battery.style),
            },
            borderless: s(v, "borderless", &d.borderless),
            bottom: b(v, "bottom", d.bottom),
            center_only_reserve_frame: b(v, "centerOnlyReserveFrame", d.center_only_reserve_frame),
            corner_style: i(v, "cornerStyle", d.corner_style),
            divider: BarDividerConfig {
                spacing: u(div, "spacing", d.divider.spacing),
                style: s(div, "style", &d.divider.style),
            },
            dynamic_island: BarDynamicIslandConfig {
                left_widget: s(di, "leftWidget", &d.dynamic_island.left_widget),
                right_widget: s(di, "rightWidget", &d.dynamic_island.right_widget),
                show_media_controls: b(di, "showMediaControls", d.dynamic_island.show_media_controls),
                visualizer_style: s(di, "visualizerStyle", &d.dynamic_island.visualizer_style),
            },
            float_style_shadow: b(v, "floatStyleShadow", d.float_style_shadow),
            follow_frame_color: b(v, "followFrameColor", d.follow_frame_color),
            frame_color: s(v, "frameColor", &d.frame_color),
            frame_thickness: f(v, "frameThickness", d.frame_thickness),
            group_color: s(v, "groupColor", &d.group_color),
            indicators: BarIndicatorsConfig {
                notifications_show_unread_count: b(
                    ind_n,
                    "showUnreadCount",
                    d.indicators.notifications_show_unread_count,
                ),
            },
            layouts: BarLayoutsConfig {
                left_layout: lay
                    .get_string_vec("leftLayout")
                    .unwrap_or(d.layouts.left_layout),
                middle_layout: lay
                    .get_string_vec("middleLayout")
                    .unwrap_or(d.layouts.middle_layout),
                right_layout: lay
                    .get_string_vec("rightLayout")
                    .unwrap_or(d.layouts.right_layout),
            },
            media: BarMediaConfig {
                always_visible: b(med, "alwaysVisible", d.media.always_visible),
                max_width: u(med, "maxWidth", d.media.max_width),
                min_width: u(med, "minWidth", d.media.min_width),
                only_title: b(med, "onlyTitle", d.media.only_title),
                preferred_player: s(med, "preferredPlayer", &d.media.preferred_player),
                show_lyrics: b(med, "showLyrics", d.media.show_lyrics),
            },
            resources: BarResourcesConfig {
                always_show_battery: b(res, "alwaysShowBattery", d.resources.always_show_battery),
                always_show_cpu: b(res, "alwaysShowCpu", d.resources.always_show_cpu),
                always_show_cpu_temp: b(res, "alwaysShowCpuTemp", d.resources.always_show_cpu_temp),
                always_show_dgpu: b(res, "alwaysShowDgpu", d.resources.always_show_dgpu),
                always_show_disk: b(res, "alwaysShowDisk", d.resources.always_show_disk),
                always_show_igpu: b(res, "alwaysShowIgpu", d.resources.always_show_igpu),
                always_show_network: b(res, "alwaysShowNetwork", d.resources.always_show_network),
                always_show_ram: b(res, "alwaysShowRam", d.resources.always_show_ram),
                always_show_swap: b(res, "alwaysShowSwap", d.resources.always_show_swap),
                cpu_warning_threshold: u(res, "cpuWarningThreshold", d.resources.cpu_warning_threshold),
                memory_warning_threshold: u(
                    res,
                    "memoryWarningThreshold",
                    d.resources.memory_warning_threshold,
                ),
                show_value: b(res, "showValue", d.resources.show_value),
                style: s(res, "style", &d.resources.style),
                swap_warning_threshold: u(
                    res,
                    "swapWarningThreshold",
                    d.resources.swap_warning_threshold,
                ),
            },
            screen_list: sv(v, "screenList", &[]),
            show_background: b(v, "showBackground", d.show_background),
            show_frame: b(v, "showFrame", d.show_frame),
            tooltips: BarTooltipsConfig {
                click_to_show: b(tip, "clickToShow", d.tooltips.click_to_show),
                enable: b(tip, "enable", d.tooltips.enable),
                style: s(tip, "style", &d.tooltips.style),
            },
            top_left_icon: s(v, "topLeftIcon", &d.top_left_icon),
            util_buttons: BarUtilButtonsConfig {
                is_recording: b(ub, "isRecording", d.util_buttons.is_recording),
                show_color_picker: b(ub, "showColorPicker", d.util_buttons.show_color_picker),
                show_dark_mode_toggle: b(ub, "showDarkModeToggle", d.util_buttons.show_dark_mode_toggle),
                show_keyboard_toggle: b(ub, "showKeyboardToggle", d.util_buttons.show_keyboard_toggle),
                show_mic_toggle: b(ub, "showMicToggle", d.util_buttons.show_mic_toggle),
                show_performance_profile_toggle: b(
                    ub,
                    "showPerformanceProfileToggle",
                    d.util_buttons.show_performance_profile_toggle,
                ),
                show_screen_record: b(ub, "showScreenRecord", d.util_buttons.show_screen_record),
                show_screen_snip: b(ub, "showScreenSnip", d.util_buttons.show_screen_snip),
                show_wallpaper_toggle: b(ub, "showWallpaperToggle", d.util_buttons.show_wallpaper_toggle),
            },
            verbose: b(v, "verbose", d.verbose),
            vertical: b(v, "vertical", d.vertical),
            weather: WeatherConfig::from_json(child(v, "weather")),
            widget_styles,
            workspaces: BarWorkspacesConfig {
                always_show_numbers: b(ws, "alwaysShowNumbers", d.workspaces.always_show_numbers),
                indicator_style: s(ws, "indicatorStyle", &d.workspaces.indicator_style),
                monochrome_icons: b(ws, "monochromeIcons", d.workspaces.monochrome_icons),
                number_map: ws
                    .get_string_vec("numberMap")
                    .unwrap_or(d.workspaces.number_map),
                show_app_icons: b(ws, "showAppIcons", d.workspaces.show_app_icons),
                show_number_delay: u(ws, "showNumberDelay", d.workspaces.show_number_delay),
                shown: u(ws, "shown", d.workspaces.shown),
                style: s(ws, "style", &d.workspaces.style),
                use_nerd_font: b(ws, "useNerdFont", d.workspaces.use_nerd_font),
            },
        }
    }

    fn write_to(&self, v: &mut JsonValue) {
        let ai = v.child_object_mut("aiUsage");
        ai.set_key("claudeEnabled", JsonValue::from_bool(self.ai_usage.claude_enabled));
        ai.set_key("codexEnabled", JsonValue::from_bool(self.ai_usage.codex_enabled));
        ai.set_key("tokenLimit", JsonValue::from_u64(self.ai_usage.token_limit));
        ai.set_key("updateInterval", JsonValue::from_u64(self.ai_usage.update_interval));

        let ah = v.child_object_mut("autoHide");
        ah.set_key("enable", JsonValue::from_bool(self.auto_hide.enable));
        ah.set_key("hoverRegionWidth", JsonValue::from_u64(self.auto_hide.hover_region_width));
        ah.set_key("pushWindows", JsonValue::from_bool(self.auto_hide.push_windows));
        let sup = ah.child_object_mut("showWhenPressingSuper");
        sup.set_key("delay", JsonValue::from_u64(self.auto_hide.show_when_pressing_super.delay));
        sup.set_key("enable", JsonValue::from_bool(self.auto_hide.show_when_pressing_super.enable));

        let bat = v.child_object_mut("battery");
        bat.set_key("showCharging", JsonValue::from_bool(self.battery.show_charging));
        bat.set_key("showPercentage", JsonValue::from_bool(self.battery.show_percentage));
        bat.set_key("style", JsonValue::from_str_val(&self.battery.style));

        v.set_key("borderless", JsonValue::from_str_val(&self.borderless));
        v.set_key("bottom", JsonValue::from_bool(self.bottom));
        v.set_key("centerOnlyReserveFrame", JsonValue::from_bool(self.center_only_reserve_frame));
        v.set_key("cornerStyle", JsonValue::from_i64(self.corner_style));

        let div = v.child_object_mut("divider");
        div.set_key("spacing", JsonValue::from_u64(self.divider.spacing));
        div.set_key("style", JsonValue::from_str_val(&self.divider.style));

        let di = v.child_object_mut("dynamicIsland");
        di.set_key("leftWidget", JsonValue::from_str_val(&self.dynamic_island.left_widget));
        di.set_key("rightWidget", JsonValue::from_str_val(&self.dynamic_island.right_widget));
        di.set_key("showMediaControls", JsonValue::from_bool(self.dynamic_island.show_media_controls));
        di.set_key("visualizerStyle", JsonValue::from_str_val(&self.dynamic_island.visualizer_style));

        v.set_key("floatStyleShadow", JsonValue::from_bool(self.float_style_shadow));
        v.set_key("followFrameColor", JsonValue::from_bool(self.follow_frame_color));
        v.set_key("frameColor", JsonValue::from_str_val(&self.frame_color));
        v.set_key("frameThickness", JsonValue::from_f64(self.frame_thickness));
        v.set_key("groupColor", JsonValue::from_str_val(&self.group_color));

        v.child_object_mut("indicators")
            .child_object_mut("notifications")
            .set_key(
                "showUnreadCount",
                JsonValue::from_bool(self.indicators.notifications_show_unread_count),
            );

        let lay = v.child_object_mut("layouts");
        lay.set_key("leftLayout", JsonValue::from_string_vec(&self.layouts.left_layout));
        lay.set_key("middleLayout", JsonValue::from_string_vec(&self.layouts.middle_layout));
        lay.set_key("rightLayout", JsonValue::from_string_vec(&self.layouts.right_layout));

        let med = v.child_object_mut("media");
        med.set_key("alwaysVisible", JsonValue::from_bool(self.media.always_visible));
        med.set_key("maxWidth", JsonValue::from_u64(self.media.max_width));
        med.set_key("minWidth", JsonValue::from_u64(self.media.min_width));
        med.set_key("onlyTitle", JsonValue::from_bool(self.media.only_title));
        med.set_key("preferredPlayer", JsonValue::from_str_val(&self.media.preferred_player));
        med.set_key("showLyrics", JsonValue::from_bool(self.media.show_lyrics));

        let res = v.child_object_mut("resources");
        res.set_key("alwaysShowBattery", JsonValue::from_bool(self.resources.always_show_battery));
        res.set_key("alwaysShowCpu", JsonValue::from_bool(self.resources.always_show_cpu));
        res.set_key("alwaysShowCpuTemp", JsonValue::from_bool(self.resources.always_show_cpu_temp));
        res.set_key("alwaysShowDgpu", JsonValue::from_bool(self.resources.always_show_dgpu));
        res.set_key("alwaysShowDisk", JsonValue::from_bool(self.resources.always_show_disk));
        res.set_key("alwaysShowIgpu", JsonValue::from_bool(self.resources.always_show_igpu));
        res.set_key("alwaysShowNetwork", JsonValue::from_bool(self.resources.always_show_network));
        res.set_key("alwaysShowRam", JsonValue::from_bool(self.resources.always_show_ram));
        res.set_key("alwaysShowSwap", JsonValue::from_bool(self.resources.always_show_swap));
        res.set_key("cpuWarningThreshold", JsonValue::from_u64(self.resources.cpu_warning_threshold));
        res.set_key("memoryWarningThreshold", JsonValue::from_u64(self.resources.memory_warning_threshold));
        res.set_key("showValue", JsonValue::from_bool(self.resources.show_value));
        res.set_key("style", JsonValue::from_str_val(&self.resources.style));
        res.set_key("swapWarningThreshold", JsonValue::from_u64(self.resources.swap_warning_threshold));

        v.set_key("screenList", JsonValue::from_string_vec(&self.screen_list));
        v.set_key("showBackground", JsonValue::from_bool(self.show_background));
        v.set_key("showFrame", JsonValue::from_bool(self.show_frame));

        let tip = v.child_object_mut("tooltips");
        tip.set_key("clickToShow", JsonValue::from_bool(self.tooltips.click_to_show));
        tip.set_key("enable", JsonValue::from_bool(self.tooltips.enable));
        tip.set_key("style", JsonValue::from_str_val(&self.tooltips.style));

        v.set_key("topLeftIcon", JsonValue::from_str_val(&self.top_left_icon));

        let ub = v.child_object_mut("utilButtons");
        ub.set_key("isRecording", JsonValue::from_bool(self.util_buttons.is_recording));
        ub.set_key("showColorPicker", JsonValue::from_bool(self.util_buttons.show_color_picker));
        ub.set_key("showDarkModeToggle", JsonValue::from_bool(self.util_buttons.show_dark_mode_toggle));
        ub.set_key("showKeyboardToggle", JsonValue::from_bool(self.util_buttons.show_keyboard_toggle));
        ub.set_key("showMicToggle", JsonValue::from_bool(self.util_buttons.show_mic_toggle));
        ub.set_key("showPerformanceProfileToggle", JsonValue::from_bool(self.util_buttons.show_performance_profile_toggle));
        ub.set_key("showScreenRecord", JsonValue::from_bool(self.util_buttons.show_screen_record));
        ub.set_key("showScreenSnip", JsonValue::from_bool(self.util_buttons.show_screen_snip));
        ub.set_key("showWallpaperToggle", JsonValue::from_bool(self.util_buttons.show_wallpaper_toggle));

        v.set_key("verbose", JsonValue::from_bool(self.verbose));
        v.set_key("vertical", JsonValue::from_bool(self.vertical));

        self.weather.write_to(v.child_object_mut("weather"));

        v.set_key(
            "widgetStyles",
            JsonValue::Array(self.widget_styles.iter().map(WidgetStyleOverride::to_json).collect()),
        );

        let ws = v.child_object_mut("workspaces");
        ws.set_key("alwaysShowNumbers", JsonValue::from_bool(self.workspaces.always_show_numbers));
        ws.set_key("indicatorStyle", JsonValue::from_str_val(&self.workspaces.indicator_style));
        ws.set_key("monochromeIcons", JsonValue::from_bool(self.workspaces.monochrome_icons));
        ws.set_key("numberMap", JsonValue::from_string_vec(&self.workspaces.number_map));
        ws.set_key("showAppIcons", JsonValue::from_bool(self.workspaces.show_app_icons));
        ws.set_key("showNumberDelay", JsonValue::from_u64(self.workspaces.show_number_delay));
        ws.set_key("shown", JsonValue::from_u64(self.workspaces.shown));
        ws.set_key("style", JsonValue::from_str_val(&self.workspaces.style));
        ws.set_key("useNerdFont", JsonValue::from_bool(self.workspaces.use_nerd_font));
    }
}

// ---------------------------------------------------------------------------
// background.* (incl. glass, collage, liveWallpaper, parallax, all 16 widgets)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GlassConfig {
    pub enable: bool,
    pub haze: f64,
    pub pull: f64,
    pub rim_width: f64,
    pub sheen: f64,
    pub split: f64,
    pub tint: String,
    pub tint_strength: f64,
    pub vividness: f64,
}

impl Default for GlassConfig {
    fn default() -> Self {
        Self {
            enable: true,
            haze: 2.0,
            pull: 32.0,
            rim_width: 18.0,
            sheen: 0.78,
            split: 0.08,
            tint: "transparent".into(),
            tint_strength: 0.08,
            vividness: 1.35,
        }
    }
}

impl GlassConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        Self {
            enable: b(v, "enable", d.enable),
            haze: f(v, "haze", d.haze),
            pull: f(v, "pull", d.pull),
            rim_width: f(v, "rimWidth", d.rim_width),
            sheen: f(v, "sheen", d.sheen),
            split: f(v, "split", d.split),
            tint: s(v, "tint", &d.tint),
            tint_strength: f(v, "tintStrength", d.tint_strength),
            vividness: f(v, "vividness", d.vividness),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("enable", JsonValue::from_bool(self.enable));
        v.set_key("haze", JsonValue::from_f64(self.haze));
        v.set_key("pull", JsonValue::from_f64(self.pull));
        v.set_key("rimWidth", JsonValue::from_f64(self.rim_width));
        v.set_key("sheen", JsonValue::from_f64(self.sheen));
        v.set_key("split", JsonValue::from_f64(self.split));
        v.set_key("tint", JsonValue::from_str_val(&self.tint));
        v.set_key("tintStrength", JsonValue::from_f64(self.tint_strength));
        v.set_key("vividness", JsonValue::from_f64(self.vividness));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CollageConfig {
    pub enable: bool,
    pub gap: f64,
    pub margin: f64,
    pub next_id: u64,
    pub primary_id: u64,
    pub radius: f64,
    pub tree: String,
}

impl Default for CollageConfig {
    fn default() -> Self {
        Self {
            enable: false,
            gap: 30.0,
            margin: 30.0,
            next_id: 3,
            primary_id: 2,
            radius: 30.0,
            tree: r#"{"t":"leaf","id":2,"img":""}"#.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveWallpaperConfig {
    pub pause_below_percent: u64,
    pub pause_on_battery: bool,
}

impl Default for LiveWallpaperConfig {
    fn default() -> Self {
        Self {
            pause_below_percent: 0,
            pause_on_battery: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParallaxConfig {
    pub auto_vertical: bool,
    pub enable_sidebar: bool,
    pub enable_workspace: bool,
    pub vertical: bool,
    pub widgets_factor: f64,
    pub workspace_zoom: f64,
}

impl Default for ParallaxConfig {
    fn default() -> Self {
        Self {
            auto_vertical: false,
            enable_sidebar: true,
            enable_workspace: true,
            vertical: false,
            widgets_factor: 1.2,
            workspace_zoom: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetPlacement {
    pub enable: bool,
    pub placement_strategy: String,
    pub x: f64,
    pub y: f64,
    pub z: i64,
}

impl WidgetPlacement {
    fn from_json(v: &JsonValue, def_enable: bool, def_strat: &str, dx: f64, dy: f64, dz: i64) -> Self {
        Self {
            enable: b(v, "enable", def_enable),
            placement_strategy: s(v, "placementStrategy", def_strat),
            x: f(v, "x", dx),
            y: f(v, "y", dy),
            z: i(v, "z", dz),
        }
    }
    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("enable", JsonValue::from_bool(self.enable));
        v.set_key("placementStrategy", JsonValue::from_str_val(&self.placement_strategy));
        v.set_key("x", JsonValue::from_f64(self.x));
        v.set_key("y", JsonValue::from_f64(self.y));
        v.set_key("z", JsonValue::from_i64(self.z));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundWidgetsConfig {
    pub blur_radius: f64,
    pub blur_widgets: bool,
    pub glass: GlassConfig,
    pub menu_hidden: Vec<String>,
    pub shadow: bool,
    pub calendar: WidgetPlacement,
    pub clock: WidgetPlacement,
    pub clock_style: String,
    pub clock_style_locked: String,
    pub clock_show_only_when_locked: bool,
    pub clock_color: String,
    pub custom_image: WidgetPlacement,
    pub custom_text: WidgetPlacement,
    pub image_card: WidgetPlacement,
    pub images: WidgetPlacement,
    pub media: WidgetPlacement,
    pub notes: WidgetPlacement,
    pub resources: WidgetPlacement,
    pub sticker: WidgetPlacement,
    pub timers: WidgetPlacement,
    pub todo: WidgetPlacement,
    pub user_card: WidgetPlacement,
    pub visualizer: WidgetPlacement,
    pub visualizer_style: String,
    pub visualizer_color_source: String,
    pub visualizer_height: f64,
    pub visualizer_ring_size: f64,
    pub visualizer_sensitivity: f64,
    pub weather: WidgetPlacement,
    pub world_clock: WidgetPlacement,
    /// Full raw `background.widgets` JSON object so every widget-specific sub-option
    /// (cookie hands, digital font, quote, sticker items, customText content, etc.)
    /// is directly accessible and preserved on write.
    pub raw_widgets: JsonValue,
}

impl Default for BackgroundWidgetsConfig {
    fn default() -> Self {
        Self {
            blur_radius: 35.93922358247422,
            blur_widgets: true,
            glass: GlassConfig::default(),
            menu_hidden: Vec::new(),
            shadow: true,
            calendar: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 324.0, y: 468.0, z: 13 },
            clock: WidgetPlacement { enable: true, placement_strategy: "leastBusy".into(), x: 275.0, y: 265.0, z: 25 },
            clock_style: "cookie".into(),
            clock_style_locked: "cookie".into(),
            clock_show_only_when_locked: false,
            clock_color: String::new(),
            custom_image: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 100.0, z: 0 },
            custom_text: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 300.0, z: 0 },
            image_card: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 100.0, z: 0 },
            images: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 100.0, z: 0 },
            media: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 324.0, y: 324.0, z: 7 },
            notes: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 100.0, z: 0 },
            resources: WidgetPlacement { enable: true, placement_strategy: "free".into(), x: 24.0, y: 672.0, z: 20 },
            sticker: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 12.0, y: 456.0, z: 9 },
            timers: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 100.0, z: 0 },
            todo: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 400.0, y: 100.0, z: 0 },
            user_card: WidgetPlacement { enable: true, placement_strategy: "free".into(), x: 12.0, y: 48.0, z: 11 },
            visualizer: WidgetPlacement { enable: true, placement_strategy: "free".into(), x: 0.0, y: 840.0, z: -1000 },
            visualizer_style: "bars".into(),
            visualizer_color_source: "theme".into(),
            visualizer_height: 260.0,
            visualizer_ring_size: 380.0,
            visualizer_sensitivity: 1.0,
            weather: WidgetPlacement { enable: true, placement_strategy: "free".into(), x: 1488.0, y: 60.0, z: 24 },
            world_clock: WidgetPlacement { enable: false, placement_strategy: "free".into(), x: 12.0, y: 180.0, z: 2 },
            raw_widgets: JsonValue::empty_object(),
        }
    }
}

impl BackgroundWidgetsConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        let clk = child(v, "clock");
        let vis = child(v, "visualizer");
        Self {
            blur_radius: f(v, "blurRadius", d.blur_radius),
            blur_widgets: b(v, "blurWidgets", d.blur_widgets),
            glass: GlassConfig::from_json(child(v, "glass")),
            menu_hidden: sv(v, "menuHidden", &[]),
            shadow: b(v, "shadow", d.shadow),
            calendar: WidgetPlacement::from_json(child(v, "calendar"), false, "free", 324.0, 468.0, 13),
            clock: WidgetPlacement::from_json(clk, true, "leastBusy", 275.0, 265.0, 25),
            clock_style: s(clk, "style", &d.clock_style),
            clock_style_locked: s(clk, "styleLocked", &d.clock_style_locked),
            clock_show_only_when_locked: b(clk, "showOnlyWhenLocked", d.clock_show_only_when_locked),
            clock_color: s(clk, "color", &d.clock_color),
            custom_image: WidgetPlacement::from_json(child(v, "customImage"), false, "free", 400.0, 100.0, 0),
            custom_text: WidgetPlacement::from_json(child(v, "customText"), false, "free", 400.0, 300.0, 0),
            image_card: WidgetPlacement::from_json(child(v, "imageCard"), false, "free", 400.0, 100.0, 0),
            images: WidgetPlacement::from_json(child(v, "images"), false, "free", 400.0, 100.0, 0),
            media: WidgetPlacement::from_json(child(v, "media"), false, "free", 324.0, 324.0, 7),
            notes: WidgetPlacement::from_json(child(v, "notes"), false, "free", 400.0, 100.0, 0),
            resources: WidgetPlacement::from_json(child(v, "resources"), true, "free", 24.0, 672.0, 20),
            sticker: WidgetPlacement::from_json(child(v, "sticker"), false, "free", 12.0, 456.0, 9),
            timers: WidgetPlacement::from_json(child(v, "timers"), false, "free", 400.0, 100.0, 0),
            todo: WidgetPlacement::from_json(child(v, "todo"), false, "free", 400.0, 100.0, 0),
            user_card: WidgetPlacement::from_json(child(v, "userCard"), true, "free", 12.0, 48.0, 11),
            visualizer: WidgetPlacement::from_json(vis, true, "free", 0.0, 840.0, -1000),
            visualizer_style: s(vis, "style", &d.visualizer_style),
            visualizer_color_source: s(vis, "colorSource", &d.visualizer_color_source),
            visualizer_height: f(vis, "height", d.visualizer_height),
            visualizer_ring_size: f(vis, "ringSize", d.visualizer_ring_size),
            visualizer_sensitivity: f(vis, "sensitivity", d.visualizer_sensitivity),
            weather: WidgetPlacement::from_json(child(v, "weather"), true, "free", 1488.0, 60.0, 24),
            world_clock: WidgetPlacement::from_json(child(v, "worldClock"), false, "free", 12.0, 180.0, 2),
            raw_widgets: if matches!(v, JsonValue::Object(_)) {
                v.clone()
            } else {
                JsonValue::empty_object()
            },
        }
    }

    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("blurRadius", JsonValue::from_f64(self.blur_radius));
        v.set_key("blurWidgets", JsonValue::from_bool(self.blur_widgets));
        self.calendar.write_to(v.child_object_mut("calendar"));
        let clk = v.child_object_mut("clock");
        self.clock.write_to(clk);
        clk.set_key("style", JsonValue::from_str_val(&self.clock_style));
        clk.set_key("styleLocked", JsonValue::from_str_val(&self.clock_style_locked));
        clk.set_key("showOnlyWhenLocked", JsonValue::from_bool(self.clock_show_only_when_locked));
        clk.set_key("color", JsonValue::from_str_val(&self.clock_color));
        self.custom_image.write_to(v.child_object_mut("customImage"));
        self.custom_text.write_to(v.child_object_mut("customText"));
        self.glass.write_to(v.child_object_mut("glass"));
        self.image_card.write_to(v.child_object_mut("imageCard"));
        self.images.write_to(v.child_object_mut("images"));
        self.media.write_to(v.child_object_mut("media"));
        v.set_key("menuHidden", JsonValue::from_string_vec(&self.menu_hidden));
        self.notes.write_to(v.child_object_mut("notes"));
        self.resources.write_to(v.child_object_mut("resources"));
        v.set_key("shadow", JsonValue::from_bool(self.shadow));
        self.sticker.write_to(v.child_object_mut("sticker"));
        self.timers.write_to(v.child_object_mut("timers"));
        self.todo.write_to(v.child_object_mut("todo"));
        self.user_card.write_to(v.child_object_mut("userCard"));
        let vis = v.child_object_mut("visualizer");
        self.visualizer.write_to(vis);
        vis.set_key("style", JsonValue::from_str_val(&self.visualizer_style));
        vis.set_key("colorSource", JsonValue::from_str_val(&self.visualizer_color_source));
        vis.set_key("height", JsonValue::from_f64(self.visualizer_height));
        vis.set_key("ringSize", JsonValue::from_f64(self.visualizer_ring_size));
        vis.set_key("sensitivity", JsonValue::from_f64(self.visualizer_sensitivity));
        self.weather.write_to(v.child_object_mut("weather"));
        self.world_clock.write_to(v.child_object_mut("worldClock"));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundConfig {
    pub blur_radius: f64,
    pub centered_wallpaper: bool,
    pub centered_wallpaper_color: String,
    pub centered_wallpaper_image: String,
    pub centered_wallpaper_only_when_locked: bool,
    pub centered_wallpaper_shape: String,
    pub centered_wallpaper_size: f64,
    pub collage: CollageConfig,
    pub enable_wallpaper_preview: bool,
    pub hide_when_fullscreen: bool,
    pub live_wallpaper: LiveWallpaperConfig,
    pub lock_wall: String,
    pub parallax: ParallaxConfig,
    pub screen_list: Vec<String>,
    pub show_blur: bool,
    pub show_grid: bool,
    pub show_snap_lines: bool,
    pub split_ratio: String,
    pub split_side: String,
    pub thumbnail_path: String,
    pub wallpaper_animation: String,
    pub wallpaper_path: String,
    pub widgets: BackgroundWidgetsConfig,
    pub widgets_locked: bool,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            blur_radius: 1.0,
            centered_wallpaper: false,
            centered_wallpaper_color: "primaryContainer".into(),
            centered_wallpaper_image: String::new(),
            centered_wallpaper_only_when_locked: false,
            centered_wallpaper_shape: "Cookie7Sided".into(),
            centered_wallpaper_size: 400.0,
            collage: CollageConfig::default(),
            enable_wallpaper_preview: false,
            hide_when_fullscreen: true,
            live_wallpaper: LiveWallpaperConfig::default(),
            lock_wall: String::new(),
            parallax: ParallaxConfig::default(),
            screen_list: Vec::new(),
            show_blur: true,
            show_grid: true,
            show_snap_lines: true,
            split_ratio: "100".into(),
            split_side: "left".into(),
            thumbnail_path: String::new(),
            wallpaper_animation: "magic".into(),
            wallpaper_path: String::new(),
            widgets: BackgroundWidgetsConfig::default(),
            widgets_locked: true,
        }
    }
}

impl BackgroundConfig {
    fn from_json(v: &JsonValue) -> Self {
        let d = Self::default();
        let col = child(v, "collage");
        let lw = child(v, "liveWallpaper");
        let par = child(v, "parallax");
        Self {
            blur_radius: f(v, "blurRadius", d.blur_radius),
            centered_wallpaper: b(v, "centeredWallpaper", d.centered_wallpaper),
            centered_wallpaper_color: s(v, "centeredWallpaperColor", &d.centered_wallpaper_color),
            centered_wallpaper_image: s(v, "centeredWallpaperImage", &d.centered_wallpaper_image),
            centered_wallpaper_only_when_locked: b(v, "centeredWallpaperOnlyWhenLocked", d.centered_wallpaper_only_when_locked),
            centered_wallpaper_shape: s(v, "centeredWallpaperShape", &d.centered_wallpaper_shape),
            centered_wallpaper_size: f(v, "centeredWallpaperSize", d.centered_wallpaper_size),
            collage: CollageConfig {
                enable: b(col, "enable", d.collage.enable),
                gap: f(col, "gap", d.collage.gap),
                margin: f(col, "margin", d.collage.margin),
                next_id: u(col, "nextId", d.collage.next_id),
                primary_id: u(col, "primaryId", d.collage.primary_id),
                radius: f(col, "radius", d.collage.radius),
                tree: s(col, "tree", &d.collage.tree),
            },
            enable_wallpaper_preview: b(v, "enableWallpaperPreview", d.enable_wallpaper_preview),
            hide_when_fullscreen: b(v, "hideWhenFullscreen", d.hide_when_fullscreen),
            live_wallpaper: LiveWallpaperConfig {
                pause_below_percent: u(lw, "pauseBelowPercent", d.live_wallpaper.pause_below_percent),
                pause_on_battery: b(lw, "pauseOnBattery", d.live_wallpaper.pause_on_battery),
            },
            lock_wall: s(v, "lockWall", &d.lock_wall),
            parallax: ParallaxConfig {
                auto_vertical: b(par, "autoVertical", d.parallax.auto_vertical),
                enable_sidebar: b(par, "enableSidebar", d.parallax.enable_sidebar),
                enable_workspace: b(par, "enableWorkspace", d.parallax.enable_workspace),
                vertical: b(par, "vertical", d.parallax.vertical),
                widgets_factor: f(par, "widgetsFactor", d.parallax.widgets_factor),
                workspace_zoom: f(par, "workspaceZoom", d.parallax.workspace_zoom),
            },
            screen_list: sv(v, "screenList", &[]),
            show_blur: b(v, "showBlur", d.show_blur),
            show_grid: b(v, "showGrid", d.show_grid),
            show_snap_lines: b(v, "showSnapLines", d.show_snap_lines),
            split_ratio: s(v, "splitRatio", &d.split_ratio),
            split_side: s(v, "splitSide", &d.split_side),
            thumbnail_path: s(v, "thumbnailPath", &d.thumbnail_path),
            wallpaper_animation: s(v, "wallpaperAnimation", &d.wallpaper_animation),
            wallpaper_path: s(v, "wallpaperPath", &d.wallpaper_path),
            widgets: BackgroundWidgetsConfig::from_json(child(v, "widgets")),
            widgets_locked: b(v, "widgetsLocked", d.widgets_locked),
        }
    }

    fn write_to(&self, v: &mut JsonValue) {
        v.set_key("blurRadius", JsonValue::from_f64(self.blur_radius));
        v.set_key("centeredWallpaper", JsonValue::from_bool(self.centered_wallpaper));
        v.set_key("centeredWallpaperColor", JsonValue::from_str_val(&self.centered_wallpaper_color));
        v.set_key("centeredWallpaperImage", JsonValue::from_str_val(&self.centered_wallpaper_image));
        v.set_key("centeredWallpaperOnlyWhenLocked", JsonValue::from_bool(self.centered_wallpaper_only_when_locked));
        v.set_key("centeredWallpaperShape", JsonValue::from_str_val(&self.centered_wallpaper_shape));
        v.set_key("centeredWallpaperSize", JsonValue::from_f64(self.centered_wallpaper_size));
        let col = v.child_object_mut("collage");
        col.set_key("enable", JsonValue::from_bool(self.collage.enable));
        col.set_key("gap", JsonValue::from_f64(self.collage.gap));
        col.set_key("margin", JsonValue::from_f64(self.collage.margin));
        col.set_key("nextId", JsonValue::from_u64(self.collage.next_id));
        col.set_key("primaryId", JsonValue::from_u64(self.collage.primary_id));
        col.set_key("radius", JsonValue::from_f64(self.collage.radius));
        col.set_key("tree", JsonValue::from_str_val(&self.collage.tree));
        v.set_key("enableWallpaperPreview", JsonValue::from_bool(self.enable_wallpaper_preview));
        v.set_key("hideWhenFullscreen", JsonValue::from_bool(self.hide_when_fullscreen));
        let lw = v.child_object_mut("liveWallpaper");
        lw.set_key("pauseBelowPercent", JsonValue::from_u64(self.live_wallpaper.pause_below_percent));
        lw.set_key("pauseOnBattery", JsonValue::from_bool(self.live_wallpaper.pause_on_battery));
        v.set_key("lockWall", JsonValue::from_str_val(&self.lock_wall));
        let par = v.child_object_mut("parallax");
        par.set_key("autoVertical", JsonValue::from_bool(self.parallax.auto_vertical));
        par.set_key("enableSidebar", JsonValue::from_bool(self.parallax.enable_sidebar));
        par.set_key("enableWorkspace", JsonValue::from_bool(self.parallax.enable_workspace));
        par.set_key("vertical", JsonValue::from_bool(self.parallax.vertical));
        par.set_key("widgetsFactor", JsonValue::from_f64(self.parallax.widgets_factor));
        par.set_key("workspaceZoom", JsonValue::from_f64(self.parallax.workspace_zoom));
        v.set_key("screenList", JsonValue::from_string_vec(&self.screen_list));
        v.set_key("showBlur", JsonValue::from_bool(self.show_blur));
        v.set_key("showGrid", JsonValue::from_bool(self.show_grid));
        v.set_key("showSnapLines", JsonValue::from_bool(self.show_snap_lines));
        v.set_key("splitRatio", JsonValue::from_str_val(&self.split_ratio));
        v.set_key("splitSide", JsonValue::from_str_val(&self.split_side));
        v.set_key("thumbnailPath", JsonValue::from_str_val(&self.thumbnail_path));
        v.set_key("wallpaperAnimation", JsonValue::from_str_val(&self.wallpaper_animation));
        v.set_key("wallpaperPath", JsonValue::from_str_val(&self.wallpaper_path));
        self.widgets.write_to(v.child_object_mut("widgets"));
        v.set_key("widgetsLocked", JsonValue::from_bool(self.widgets_locked));
    }
}

// ---------------------------------------------------------------------------
// Core Wave 1 system sections
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct NotificationsConfig {
    pub position: String,
    pub timeout: u64,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            position: "bottom_right".into(),
            timeout: 7000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OsdConfig {
    pub timeout: u64,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self { timeout: 1000 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LockBlurConfig {
    pub enable: bool,
    pub extra_zoom: f64,
    pub radius: f64,
    pub size: u64,
}

impl Default for LockBlurConfig {
    fn default() -> Self {
        Self {
            enable: true,
            extra_zoom: 1.1,
            radius: 100.0,
            size: 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LockSecurityConfig {
    pub require_password_to_power: bool,
    pub unlock_keyring: bool,
}

impl Default for LockSecurityConfig {
    fn default() -> Self {
        Self {
            require_password_to_power: false,
            unlock_keyring: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LockConfig {
    pub blur: LockBlurConfig,
    pub center_clock: bool,
    pub launch_on_startup: bool,
    pub material_shape_chars: bool,
    pub security: LockSecurityConfig,
    pub show_locked_text: bool,
    pub show_media: bool,
    pub show_toolbars: bool,
    pub show_widgets: bool,
    pub use_hyprlock: bool,
}

impl Default for LockConfig {
    fn default() -> Self {
        Self {
            blur: LockBlurConfig::default(),
            center_clock: true,
            launch_on_startup: false,
            material_shape_chars: true,
            security: LockSecurityConfig::default(),
            show_locked_text: true,
            show_media: true,
            show_toolbars: true,
            show_widgets: false,
            use_hyprlock: false,
        }
    }
}

/// Optional `session.*` overrides (absent in default `config.json`, preserved if present).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionConfig {
    pub present: bool,
    pub confirm_actions: bool,
    pub show_warnings: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoliciesConfig {
    pub ai: i64,
    pub weeb: i64,
}

impl Default for PoliciesConfig {
    fn default() -> Self {
        Self { ai: 1, weeb: 1 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PomodoroConfig {
    pub break_time: u64,
    pub cycles_before_long_break: u64,
    pub focus: u64,
    pub long_break: u64,
}

impl Default for PomodoroConfig {
    fn default() -> Self {
        Self {
            break_time: 300,
            cycles_before_long_break: 4,
            focus: 1500,
            long_break: 900,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimeConfig {
    pub date_format: String,
    pub date_with_year_format: String,
    pub format: String,
    pub pomodoro: PomodoroConfig,
    pub second_precision: bool,
    pub short_date_format: String,
    pub show_date: bool,
}

impl Default for TimeConfig {
    fn default() -> Self {
        Self {
            date_format: "ddd, dd/MM".into(),
            date_with_year_format: "dd/MM/yyyy".into(),
            format: "h:mm AP".into(),
            pomodoro: PomodoroConfig::default(),
            second_precision: false,
            short_date_format: "dd/MM".into(),
            show_date: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrayConfig {
    pub filter_passive: bool,
    pub invert_pinned_items: bool,
    pub monochrome_icons: bool,
    pub pinned_items: Vec<String>,
    pub show_item_id: bool,
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            filter_passive: true,
            invert_pinned_items: true,
            monochrome_icons: true,
            pinned_items: vec!["Fcitx".into()],
            show_item_id: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatteryConfig {
    pub automatic_suspend: bool,
    pub critical: u64,
    pub full: u64,
    pub low: u64,
    pub peripheral_critical: u64,
    pub peripheral_low: u64,
    pub peripheral_notify: bool,
    pub suspend: u64,
}

impl Default for BatteryConfig {
    fn default() -> Self {
        Self {
            automatic_suspend: true,
            critical: 5,
            full: 101,
            low: 20,
            peripheral_critical: 5,
            peripheral_low: 20,
            peripheral_notify: true,
            suspend: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LanguageConfig {
    pub translator_engine: String,
    pub translator_source_language: String,
    pub translator_target_language: String,
    pub ui: String,
}

impl Default for LanguageConfig {
    fn default() -> Self {
        Self {
            translator_engine: "auto".into(),
            translator_source_language: "auto".into(),
            translator_target_language: "auto".into(),
            ui: "en_US".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LightNightConfig {
    pub automatic: bool,
    pub color_temperature: u64,
    pub from: String,
    pub to: String,
}

impl Default for LightNightConfig {
    fn default() -> Self {
        Self {
            automatic: false,
            color_temperature: 2700,
            from: "20:00".into(),
            to: "06:00".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LightConfig {
    pub anti_flashbang_enable: bool,
    pub night: LightNightConfig,
}

impl Default for LightConfig {
    fn default() -> Self {
        Self {
            anti_flashbang_enable: false,
            night: LightNightConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileConfig {
    pub avatar_path: String,
    pub avatar_picture: String,
    pub description_text: String,
    pub display_name: String,
    pub online_presets: bool,
    pub upload_guide_seen: bool,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            avatar_path: String::new(),
            avatar_picture: String::new(),
            description_text: "::distro::".into(),
            display_name: String::new(),
            online_presets: false,
            upload_guide_seen: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResourcesConfig {
    pub history_length: u64,
    pub update_interval: u64,
}

impl Default for ResourcesConfig {
    fn default() -> Self {
        Self {
            history_length: 60,
            update_interval: 3000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdatesConfig {
    pub advise_update_threshold: u64,
    pub check_interval: u64,
    pub enable_check: bool,
    pub strongly_advise_update_threshold: u64,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            advise_update_threshold: 75,
            check_interval: 120,
            enable_check: true,
            strongly_advise_update_threshold: 200,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundsConfig {
    pub battery: bool,
    pub pomodoro: bool,
    pub theme: String,
}

impl Default for SoundsConfig {
    fn default() -> Self {
        Self {
            battery: false,
            pomodoro: false,
            theme: "freedesktop".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidebarCornerOpenConfig {
    pub bottom: bool,
    pub bottom_left_action: String,
    pub bottom_right_action: String,
    pub clickless: bool,
    pub clickless_corner_end: bool,
    pub clickless_corner_vertical_offset: u64,
    pub corner_region_height: u64,
    pub corner_region_width: u64,
    pub enable: bool,
    pub value_scroll: bool,
    pub visualize: bool,
}

impl Default for SidebarCornerOpenConfig {
    fn default() -> Self {
        Self {
            bottom: true,
            bottom_left_action: "sidebarLeftOpen".into(),
            bottom_right_action: "sidebarRightOpen".into(),
            clickless: true,
            clickless_corner_end: true,
            clickless_corner_vertical_offset: 1,
            corner_region_height: 5,
            corner_region_width: 250,
            enable: true,
            value_scroll: true,
            visualize: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub appearance: AppearanceConfig,
    pub bar: BarConfig,
    pub background: BackgroundConfig,
    pub battery: BatteryConfig,
    pub calendar_locale: String,
    pub language: LanguageConfig,
    pub light: LightConfig,
    pub lock: LockConfig,
    pub media_filter_duplicate_players: bool,
    pub notifications: NotificationsConfig,
    pub osd: OsdConfig,
    pub panel_family: String,
    pub policies: PoliciesConfig,
    pub profile: ProfileConfig,
    pub resources: ResourcesConfig,
    pub session: SessionConfig,
    pub sidebar_corner_open: SidebarCornerOpenConfig,
    pub sounds: SoundsConfig,
    pub time: TimeConfig,
    pub tray: TrayConfig,
    pub updates: UpdatesConfig,
    /// Optional top-level `weather.*` override (canonical weather config lives at `bar.weather`).
    pub top_level_weather: Option<WeatherConfig>,
    pub raw_sections: JsonValue,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: AppearanceConfig::default(),
            bar: BarConfig::default(),
            background: BackgroundConfig::default(),
            battery: BatteryConfig::default(),
            calendar_locale: "en-GB".into(),
            language: LanguageConfig::default(),
            light: LightConfig::default(),
            lock: LockConfig::default(),
            media_filter_duplicate_players: true,
            notifications: NotificationsConfig::default(),
            osd: OsdConfig::default(),
            panel_family: "ii".into(),
            policies: PoliciesConfig::default(),
            profile: ProfileConfig::default(),
            resources: ResourcesConfig::default(),
            session: SessionConfig::default(),
            sidebar_corner_open: SidebarCornerOpenConfig::default(),
            sounds: SoundsConfig::default(),
            time: TimeConfig::default(),
            tray: TrayConfig::default(),
            updates: UpdatesConfig::default(),
            top_level_weather: None,
            raw_sections: JsonValue::empty_object(),
        }
    }
}

impl Config {
    /// Returns the active weather config (`bar.weather` or optional top-level `weather`).
    pub fn weather(&self) -> &WeatherConfig {
        self.top_level_weather.as_ref().unwrap_or(&self.bar.weather)
    }

    pub fn from_json(root: &JsonValue) -> Self {
        let d = Self::default();
        let bat = child(root, "battery");
        let lang = child(root, "language");
        let tr = child(lang, "translator");
        let light = child(root, "light");
        let night = child(light, "night");
        let lock = child(root, "lock");
        let lb = child(lock, "blur");
        let ls = child(lock, "security");
        let not = child(root, "notifications");
        let osd = child(root, "osd");
        let pol = child(root, "policies");
        let prof = child(root, "profile");
        let res = child(root, "resources");
        let sess_opt = root.get("session");
        let sess = sess_opt.unwrap_or(&JsonValue::Null);
        let co = child(child(root, "sidebar"), "cornerOpen");
        let snd = child(root, "sounds");
        let tm = child(root, "time");
        let pom = child(tm, "pomodoro");
        let tray = child(root, "tray");
        let upd = child(root, "updates");

        Self {
            appearance: AppearanceConfig::from_json(child(root, "appearance")),
            bar: BarConfig::from_json(child(root, "bar")),
            background: BackgroundConfig::from_json(child(root, "background")),
            battery: BatteryConfig {
                automatic_suspend: b(bat, "automaticSuspend", d.battery.automatic_suspend),
                critical: u(bat, "critical", d.battery.critical),
                full: u(bat, "full", d.battery.full),
                low: u(bat, "low", d.battery.low),
                peripheral_critical: u(bat, "peripheralCritical", d.battery.peripheral_critical),
                peripheral_low: u(bat, "peripheralLow", d.battery.peripheral_low),
                peripheral_notify: b(bat, "peripheralNotify", d.battery.peripheral_notify),
                suspend: u(bat, "suspend", d.battery.suspend),
            },
            calendar_locale: s(child(root, "calendar"), "locale", &d.calendar_locale),
            language: LanguageConfig {
                translator_engine: s(tr, "engine", &d.language.translator_engine),
                translator_source_language: s(tr, "sourceLanguage", &d.language.translator_source_language),
                translator_target_language: s(tr, "targetLanguage", &d.language.translator_target_language),
                ui: s(lang, "ui", &d.language.ui),
            },
            light: LightConfig {
                anti_flashbang_enable: b(child(light, "antiFlashbang"), "enable", d.light.anti_flashbang_enable),
                night: LightNightConfig {
                    automatic: b(night, "automatic", d.light.night.automatic),
                    color_temperature: u(night, "colorTemperature", d.light.night.color_temperature),
                    from: s(night, "from", &d.light.night.from),
                    to: s(night, "to", &d.light.night.to),
                },
            },
            lock: LockConfig {
                blur: LockBlurConfig {
                    enable: b(lb, "enable", d.lock.blur.enable),
                    extra_zoom: f(lb, "extraZoom", d.lock.blur.extra_zoom),
                    radius: f(lb, "radius", d.lock.blur.radius),
                    size: u(lb, "size", d.lock.blur.size),
                },
                center_clock: b(lock, "centerClock", d.lock.center_clock),
                launch_on_startup: b(lock, "launchOnStartup", d.lock.launch_on_startup),
                material_shape_chars: b(lock, "materialShapeChars", d.lock.material_shape_chars),
                security: LockSecurityConfig {
                    require_password_to_power: b(ls, "requirePasswordToPower", d.lock.security.require_password_to_power),
                    unlock_keyring: b(ls, "unlockKeyring", d.lock.security.unlock_keyring),
                },
                show_locked_text: b(lock, "showLockedText", d.lock.show_locked_text),
                show_media: b(lock, "showMedia", d.lock.show_media),
                show_toolbars: b(lock, "showToolbars", d.lock.show_toolbars),
                show_widgets: b(lock, "showWidgets", d.lock.show_widgets),
                use_hyprlock: b(lock, "useHyprlock", d.lock.use_hyprlock),
            },
            media_filter_duplicate_players: b(
                child(root, "media"),
                "filterDuplicatePlayers",
                d.media_filter_duplicate_players,
            ),
            notifications: NotificationsConfig {
                position: s(not, "position", &d.notifications.position),
                timeout: u(not, "timeout", d.notifications.timeout),
            },
            osd: OsdConfig {
                timeout: u(osd, "timeout", d.osd.timeout),
            },
            panel_family: s(root, "panelFamily", &d.panel_family),
            policies: PoliciesConfig {
                ai: i(pol, "ai", d.policies.ai),
                weeb: i(pol, "weeb", d.policies.weeb),
            },
            profile: ProfileConfig {
                avatar_path: s(prof, "avatarPath", &d.profile.avatar_path),
                avatar_picture: s(prof, "avatarPicture", &d.profile.avatar_picture),
                description_text: s(prof, "descriptionText", &d.profile.description_text),
                display_name: s(prof, "displayName", &d.profile.display_name),
                online_presets: b(prof, "onlinePresets", d.profile.online_presets),
                upload_guide_seen: b(prof, "uploadGuideSeen", d.profile.upload_guide_seen),
            },
            resources: ResourcesConfig {
                history_length: u(res, "historyLength", d.resources.history_length),
                update_interval: u(res, "updateInterval", d.resources.update_interval),
            },
            session: SessionConfig {
                present: sess_opt.is_some(),
                confirm_actions: b(sess, "confirmActions", false),
                show_warnings: b(sess, "showWarnings", true),
            },
            sidebar_corner_open: SidebarCornerOpenConfig {
                bottom: b(co, "bottom", d.sidebar_corner_open.bottom),
                bottom_left_action: s(co, "bottomLeftAction", &d.sidebar_corner_open.bottom_left_action),
                bottom_right_action: s(co, "bottomRightAction", &d.sidebar_corner_open.bottom_right_action),
                clickless: b(co, "clickless", d.sidebar_corner_open.clickless),
                clickless_corner_end: b(co, "clicklessCornerEnd", d.sidebar_corner_open.clickless_corner_end),
                clickless_corner_vertical_offset: u(
                    co,
                    "clicklessCornerVerticalOffset",
                    d.sidebar_corner_open.clickless_corner_vertical_offset,
                ),
                corner_region_height: u(co, "cornerRegionHeight", d.sidebar_corner_open.corner_region_height),
                corner_region_width: u(co, "cornerRegionWidth", d.sidebar_corner_open.corner_region_width),
                enable: b(co, "enable", d.sidebar_corner_open.enable),
                value_scroll: b(co, "valueScroll", d.sidebar_corner_open.value_scroll),
                visualize: b(co, "visualize", d.sidebar_corner_open.visualize),
            },
            sounds: SoundsConfig {
                battery: b(snd, "battery", d.sounds.battery),
                pomodoro: b(snd, "pomodoro", d.sounds.pomodoro),
                theme: s(snd, "theme", &d.sounds.theme),
            },
            time: TimeConfig {
                date_format: s(tm, "dateFormat", &d.time.date_format),
                date_with_year_format: s(tm, "dateWithYearFormat", &d.time.date_with_year_format),
                format: s(tm, "format", &d.time.format),
                pomodoro: PomodoroConfig {
                    break_time: u(pom, "breakTime", d.time.pomodoro.break_time),
                    cycles_before_long_break: u(pom, "cyclesBeforeLongBreak", d.time.pomodoro.cycles_before_long_break),
                    focus: u(pom, "focus", d.time.pomodoro.focus),
                    long_break: u(pom, "longBreak", d.time.pomodoro.long_break),
                },
                second_precision: b(tm, "secondPrecision", d.time.second_precision),
                short_date_format: s(tm, "shortDateFormat", &d.time.short_date_format),
                show_date: b(tm, "showDate", d.time.show_date),
            },
            tray: TrayConfig {
                filter_passive: b(tray, "filterPassive", d.tray.filter_passive),
                invert_pinned_items: b(tray, "invertPinnedItems", d.tray.invert_pinned_items),
                monochrome_icons: b(tray, "monochromeIcons", d.tray.monochrome_icons),
                pinned_items: tray
                    .get_string_vec("pinnedItems")
                    .unwrap_or(d.tray.pinned_items),
                show_item_id: b(tray, "showItemId", d.tray.show_item_id),
            },
            updates: UpdatesConfig {
                advise_update_threshold: u(upd, "adviseUpdateThreshold", d.updates.advise_update_threshold),
                check_interval: u(upd, "checkInterval", d.updates.check_interval),
                enable_check: b(upd, "enableCheck", d.updates.enable_check),
                strongly_advise_update_threshold: u(
                    upd,
                    "stronglyAdviseUpdateThreshold",
                    d.updates.strongly_advise_update_threshold,
                ),
            },
            top_level_weather: root.get("weather").map(WeatherConfig::from_json),
            raw_sections: root.clone(),
        }
    }

    /// Merges typed fields back into `target`, preserving all unknown keys at every depth.
    pub fn write_into(&self, target: &mut JsonValue) {
        self.appearance.write_to(target.child_object_mut("appearance"));
        self.background.write_to(target.child_object_mut("background"));
        self.bar.write_to(target.child_object_mut("bar"));

        let bat = target.child_object_mut("battery");
        bat.set_key("automaticSuspend", JsonValue::from_bool(self.battery.automatic_suspend));
        bat.set_key("critical", JsonValue::from_u64(self.battery.critical));
        bat.set_key("full", JsonValue::from_u64(self.battery.full));
        bat.set_key("low", JsonValue::from_u64(self.battery.low));
        bat.set_key("peripheralCritical", JsonValue::from_u64(self.battery.peripheral_critical));
        bat.set_key("peripheralLow", JsonValue::from_u64(self.battery.peripheral_low));
        bat.set_key("peripheralNotify", JsonValue::from_bool(self.battery.peripheral_notify));
        bat.set_key("suspend", JsonValue::from_u64(self.battery.suspend));

        target
            .child_object_mut("calendar")
            .set_key("locale", JsonValue::from_str_val(&self.calendar_locale));

        let lang = target.child_object_mut("language");
        let tr = lang.child_object_mut("translator");
        tr.set_key("engine", JsonValue::from_str_val(&self.language.translator_engine));
        tr.set_key("sourceLanguage", JsonValue::from_str_val(&self.language.translator_source_language));
        tr.set_key("targetLanguage", JsonValue::from_str_val(&self.language.translator_target_language));
        lang.set_key("ui", JsonValue::from_str_val(&self.language.ui));

        let light = target.child_object_mut("light");
        light
            .child_object_mut("antiFlashbang")
            .set_key("enable", JsonValue::from_bool(self.light.anti_flashbang_enable));
        let night = light.child_object_mut("night");
        night.set_key("automatic", JsonValue::from_bool(self.light.night.automatic));
        night.set_key("colorTemperature", JsonValue::from_u64(self.light.night.color_temperature));
        night.set_key("from", JsonValue::from_str_val(&self.light.night.from));
        night.set_key("to", JsonValue::from_str_val(&self.light.night.to));

        let lock = target.child_object_mut("lock");
        let lb = lock.child_object_mut("blur");
        lb.set_key("enable", JsonValue::from_bool(self.lock.blur.enable));
        lb.set_key("extraZoom", JsonValue::from_f64(self.lock.blur.extra_zoom));
        lb.set_key("radius", JsonValue::from_f64(self.lock.blur.radius));
        lb.set_key("size", JsonValue::from_u64(self.lock.blur.size));
        lock.set_key("centerClock", JsonValue::from_bool(self.lock.center_clock));
        lock.set_key("launchOnStartup", JsonValue::from_bool(self.lock.launch_on_startup));
        lock.set_key("materialShapeChars", JsonValue::from_bool(self.lock.material_shape_chars));
        let ls = lock.child_object_mut("security");
        ls.set_key("requirePasswordToPower", JsonValue::from_bool(self.lock.security.require_password_to_power));
        ls.set_key("unlockKeyring", JsonValue::from_bool(self.lock.security.unlock_keyring));
        lock.set_key("showLockedText", JsonValue::from_bool(self.lock.show_locked_text));
        lock.set_key("showMedia", JsonValue::from_bool(self.lock.show_media));
        lock.set_key("showToolbars", JsonValue::from_bool(self.lock.show_toolbars));
        lock.set_key("showWidgets", JsonValue::from_bool(self.lock.show_widgets));
        lock.set_key("useHyprlock", JsonValue::from_bool(self.lock.use_hyprlock));

        target
            .child_object_mut("media")
            .set_key("filterDuplicatePlayers", JsonValue::from_bool(self.media_filter_duplicate_players));

        let not = target.child_object_mut("notifications");
        not.set_key("position", JsonValue::from_str_val(&self.notifications.position));
        not.set_key("timeout", JsonValue::from_u64(self.notifications.timeout));

        target
            .child_object_mut("osd")
            .set_key("timeout", JsonValue::from_u64(self.osd.timeout));
        target.set_key("panelFamily", JsonValue::from_str_val(&self.panel_family));

        let pol = target.child_object_mut("policies");
        pol.set_key("ai", JsonValue::from_i64(self.policies.ai));
        pol.set_key("weeb", JsonValue::from_i64(self.policies.weeb));

        let prof = target.child_object_mut("profile");
        prof.set_key("avatarPath", JsonValue::from_str_val(&self.profile.avatar_path));
        prof.set_key("avatarPicture", JsonValue::from_str_val(&self.profile.avatar_picture));
        prof.set_key("descriptionText", JsonValue::from_str_val(&self.profile.description_text));
        prof.set_key("displayName", JsonValue::from_str_val(&self.profile.display_name));
        prof.set_key("onlinePresets", JsonValue::from_bool(self.profile.online_presets));
        prof.set_key("uploadGuideSeen", JsonValue::from_bool(self.profile.upload_guide_seen));

        let res = target.child_object_mut("resources");
        res.set_key("historyLength", JsonValue::from_u64(self.resources.history_length));
        res.set_key("updateInterval", JsonValue::from_u64(self.resources.update_interval));

        if self.session.present {
            let sess = target.child_object_mut("session");
            sess.set_key("confirmActions", JsonValue::from_bool(self.session.confirm_actions));
            sess.set_key("showWarnings", JsonValue::from_bool(self.session.show_warnings));
        }

        let co = target.child_object_mut("sidebar").child_object_mut("cornerOpen");
        co.set_key("bottom", JsonValue::from_bool(self.sidebar_corner_open.bottom));
        co.set_key("bottomLeftAction", JsonValue::from_str_val(&self.sidebar_corner_open.bottom_left_action));
        co.set_key("bottomRightAction", JsonValue::from_str_val(&self.sidebar_corner_open.bottom_right_action));
        co.set_key("clickless", JsonValue::from_bool(self.sidebar_corner_open.clickless));
        co.set_key("clicklessCornerEnd", JsonValue::from_bool(self.sidebar_corner_open.clickless_corner_end));
        co.set_key("clicklessCornerVerticalOffset", JsonValue::from_u64(self.sidebar_corner_open.clickless_corner_vertical_offset));
        co.set_key("cornerRegionHeight", JsonValue::from_u64(self.sidebar_corner_open.corner_region_height));
        co.set_key("cornerRegionWidth", JsonValue::from_u64(self.sidebar_corner_open.corner_region_width));
        co.set_key("enable", JsonValue::from_bool(self.sidebar_corner_open.enable));
        co.set_key("valueScroll", JsonValue::from_bool(self.sidebar_corner_open.value_scroll));
        co.set_key("visualize", JsonValue::from_bool(self.sidebar_corner_open.visualize));

        let snd = target.child_object_mut("sounds");
        snd.set_key("battery", JsonValue::from_bool(self.sounds.battery));
        snd.set_key("pomodoro", JsonValue::from_bool(self.sounds.pomodoro));
        snd.set_key("theme", JsonValue::from_str_val(&self.sounds.theme));

        let tm = target.child_object_mut("time");
        tm.set_key("dateFormat", JsonValue::from_str_val(&self.time.date_format));
        tm.set_key("dateWithYearFormat", JsonValue::from_str_val(&self.time.date_with_year_format));
        tm.set_key("format", JsonValue::from_str_val(&self.time.format));
        let pom = tm.child_object_mut("pomodoro");
        pom.set_key("breakTime", JsonValue::from_u64(self.time.pomodoro.break_time));
        pom.set_key("cyclesBeforeLongBreak", JsonValue::from_u64(self.time.pomodoro.cycles_before_long_break));
        pom.set_key("focus", JsonValue::from_u64(self.time.pomodoro.focus));
        pom.set_key("longBreak", JsonValue::from_u64(self.time.pomodoro.long_break));
        tm.set_key("secondPrecision", JsonValue::from_bool(self.time.second_precision));
        tm.set_key("shortDateFormat", JsonValue::from_str_val(&self.time.short_date_format));
        tm.set_key("showDate", JsonValue::from_bool(self.time.show_date));

        let tray = target.child_object_mut("tray");
        tray.set_key("filterPassive", JsonValue::from_bool(self.tray.filter_passive));
        tray.set_key("invertPinnedItems", JsonValue::from_bool(self.tray.invert_pinned_items));
        tray.set_key("monochromeIcons", JsonValue::from_bool(self.tray.monochrome_icons));
        tray.set_key("pinnedItems", JsonValue::from_string_vec(&self.tray.pinned_items));
        tray.set_key("showItemId", JsonValue::from_bool(self.tray.show_item_id));

        let upd = target.child_object_mut("updates");
        upd.set_key("adviseUpdateThreshold", JsonValue::from_u64(self.updates.advise_update_threshold));
        upd.set_key("checkInterval", JsonValue::from_u64(self.updates.check_interval));
        upd.set_key("enableCheck", JsonValue::from_bool(self.updates.enable_check));
        upd.set_key("stronglyAdviseUpdateThreshold", JsonValue::from_u64(self.updates.strongly_advise_update_threshold));

        if let Some(w) = &self.top_level_weather {
            w.write_to(target.child_object_mut("weather"));
        }
    }
}

/// Lossless config document retaining the full ordered JSON tree alongside the typed `Config`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigDocument {
    pub config: Config,
    raw: JsonValue,
}

impl Default for ConfigDocument {
    fn default() -> Self {
        let config = Config::default();
        let mut raw = JsonValue::empty_object();
        config.write_into(&mut raw);
        Self { config, raw }
    }
}

impl ConfigDocument {
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw = JsonValue::parse(text)?;
        if !matches!(raw, JsonValue::Object(_)) {
            return Err("config root must be a JSON object".to_string());
        }
        let config = Config::from_json(&raw);
        Ok(Self { config, raw })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("failed to parse {}: {e}", path.display()))
    }

    /// Loads `path` or falls back cleanly to defaults with a diagnostic warning message.
    pub fn load_or_default(path: &Path) -> (Self, Option<String>) {
        if !path.exists() {
            return (Self::default(), None);
        }
        match Self::load(path) {
            Ok(doc) => (doc, None),
            Err(err) => (Self::default(), Some(err)),
        }
    }

    pub fn raw(&self) -> &JsonValue {
        &self.raw
    }

    pub fn get_raw(&self, dot_path: &str) -> Option<&JsonValue> {
        self.raw.get_path(dot_path)
    }

    /// Updates an arbitrary dot-separated path (typed or unknown) and refreshes `self.config`.
    pub fn set_raw(&mut self, dot_path: &str, value: JsonValue) {
        self.config.write_into(&mut self.raw);
        self.raw.set_path(dot_path, value);
        self.config = Config::from_json(&self.raw);
    }

    /// Serializes the document back to pretty JSON, preserving all unknown keys and ordering.
    pub fn to_json_pretty(&self) -> String {
        let mut merged = self.raw.clone();
        self.config.write_into(&mut merged);
        merged.to_json_pretty()
    }

    /// Atomically writes the merged JSON back to `path` (temp file + fsync + optional backup + rename).
    pub fn save_atomic(&mut self, path: &Path, backup_existing: bool) -> Result<(), String> {
        self.config.write_into(&mut self.raw);
        let serialized = self.raw.to_json_pretty();
        atomic_write(path, serialized.as_bytes(), backup_existing)
    }
}
