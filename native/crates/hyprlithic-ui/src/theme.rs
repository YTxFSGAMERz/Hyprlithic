//! `AppearanceTokens` mirroring `modules/common/Appearance.qml` + `config.json`.
//!
//! Includes all M3 color roles, `autoBackgroundTransparency` quadratic formula,
//! `contentTransparency`, `rounding.*`, `sizes.*`, `font.*`, `cornerStyle: 6`
//! Split Hug geometry constants, `borderless: "pills"`, and smart light-mode
//! glass text contrast overrides.

use crate::ffi::{Color, Edge, GlassParams, ThemeColors};

/// Bar corner style enum matching `Config.qml` `bar.cornerStyle` (0..=6).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CornerStyle {
    /// Full-width edge bar + `RoundCorner` screen corners (`barHeight = 40`).
    Hug = 0,
    /// Inset floating bar (`gapsOut = 5`, `radius = 18`, `barHeight = 50`).
    Float = 1,
    /// Transparent bar container; groups use `colUiBackground` (`midRadius = 8`, `exclusiveZone = 34`).
    PlainRect = 2,
    /// Floating pill wrappers per side/center (`barHeight = 40`).
    Material = 3,
    /// Edge-attached M3 tab wrappers (`barHeight = 44`, `exclusiveZone = 44`).
    MaterialHug = 4,
    /// Full-width panel (`panelRadius = 10`, `barHeight = 44`, `exclusiveZone = 44`).
    Panel = 5,
    /// Active default in `config.json`: 3 edge-attached Split Hug tabs (`barHeight = 44`, `screenRounding = 23`).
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

    #[inline]
    pub const fn is_material(self) -> bool {
        matches!(self, Self::Material | Self::MaterialHug)
    }

    #[inline]
    pub const fn is_split_hug(self) -> bool {
        matches!(self, Self::SplitHug)
    }

    #[inline]
    pub const fn is_panel(self) -> bool {
        matches!(self, Self::Panel)
    }

    #[inline]
    pub const fn has_tabs(self) -> bool {
        matches!(self, Self::MaterialHug | Self::SplitHug)
    }

    #[inline]
    pub const fn use_tab_wrapper(self) -> bool {
        matches!(self, Self::Material | Self::MaterialHug | Self::SplitHug)
    }
}

/// Group borderless strip style matching `bar.borderless`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BorderlessMode {
    #[default]
    Pills,
    Separated,
    Segmented,
    Transparent,
}

impl BorderlessMode {
    pub fn from_name(name: &str) -> Self {
        match name {
            "separated" => Self::Separated,
            "segmented" => Self::Segmented,
            "transparent" => Self::Transparent,
            _ => Self::Pills,
        }
    }
}

/// Tooltip visual style matching `bar.tooltips.style`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TooltipStyle {
    Default,
    #[default]
    Morph,
}

impl TooltipStyle {
    pub fn from_name(name: &str) -> Self {
        match name {
            "morph" => Self::Morph,
            _ => Self::Default,
        }
    }
}

/// Theme mode matching `appearance.themeMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    #[default]
    Smart,
    Light,
    Dark,
}

/// UI background variant matching `appearance.uiBackground`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UiBackground {
    #[default]
    Themed,
    Oled,
}

/// M3 color role palette (defaults verbatim from `Appearance.qml` dark mode).
#[derive(Debug, Clone, PartialEq)]
pub struct M3Colors {
    pub darkmode: bool,
    pub transparent: bool,
    pub background: Color,
    pub on_background: Color,
    pub surface: Color,
    pub surface_dim: Color,
    pub surface_bright: Color,
    pub surface_container_lowest: Color,
    pub surface_container_low: Color,
    pub surface_container: Color,
    pub surface_container_high: Color,
    pub surface_container_highest: Color,
    pub on_surface: Color,
    pub surface_variant: Color,
    pub on_surface_variant: Color,
    pub inverse_surface: Color,
    pub inverse_on_surface: Color,
    pub surface_tint: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub inverse_primary: Color,
    pub secondary: Color,
    pub on_secondary: Color,
    pub secondary_container: Color,
    pub on_secondary_container: Color,
    pub tertiary: Color,
    pub on_tertiary: Color,
    pub tertiary_container: Color,
    pub on_tertiary_container: Color,
    pub error: Color,
    pub on_error: Color,
    pub error_container: Color,
    pub on_error_container: Color,
    pub outline: Color,
    pub outline_variant: Color,
    pub shadow: Color,
    pub scrim: Color,
    pub primary_fixed: Color,
    pub primary_fixed_dim: Color,
    pub on_primary_fixed: Color,
    pub on_primary_fixed_variant: Color,
    pub secondary_fixed: Color,
    pub secondary_fixed_dim: Color,
    pub on_secondary_fixed: Color,
    pub on_secondary_fixed_variant: Color,
    pub tertiary_fixed: Color,
    pub tertiary_fixed_dim: Color,
    pub on_tertiary_fixed: Color,
    pub on_tertiary_fixed_variant: Color,
    pub success: Color,
    pub on_success: Color,
    pub success_container: Color,
    pub on_success_container: Color,
    pub term: [Color; 16],
}

fn hx(s: &str) -> Color {
    Color::from_hex(s).unwrap_or(Color::BLACK)
}

impl Default for M3Colors {
    fn default() -> Self {
        Self::dark_default()
    }
}

impl M3Colors {
    /// Exact dark-mode defaults from `modules/common/Appearance.qml`.
    pub fn dark_default() -> Self {
        Self {
            darkmode: true,
            transparent: false,
            background: hx("#141313"),
            on_background: hx("#e6e1e1"),
            surface: hx("#141313"),
            surface_dim: hx("#141313"),
            surface_bright: hx("#3a3939"),
            surface_container_lowest: hx("#0f0e0e"),
            surface_container_low: hx("#1c1b1c"),
            surface_container: hx("#201f20"),
            surface_container_high: hx("#2b2a2a"),
            surface_container_highest: hx("#363435"),
            on_surface: hx("#e6e1e1"),
            surface_variant: hx("#49464a"),
            on_surface_variant: hx("#cbc5ca"),
            inverse_surface: hx("#e6e1e1"),
            inverse_on_surface: hx("#313030"),
            surface_tint: hx("#cbc4cb"),
            primary: hx("#cbc4cb"),
            on_primary: hx("#322f34"),
            primary_container: hx("#2d2a2f"),
            on_primary_container: hx("#bcb6bc"),
            inverse_primary: hx("#615d63"),
            secondary: hx("#cac5c8"),
            on_secondary: hx("#323032"),
            secondary_container: hx("#4d4b4d"),
            on_secondary_container: hx("#ece6e9"),
            tertiary: hx("#d1c3c6"),
            on_tertiary: hx("#372e30"),
            tertiary_container: hx("#31292b"),
            on_tertiary_container: hx("#c1b4b7"),
            error: hx("#ffb4ab"),
            on_error: hx("#690005"),
            error_container: hx("#93000a"),
            on_error_container: hx("#ffdad6"),
            outline: hx("#948f94"),
            outline_variant: hx("#49464a"),
            shadow: hx("#000000"),
            scrim: hx("#000000"),
            primary_fixed: hx("#e7e0e7"),
            primary_fixed_dim: hx("#cbc4cb"),
            on_primary_fixed: hx("#1d1b1f"),
            on_primary_fixed_variant: hx("#49454b"),
            secondary_fixed: hx("#e6e1e4"),
            secondary_fixed_dim: hx("#cac5c8"),
            on_secondary_fixed: hx("#1d1b1d"),
            on_secondary_fixed_variant: hx("#484648"),
            tertiary_fixed: hx("#eddfe1"),
            tertiary_fixed_dim: hx("#d1c3c6"),
            on_tertiary_fixed: hx("#211a1c"),
            on_tertiary_fixed_variant: hx("#4e4447"),
            success: hx("#B5CCBA"),
            on_success: hx("#213528"),
            success_container: hx("#374B3E"),
            on_success_container: hx("#D1E9D6"),
            term: [
                hx("#EDE4E4"),
                hx("#B52755"),
                hx("#A97363"),
                hx("#AF535D"),
                hx("#A67F7C"),
                hx("#B2416B"),
                hx("#8D76AD"),
                hx("#272022"),
                hx("#0E0D0D"),
                hx("#B52755"),
                hx("#A97363"),
                hx("#AF535D"),
                hx("#A67F7C"),
                hx("#B2416B"),
                hx("#8D76AD"),
                hx("#221A1A"),
            ],
        }
    }

    /// Clean M3 light-mode palette (useful for smart light-mode switching & tests).
    pub fn light_default() -> Self {
        Self {
            darkmode: false,
            background: hx("#faf9f9"),
            on_background: hx("#1b1b1b"),
            surface: hx("#faf9f9"),
            surface_dim: hx("#dad9d9"),
            surface_bright: hx("#faf9f9"),
            surface_container_lowest: hx("#ffffff"),
            surface_container_low: hx("#f4f3f3"),
            surface_container: hx("#eeeded"),
            surface_container_high: hx("#e9e7e7"),
            surface_container_highest: hx("#e3e2e2"),
            on_surface: hx("#1b1b1b"),
            surface_variant: hx("#e5e1e6"),
            on_surface_variant: hx("#49464a"),
            inverse_surface: hx("#313030"),
            inverse_on_surface: hx("#f2f0f0"),
            surface_tint: hx("#615d63"),
            primary: hx("#615d63"),
            on_primary: hx("#ffffff"),
            primary_container: hx("#e7e0e7"),
            on_primary_container: hx("#1d1b1f"),
            inverse_primary: hx("#cbc4cb"),
            secondary: hx("#605d60"),
            on_secondary: hx("#ffffff"),
            secondary_container: hx("#e6e1e4"),
            on_secondary_container: hx("#1d1b1d"),
            tertiary: hx("#685a5e"),
            on_tertiary: hx("#ffffff"),
            tertiary_container: hx("#eddfe1"),
            on_tertiary_container: hx("#211a1c"),
            error: hx("#ba1a1a"),
            on_error: hx("#ffffff"),
            error_container: hx("#ffdad6"),
            on_error_container: hx("#410002"),
            outline: hx("#7a757a"),
            outline_variant: hx("#cbc5ca"),
            ..Self::dark_default()
        }
    }
}

/// Derived semantic color roles matching `Appearance.qml`'s `colors.*` object.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedColors {
    pub layer0_base: Color,
    pub layer0: Color,
    pub ui_background: Color,
    pub ui_popup_background: Color,
    pub ui_surface_container: Color,
    pub layer0_border: Color,
    pub layer0_hover: Color,
    pub layer0_active: Color,
    pub on_layer0: Color,

    pub layer1_base: Color,
    pub layer1: Color,
    pub layer1_hover: Color,
    pub layer1_active: Color,
    pub on_layer1: Color,
    pub on_layer1_inactive: Color,

    pub layer2_base: Color,
    pub layer2: Color,
    pub layer2_hover: Color,
    pub layer2_active: Color,
    pub layer2_disabled: Color,
    pub on_layer2: Color,
    pub on_layer2_disabled: Color,

    pub layer3_base: Color,
    pub layer3: Color,
    pub layer3_hover: Color,
    pub layer3_active: Color,
    pub on_layer3: Color,

    pub layer4_base: Color,
    pub layer4: Color,
    pub layer4_hover: Color,
    pub layer4_active: Color,
    pub on_layer4: Color,

    pub primary: Color,
    pub primary_hover: Color,
    pub primary_active: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub primary_container_hover: Color,
    pub primary_container_active: Color,
    pub on_primary_container: Color,

    pub secondary: Color,
    pub secondary_hover: Color,
    pub secondary_active: Color,
    pub on_secondary: Color,
    pub secondary_container: Color,
    pub secondary_container_hover: Color,
    pub secondary_container_active: Color,
    pub on_secondary_container: Color,

    pub tertiary: Color,
    pub tertiary_hover: Color,
    pub tertiary_active: Color,
    pub on_tertiary: Color,
    pub tertiary_container: Color,
    pub tertiary_container_hover: Color,
    pub tertiary_container_active: Color,
    pub on_tertiary_container: Color,

    pub error: Color,
    pub error_hover: Color,
    pub error_active: Color,
    pub on_error: Color,
    pub error_container: Color,
    pub error_container_hover: Color,
    pub error_container_active: Color,
    pub on_error_container: Color,

    pub success: Color,
    pub on_success: Color,
    pub success_container: Color,
    pub on_success_container: Color,

    pub background_surface_container: Color,
    pub surface_container_low: Color,
    pub surface_container: Color,
    pub surface_container_high: Color,
    pub surface_container_highest: Color,
    pub surface_container_highest_hover: Color,
    pub surface_container_highest_active: Color,
    pub on_surface: Color,
    pub on_surface_variant: Color,
    pub outline: Color,
    pub outline_variant: Color,

    pub tooltip: Color,
    pub on_tooltip: Color,
    pub scrim: Color,
    pub shadow: Color,
}

impl DerivedColors {
    /// Mirrors `Appearance.qml`'s `getColorFromName(name)`.
    pub fn get_by_name(&self, name: &str) -> Color {
        match name {
            "primary" => self.primary,
            "secondary" => self.secondary,
            "tertiary" => self.tertiary,
            "primaryContainer" => self.primary_container,
            "secondaryContainer" => self.secondary_container,
            "tertiaryContainer" => self.tertiary_container,
            "layer0" => self.layer0,
            "layer1" => self.layer1,
            "layer2" => self.layer2,
            "layer3" => self.layer3,
            "layer0Border" => self.layer0_border,
            "surfaceContainer" => self.surface_container,
            "onPrimary" => self.on_primary,
            "onSecondary" => self.on_secondary,
            "onTertiary" => self.on_tertiary,
            "onPrimaryContainer" => self.on_primary_container,
            "onSecondaryContainer" => self.on_secondary_container,
            "onTertiaryContainer" => self.on_tertiary_container,
            "onSurface" => self.on_surface,
            "onSurfaceVariant" => self.on_surface_variant,
            "onLayer0" => self.on_layer0,
            "onLayer1" => self.on_layer1,
            "error" => self.error,
            "onError" => self.on_error,
            "errorContainer" => self.error_container,
            "success" => self.success,
            "transparent" => Color::TRANSPARENT,
            "black" => Color::BLACK,
            "white" => Color::WHITE,
            _ => self.primary_container,
        }
    }

    /// Resolve matching foreground role for a background color name (used by `BarGroup`).
    pub fn on_color_for_name(&self, name: &str) -> Color {
        match name {
            "surfaceContainer" => self.on_surface,
            "onError" => self.error,
            "onLayer0" => self.layer0,
            "primary" => self.on_primary,
            "secondary" => self.on_secondary,
            "tertiary" => self.on_tertiary,
            "primaryContainer" => self.on_primary_container,
            "secondaryContainer" => self.on_secondary_container,
            "tertiaryContainer" => self.on_tertiary_container,
            "error" => self.on_error,
            "errorContainer" => self.on_error_container,
            "success" => self.on_success,
            "successContainer" => self.on_success_container,
            "layer0" => self.on_layer0,
            "layer1" => self.on_layer1,
            "layer2" => self.on_layer2,
            "layer3" => self.on_layer3,
            "black" => Color::WHITE,
            "white" => hx("#111111"),
            _ => self.on_layer1,
        }
    }
}

/// `Appearance.rounding.*` constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppearanceRounding {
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
    /// `StyledPopup` card radius = `large + 5` (28 px).
    pub popup_card: f32,
    /// `StyledPopup` morph concave fillet radius (10 px).
    pub morph_fillet: f32,
}

impl Default for AppearanceRounding {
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
            popup_card: 28.0,
            morph_fillet: 10.0,
        }
    }
}

/// `Appearance.sizes.*` constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppearanceSizes {
    pub base_bar_height: f32,
    pub elevation_margin: f32,
    pub fab_shadow_radius: f32,
    pub fab_hovered_shadow_radius: f32,
    pub hyprland_gaps_out: f32,
    pub bar_shorten_threshold: f32,
    pub bar_hella_shorten_threshold: f32,
    pub media_controls_width: f32,
    pub media_controls_height: f32,
    pub notification_popup_width: f32,
    pub osd_width: f32,
    pub search_width_collapsed: f32,
    pub search_width: f32,
    pub sidebar_width: f32,
    pub sidebar_width_extended: f32,
    pub base_vertical_bar_width: f32,
    pub wallpaper_selector_width: f32,
    pub wallpaper_selector_height: f32,
    pub wallpaper_selector_item_margins: f32,
    pub wallpaper_selector_item_padding: f32,
    pub frame_thickness: f32,
}

impl Default for AppearanceSizes {
    fn default() -> Self {
        Self {
            base_bar_height: 40.0,
            elevation_margin: 10.0,
            fab_shadow_radius: 5.0,
            fab_hovered_shadow_radius: 7.0,
            hyprland_gaps_out: 5.0,
            bar_shorten_threshold: 1200.0,
            bar_hella_shorten_threshold: 1000.0,
            media_controls_width: 440.0,
            media_controls_height: 160.0,
            notification_popup_width: 410.0,
            osd_width: 180.0,
            search_width_collapsed: 210.0,
            search_width: 360.0,
            sidebar_width: 460.0,
            sidebar_width_extended: 750.0,
            base_vertical_bar_width: 46.0,
            wallpaper_selector_width: 1200.0,
            wallpaper_selector_height: 690.0,
            wallpaper_selector_item_margins: 8.0,
            wallpaper_selector_item_padding: 6.0,
            frame_thickness: 10.0,
        }
    }
}

impl AppearanceSizes {
    /// Exact `Appearance.sizes.barHeight` formula:
    /// - `Float (1)` => `baseBarHeight + hyprlandGapsOut * 2` (50)
    /// - `MaterialHug (4) | Panel (5) | SplitHug (6)` => `baseBarHeight + 4` (44)
    /// - others => `baseBarHeight` (40)
    #[inline]
    pub fn bar_height_for(&self, style: CornerStyle) -> f32 {
        match style {
            CornerStyle::Float => self.base_bar_height + self.hyprland_gaps_out * 2.0,
            CornerStyle::MaterialHug | CornerStyle::Panel | CornerStyle::SplitHug => {
                self.base_bar_height + 4.0
            }
            _ => self.base_bar_height,
        }
    }

    /// Exact `Bar.qml` `exclusiveZone` formula.
    #[inline]
    pub fn exclusive_zone_for(
        &self,
        style: CornerStyle,
        auto_hide_hidden: bool,
        center_only: bool,
        reserve_frame: bool,
    ) -> f32 {
        if auto_hide_hidden {
            return 0.0;
        }
        if center_only && reserve_frame {
            return self.frame_thickness;
        }
        let style_delta = match style {
            CornerStyle::Float => 5.0,
            CornerStyle::PlainRect => -6.0,
            CornerStyle::MaterialHug | CornerStyle::Panel | CornerStyle::SplitHug => 4.0,
            _ => 0.0,
        };
        self.base_bar_height + style_delta
    }

    /// Exact `Appearance.sizes.verticalBarWidth`.
    #[inline]
    pub fn vertical_bar_width_for(&self, style: CornerStyle) -> f32 {
        if style == CornerStyle::Float {
            self.base_vertical_bar_width + self.hyprland_gaps_out * 2.0
        } else {
            self.base_vertical_bar_width
        }
    }

    /// Responsive `barCenterSideModuleWidth`.
    #[inline]
    pub fn bar_center_side_module_width(&self, screen_width: f32, verbose: bool) -> f32 {
        if screen_width <= self.bar_hella_shorten_threshold {
            190.0
        } else if screen_width <= self.bar_shorten_threshold {
            280.0
        } else if verbose {
            360.0
        } else {
            140.0
        }
    }
}

/// `Appearance.font.*` tokens including variable font axes.
#[derive(Debug, Clone, PartialEq)]
pub struct FontTokens {
    pub family_main: String,
    pub family_numbers: String,
    pub family_title: String,
    pub family_icon_nerd: String,
    pub family_icon_material: String,
    pub family_monospace: String,
    pub family_reading: String,
    pub family_expressive: String,

    pub weight_main: u16,
    pub width_main: f32,
    pub weight_numbers: u16,
    pub weight_title: u16,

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

impl Default for FontTokens {
    fn default() -> Self {
        Self {
            family_main: "Google Sans Flex".to_string(),
            family_numbers: "Google Sans Flex".to_string(),
            family_title: "Google Sans Flex".to_string(),
            family_icon_nerd: "JetBrains Mono NF".to_string(),
            family_icon_material: "Material Symbols Lite".to_string(),
            family_monospace: "JetBrains Mono NF".to_string(),
            family_reading: "Readex Pro".to_string(),
            family_expressive: "Space Grotesk".to_string(),
            weight_main: 450,
            width_main: 100.0,
            weight_numbers: 450,
            weight_title: 550,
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

/// Optical parameters matching `background.widgets.glass.*` (active `config.json` defaults).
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
            tint: "transparent".to_string(),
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

/// Transparency knobs matching `appearance.transparency.*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransparencyConfig {
    pub enable: bool,
    pub automatic: bool,
    pub background_transparency: f32,
    pub content_transparency: f32,
}

impl Default for TransparencyConfig {
    fn default() -> Self {
        Self {
            enable: true,
            automatic: true,
            background_transparency: 0.11589096,
            content_transparency: 0.57,
        }
    }
}

/// Complete resolved appearance token bundle.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceTokens {
    pub m3: M3Colors,
    pub colors: DerivedColors,
    pub rounding: AppearanceRounding,
    pub sizes: AppearanceSizes,
    pub font: FontTokens,
    pub glass: GlassConfig,
    pub transparency: TransparencyConfig,
    pub extra_background_tint: bool,
    pub smart_theme: bool,
    pub theme_mode: ThemeMode,
    pub ui_background: UiBackground,
    pub corner_style: CornerStyle,
    pub borderless: BorderlessMode,
    pub tooltip_style: TooltipStyle,
    pub tooltip_click_to_show: bool,
    pub wallpaper_vibrancy: f32,
    pub wallpaper_is_light: bool,
    pub background_transparency: f32,
    pub content_transparency: f32,
    pub glass_content_transparency: f32,
}

impl Default for AppearanceTokens {
    fn default() -> Self {
        Self::build(
            M3Colors::dark_default(),
            GlassConfig::default(),
            TransparencyConfig::default(),
            true,
            true,
            ThemeMode::Smart,
            UiBackground::Themed,
            CornerStyle::SplitHug,
            BorderlessMode::Pills,
            TooltipStyle::Morph,
            true,
            0.35,
            false,
        )
    }
}

/// Exact `Appearance.qml` quadratic `autoBackgroundTransparency` formula.
///
/// `y = 0.5768 * x^2 - 0.759 * x + 0.2896`, clamped to `[0.0, 0.22]`, minus `0.12` in light mode.
#[inline]
pub fn auto_background_transparency(wallpaper_vibrancy: f32, darkmode: bool) -> f32 {
    let x = wallpaper_vibrancy.clamp(0.0, 1.0);
    let y = 0.5768 * (x * x) - 0.759 * x + 0.2896;
    let base = y.clamp(0.0, 0.22);
    if darkmode { base } else { base - 0.12 }
}

impl AppearanceTokens {
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        m3: M3Colors,
        glass: GlassConfig,
        transparency: TransparencyConfig,
        extra_background_tint: bool,
        smart_theme: bool,
        theme_mode: ThemeMode,
        ui_background: UiBackground,
        corner_style: CornerStyle,
        borderless: BorderlessMode,
        tooltip_style: TooltipStyle,
        tooltip_click_to_show: bool,
        wallpaper_vibrancy: f32,
        wallpaper_is_light: bool,
    ) -> Self {
        let auto_bg = auto_background_transparency(wallpaper_vibrancy, m3.darkmode);
        let auto_content = 0.9_f32;
        let glass_content: f32 = if glass.enable { 0.6 } else { 0.0 };
        let background_transparency = if transparency.enable {
            if transparency.automatic {
                auto_bg
            } else {
                transparency.background_transparency
            }
        } else {
            0.0
        };
        let content_transparency = glass_content.max(if transparency.automatic {
            auto_content
        } else {
            transparency.content_transparency
        });

        let colors = derive_colors(
            &m3,
            &glass,
            ui_background,
            extra_background_tint,
            background_transparency,
            content_transparency,
        );

        Self {
            m3,
            colors,
            rounding: AppearanceRounding::default(),
            sizes: AppearanceSizes::default(),
            font: FontTokens::default(),
            glass,
            transparency,
            extra_background_tint,
            smart_theme,
            theme_mode,
            ui_background,
            corner_style,
            borderless,
            tooltip_style,
            tooltip_click_to_show,
            wallpaper_vibrancy,
            wallpaper_is_light,
            background_transparency,
            content_transparency,
            glass_content_transparency: glass_content,
        }
    }

    /// Re-derive colors after mutating `m3`, `glass`, or `transparency`.
    pub fn recompute(&mut self) {
        let built = Self::build(
            self.m3.clone(),
            self.glass.clone(),
            self.transparency,
            self.extra_background_tint,
            self.smart_theme,
            self.theme_mode,
            self.ui_background,
            self.corner_style,
            self.borderless,
            self.tooltip_style,
            self.tooltip_click_to_show,
            self.wallpaper_vibrancy,
            self.wallpaper_is_light,
        );
        self.colors = built.colors;
        self.background_transparency = built.background_transparency;
        self.content_transparency = built.content_transparency;
        self.glass_content_transparency = built.glass_content_transparency;
    }

    /// Bar `isLightGlassBar` rule from `BarGroup.qml`:
    /// forces `#111111` ink when glass is enabled on a light wallpaper in smart mode
    /// (unless a per-widget color override is set).
    pub fn resolve_bar_content_color(&self, style_color_override: Option<&str>) -> (Color, bool) {
        if let Some(name) = style_color_override
            && !name.is_empty()
            && name != "transparent"
        {
            return (self.colors.on_color_for_name(name), true);
        }
        let smart_light_glass = self.glass.enable
            && self.theme_mode == ThemeMode::Smart
            && self.wallpaper_is_light;
        if smart_light_glass {
            (hx("#111111"), true)
        } else {
            (self.colors.on_layer1, false)
        }
    }

    /// Popup foreground contrast rule from `StyledPopup.qml`:
    /// returns `(fg, fg_variant)` = `(#FFFFFF, #D0D0D8)` when captured windows sit behind
    /// a light-mode glass popup; otherwise `(colOnLayer1, colOnSurfaceVariant)`.
    pub fn resolve_popup_text_colors(&self, has_captured_window: bool) -> (Color, Color) {
        if has_captured_window && !self.m3.darkmode {
            (Color::WHITE, hx("#D0D0D8"))
        } else {
            (self.colors.on_layer1, self.colors.on_surface_variant)
        }
    }

    /// Compute `FrostedGlass` wash color & opacity (matching `FrostedGlass.qml`).
    pub fn resolve_glass_wash(&self, base_tint: Color) -> Color {
        let tint_override = self.glass.tint != "transparent" && !self.glass.tint.is_empty();
        let is_smart = self.theme_mode == ThemeMode::Smart || self.smart_theme;
        let smart_contrast = is_smart && !tint_override && base_tint.a <= 0.0;
        let wash_rgb = if tint_override {
            self.colors.get_by_name(&self.glass.tint)
        } else if smart_contrast {
            self.colors.layer0_base
        } else {
            base_tint
        };
        let wash_a = if tint_override {
            self.glass.tint_strength
        } else if smart_contrast {
            0.04
        } else {
            base_tint.a
        };
        wash_rgb.with_alpha(wash_a)
    }

    /// Build a `GlassParams` struct ready for `SceneNode::GlassSurface` / C++ ABI.
    #[allow(clippy::too_many_arguments)]
    pub fn glass_params(
        &self,
        width: f32,
        height: f32,
        radii: [f32; 4],
        tint: Color,
        flares: [f32; 2],
        hangs: [f32; 2],
        edge: Edge,
        opacity: f32,
    ) -> GlassParams {
        let wash = self.resolve_glass_wash(tint);
        GlassParams {
            radii,
            wash: wash.rgba_array(),
            opacity,
            width,
            height,
            rim_width: self.glass.rim_width,
            pull: self.glass.pull,
            split: self.glass.split,
            haze: self.glass.haze,
            vividness: self.glass.vividness,
            sheen: self.glass.sheen,
            flares,
            hangs,
            edge: edge.as_shader_float(),
        }
    }

    /// Export compact theme struct mirroring `HyprlithicThemeColors`.
    pub fn to_ffi_theme_colors(&self) -> ThemeColors {
        ThemeColors {
            primary: self.colors.primary.rgb_array(),
            secondary: self.colors.secondary.rgb_array(),
            tertiary: self.colors.tertiary.rgb_array(),
            error: self.colors.error.rgb_array(),
            surface_low: self.colors.layer1_base.rgb_array(),
            surface_container: self.colors.layer2_base.rgb_array(),
            on_surface: self.colors.on_surface.rgb_array(),
            on_surface_variant: self.colors.on_surface_variant.rgb_array(),
            base_wash: self.colors.layer0_base.rgb_array(),
            glass_rim_width: self.glass.rim_width,
            glass_pull: self.glass.pull,
            glass_split: self.glass.split,
            glass_haze: self.glass.haze,
            glass_vividness: self.glass.vividness,
            glass_sheen: self.glass.sheen,
            glass_tint_strength: self.glass.tint_strength,
        }
    }
}

fn soften_for_oled(c: Color, oled: bool) -> Color {
    if oled {
        Color::mix(c, Color::BLACK, 0.85).transparentize(0.2)
    } else {
        c
    }
}

fn derive_colors(
    m3: &M3Colors,
    glass: &GlassConfig,
    ui_background: UiBackground,
    extra_background_tint: bool,
    background_transparency: f32,
    content_transparency: f32,
) -> DerivedColors {
    let oled = ui_background == UiBackground::Oled;
    let overlay_alpha = (1.0 - content_transparency).clamp(1e-4, 1.0);

    let layer0_base = Color::mix(
        m3.background,
        m3.primary,
        if extra_background_tint { 0.99 } else { 1.0 },
    );
    let layer0 = layer0_base.transparentize(background_transparency);
    let on_layer0 = m3.on_background;
    // Fixes Appearance.qml:139-140 bug where `transparentize` omitted `contentTransparency`.
    let layer0_hover = Color::mix(layer0, on_layer0, 0.9).transparentize(content_transparency);
    let layer0_active = Color::mix(layer0, on_layer0, 0.8).transparentize(content_transparency);
    let layer0_border = Color::mix(m3.outline_variant, layer0, 0.4);

    let background_surface_container = m3.surface_container.transparentize(background_transparency);
    let ui_background_col = if oled {
        Color::BLACK.transparentize(background_transparency)
    } else {
        layer0
    };
    let layer1_base = m3.surface_container_low;
    let ui_popup_background = if oled { Color::BLACK } else { layer1_base };
    let ui_surface_container = if oled {
        Color::BLACK.transparentize(background_transparency)
    } else {
        background_surface_container
    };

    let layer1 = Color::solve_overlay(layer0_base, layer1_base, overlay_alpha);
    let on_layer1 = m3.on_surface_variant;
    let on_layer1_inactive = Color::mix(on_layer1, layer1, 0.45);
    let layer1_hover = Color::mix(layer1, on_layer1, 0.92).transparentize(content_transparency);
    let layer1_active = Color::mix(layer1, on_layer1, 0.85).transparentize(content_transparency);

    let layer2_base = m3.surface_container;
    let layer2 = Color::solve_overlay(layer1_base, layer2_base, overlay_alpha);
    let on_layer2 = m3.on_surface;
    let layer2_hover =
        Color::solve_overlay(layer1_base, Color::mix(layer2_base, on_layer2, 0.90), overlay_alpha);
    let layer2_active =
        Color::solve_overlay(layer1_base, Color::mix(layer2_base, on_layer2, 0.80), overlay_alpha);
    let layer2_disabled =
        Color::solve_overlay(layer1_base, Color::mix(layer2_base, m3.background, 0.8), overlay_alpha);
    let on_layer2_disabled = Color::mix(on_layer2, m3.background, 0.4);

    let layer3_base = m3.surface_container_high;
    let layer3 = Color::solve_overlay(layer2_base, layer3_base, overlay_alpha);
    let on_layer3 = m3.on_surface;
    let layer3_hover =
        Color::solve_overlay(layer2_base, Color::mix(layer3_base, on_layer3, 0.90), overlay_alpha);
    let layer3_active =
        Color::solve_overlay(layer2_base, Color::mix(layer3_base, on_layer3, 0.80), overlay_alpha);

    let layer4_base = m3.surface_container_highest;
    let layer4 = Color::solve_overlay(layer3_base, layer4_base, overlay_alpha);
    let on_layer4 = m3.on_surface;
    let layer4_hover =
        Color::solve_overlay(layer3_base, Color::mix(layer4_base, on_layer4, 0.90), overlay_alpha);
    let layer4_active =
        Color::solve_overlay(layer3_base, Color::mix(layer4_base, on_layer4, 0.80), overlay_alpha);

    let primary = if glass.enable {
        m3.primary.transparentize(0.1)
    } else {
        m3.primary
    };
    let primary_container = soften_for_oled(m3.primary_container, oled);
    let secondary_container = soften_for_oled(m3.secondary_container, oled);
    let tertiary_container = soften_for_oled(m3.tertiary_container, oled);

    let surface_container_low =
        Color::solve_overlay(layer0_base, m3.surface_container_low, overlay_alpha);
    let surface_container = Color::solve_overlay(layer0_base, m3.surface_container, overlay_alpha);
    let surface_container_high =
        Color::solve_overlay(layer0_base, m3.surface_container_high, overlay_alpha);
    let surface_container_highest =
        Color::solve_overlay(layer0_base, m3.surface_container_highest, overlay_alpha);

    DerivedColors {
        layer0_base,
        layer0,
        ui_background: ui_background_col,
        ui_popup_background,
        ui_surface_container,
        layer0_border,
        layer0_hover,
        layer0_active,
        on_layer0,
        layer1_base,
        layer1,
        layer1_hover,
        layer1_active,
        on_layer1,
        on_layer1_inactive,
        layer2_base,
        layer2,
        layer2_hover,
        layer2_active,
        layer2_disabled,
        on_layer2,
        on_layer2_disabled,
        layer3_base,
        layer3,
        layer3_hover,
        layer3_active,
        on_layer3,
        layer4_base,
        layer4,
        layer4_hover,
        layer4_active,
        on_layer4,
        primary,
        primary_hover: Color::mix(primary, layer1_active, 0.87),
        primary_active: Color::mix(primary, layer1_active, 0.70),
        on_primary: m3.on_primary,
        primary_container,
        primary_container_hover: Color::mix(primary_container, m3.on_primary_container, 0.90),
        primary_container_active: Color::mix(primary_container, m3.on_primary_container, 0.80),
        on_primary_container: m3.on_primary_container,
        secondary: m3.secondary,
        secondary_hover: Color::mix(m3.secondary, layer1_active, 0.85),
        secondary_active: Color::mix(m3.secondary, layer1_active, 0.40),
        on_secondary: m3.on_secondary,
        secondary_container,
        secondary_container_hover: Color::mix(secondary_container, m3.on_secondary_container, 0.90),
        secondary_container_active: Color::mix(
            secondary_container,
            m3.on_secondary_container,
            0.54,
        ),
        on_secondary_container: m3.on_secondary_container,
        tertiary: m3.tertiary,
        tertiary_hover: Color::mix(m3.tertiary, layer1_active, 0.85),
        tertiary_active: Color::mix(m3.tertiary, layer1_active, 0.40),
        on_tertiary: m3.on_tertiary,
        tertiary_container,
        tertiary_container_hover: Color::mix(tertiary_container, m3.on_tertiary_container, 0.90),
        tertiary_container_active: Color::mix(tertiary_container, layer1_active, 0.54),
        on_tertiary_container: m3.on_tertiary_container,
        error: m3.error,
        error_hover: Color::mix(m3.error, layer1_active, 0.85),
        error_active: Color::mix(m3.error, layer1_active, 0.70),
        on_error: m3.on_error,
        error_container: m3.error_container,
        error_container_hover: Color::mix(m3.error_container, m3.on_error_container, 0.90),
        error_container_active: Color::mix(m3.error_container, m3.on_error_container, 0.70),
        on_error_container: m3.on_error_container,
        success: m3.success,
        on_success: m3.on_success,
        success_container: m3.success_container,
        on_success_container: m3.on_success_container,
        background_surface_container,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,
        surface_container_highest_hover: Color::mix(m3.surface_container_highest, m3.on_surface, 0.95),
        surface_container_highest_active: Color::mix(
            m3.surface_container_highest,
            m3.on_surface,
            0.85,
        ),
        on_surface: m3.on_surface,
        on_surface_variant: m3.on_surface_variant,
        outline: m3.outline,
        outline_variant: m3.outline_variant,
        tooltip: m3.inverse_surface,
        on_tooltip: m3.inverse_on_surface,
        scrim: m3.scrim.transparentize(0.5),
        shadow: m3.shadow.transparentize(0.7),
    }
}
