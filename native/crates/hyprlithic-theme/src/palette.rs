//! Material 3 color loader, `Appearance.qml` transparency formulas, smart dark/light
//! detection, readable bar/popup text tokens, rounding, and layout size tokens.

use crate::LUMINANCE_THRESHOLD;
use crate::color::{Rgba, mix, soften_for_oled, solve_overlay_color, transparentize};
use hyprlithic_config::{AppearanceConfig, InotifyWatcher, JsonValue};
use std::env;
use std::fs;
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};

fn hex(s: &str) -> Rgba {
    Rgba::from_hex(s).unwrap_or(Rgba::BLACK)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Smart,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::Smart,
        }
    }
}

/// All 49 Material 3 color tokens plus terminal palette matching `Appearance.qml`.
#[derive(Debug, Clone, PartialEq)]
pub struct M3Colors {
    pub darkmode: bool,
    pub transparent: bool,
    pub m3background: Rgba,
    pub m3on_background: Rgba,
    pub m3surface: Rgba,
    pub m3surface_dim: Rgba,
    pub m3surface_bright: Rgba,
    pub m3surface_container_lowest: Rgba,
    pub m3surface_container_low: Rgba,
    pub m3surface_container: Rgba,
    pub m3surface_container_high: Rgba,
    pub m3surface_container_highest: Rgba,
    pub m3on_surface: Rgba,
    pub m3surface_variant: Rgba,
    pub m3on_surface_variant: Rgba,
    pub m3inverse_surface: Rgba,
    pub m3inverse_on_surface: Rgba,
    pub m3surface_tint: Rgba,
    pub m3primary: Rgba,
    pub m3on_primary: Rgba,
    pub m3primary_container: Rgba,
    pub m3on_primary_container: Rgba,
    pub m3inverse_primary: Rgba,
    pub m3secondary: Rgba,
    pub m3on_secondary: Rgba,
    pub m3secondary_container: Rgba,
    pub m3on_secondary_container: Rgba,
    pub m3tertiary: Rgba,
    pub m3on_tertiary: Rgba,
    pub m3tertiary_container: Rgba,
    pub m3on_tertiary_container: Rgba,
    pub m3error: Rgba,
    pub m3on_error: Rgba,
    pub m3error_container: Rgba,
    pub m3on_error_container: Rgba,
    pub m3outline: Rgba,
    pub m3outline_variant: Rgba,
    pub m3shadow: Rgba,
    pub m3scrim: Rgba,
    pub m3primary_fixed: Rgba,
    pub m3primary_fixed_dim: Rgba,
    pub m3on_primary_fixed: Rgba,
    pub m3on_primary_fixed_variant: Rgba,
    pub m3secondary_fixed: Rgba,
    pub m3secondary_fixed_dim: Rgba,
    pub m3on_secondary_fixed: Rgba,
    pub m3on_secondary_fixed_variant: Rgba,
    pub m3tertiary_fixed: Rgba,
    pub m3tertiary_fixed_dim: Rgba,
    pub m3on_tertiary_fixed: Rgba,
    pub m3on_tertiary_fixed_variant: Rgba,
    pub m3success: Rgba,
    pub m3on_success: Rgba,
    pub m3success_container: Rgba,
    pub m3on_success_container: Rgba,
    pub term: [Rgba; 16],
}

impl Default for M3Colors {
    fn default() -> Self {
        Self {
            darkmode: true,
            transparent: false,
            m3background: hex("#141313"),
            m3on_background: hex("#e6e1e1"),
            m3surface: hex("#141313"),
            m3surface_dim: hex("#141313"),
            m3surface_bright: hex("#3a3939"),
            m3surface_container_lowest: hex("#0f0e0e"),
            m3surface_container_low: hex("#1c1b1c"),
            m3surface_container: hex("#201f20"),
            m3surface_container_high: hex("#2b2a2a"),
            m3surface_container_highest: hex("#363435"),
            m3on_surface: hex("#e6e1e1"),
            m3surface_variant: hex("#49464a"),
            m3on_surface_variant: hex("#cbc5ca"),
            m3inverse_surface: hex("#e6e1e1"),
            m3inverse_on_surface: hex("#313030"),
            m3surface_tint: hex("#cbc4cb"),
            m3primary: hex("#cbc4cb"),
            m3on_primary: hex("#322f34"),
            m3primary_container: hex("#2d2a2f"),
            m3on_primary_container: hex("#bcb6bc"),
            m3inverse_primary: hex("#615d63"),
            m3secondary: hex("#cac5c8"),
            m3on_secondary: hex("#323032"),
            m3secondary_container: hex("#4d4b4d"),
            m3on_secondary_container: hex("#ece6e9"),
            m3tertiary: hex("#d1c3c6"),
            m3on_tertiary: hex("#372e30"),
            m3tertiary_container: hex("#31292b"),
            m3on_tertiary_container: hex("#c1b4b7"),
            m3error: hex("#ffb4ab"),
            m3on_error: hex("#690005"),
            m3error_container: hex("#93000a"),
            m3on_error_container: hex("#ffdad6"),
            m3outline: hex("#948f94"),
            m3outline_variant: hex("#49464a"),
            m3shadow: hex("#000000"),
            m3scrim: hex("#000000"),
            m3primary_fixed: hex("#e7e0e7"),
            m3primary_fixed_dim: hex("#cbc4cb"),
            m3on_primary_fixed: hex("#1d1b1f"),
            m3on_primary_fixed_variant: hex("#49454b"),
            m3secondary_fixed: hex("#e4e1e4"),
            m3secondary_fixed_dim: hex("#cac5c8"),
            m3on_secondary_fixed: hex("#1d1b1d"),
            m3on_secondary_fixed_variant: hex("#484648"),
            m3tertiary_fixed: hex("#eddfe1"),
            m3tertiary_fixed_dim: hex("#d1c3c6"),
            m3on_tertiary_fixed: hex("#211a1c"),
            m3on_tertiary_fixed_variant: hex("#4e4447"),
            m3success: hex("#B5CCBA"),
            m3on_success: hex("#213528"),
            m3success_container: hex("#374B3E"),
            m3on_success_container: hex("#D1E9D6"),
            term: [
                hex("#EDE4E4"), hex("#B52755"), hex("#A97363"), hex("#AF535D"),
                hex("#A67F7C"), hex("#B2416B"), hex("#8D76AD"), hex("#272022"),
                hex("#0E0D0D"), hex("#B52755"), hex("#A97363"), hex("#AF535D"),
                hex("#A67F7C"), hex("#B2416B"), hex("#8D76AD"), hex("#221A1A"),
            ],
        }
    }
}

pub fn default_colors_json_path() -> PathBuf {
    state_dir().join("quickshell/user/generated/colors.json")
}

pub fn default_lock_colors_json_path() -> PathBuf {
    state_dir().join("quickshell/user/generated/colors-lock.json")
}

fn state_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_STATE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg);
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".local/state")
}

fn snake_to_m3_key(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len() + 2);
    out.push_str("m3");
    let mut upper_next = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

impl M3Colors {
    /// Parses a `colors.json` file (accepting `snake_case` matugen keys and `m3CamelCase` keys).
    pub fn from_json_str(text: &str) -> Result<Self, String> {
        let root = JsonValue::parse(text)?;
        let entries = root
            .as_object()
            .ok_or_else(|| "colors.json root must be an object".to_string())?;
        let mut c = Self::default();
        for (k, v) in entries {
            if k == "darkmode" {
                if let Some(b) = v.as_bool() {
                    c.darkmode = b;
                }
                continue;
            }
            if k == "transparent" {
                if let Some(b) = v.as_bool() {
                    c.transparent = b;
                }
                continue;
            }
            let Some(val_str) = v.as_str() else {
                continue;
            };
            let Some(color) = Rgba::from_hex(val_str) else {
                continue;
            };
            let key = if k.starts_with("m3") || k.starts_with("term") {
                k.clone()
            } else {
                snake_to_m3_key(k)
            };
            match key.as_str() {
                "m3background" => c.m3background = color,
                "m3onBackground" => c.m3on_background = color,
                "m3surface" => c.m3surface = color,
                "m3surfaceDim" => c.m3surface_dim = color,
                "m3surfaceBright" => c.m3surface_bright = color,
                "m3surfaceContainerLowest" => c.m3surface_container_lowest = color,
                "m3surfaceContainerLow" => c.m3surface_container_low = color,
                "m3surfaceContainer" => c.m3surface_container = color,
                "m3surfaceContainerHigh" => c.m3surface_container_high = color,
                "m3surfaceContainerHighest" => c.m3surface_container_highest = color,
                "m3onSurface" => c.m3on_surface = color,
                "m3surfaceVariant" => c.m3surface_variant = color,
                "m3onSurfaceVariant" => c.m3on_surface_variant = color,
                "m3inverseSurface" => c.m3inverse_surface = color,
                "m3inverseOnSurface" => c.m3inverse_on_surface = color,
                "m3surfaceTint" => c.m3surface_tint = color,
                "m3primary" => c.m3primary = color,
                "m3onPrimary" => c.m3on_primary = color,
                "m3primaryContainer" => c.m3primary_container = color,
                "m3onPrimaryContainer" => c.m3on_primary_container = color,
                "m3inversePrimary" => c.m3inverse_primary = color,
                "m3secondary" => c.m3secondary = color,
                "m3onSecondary" => c.m3on_secondary = color,
                "m3secondaryContainer" => c.m3secondary_container = color,
                "m3onSecondaryContainer" => c.m3on_secondary_container = color,
                "m3tertiary" => c.m3tertiary = color,
                "m3onTertiary" => c.m3on_tertiary = color,
                "m3tertiaryContainer" => c.m3tertiary_container = color,
                "m3onTertiaryContainer" => c.m3on_tertiary_container = color,
                "m3error" => c.m3error = color,
                "m3onError" => c.m3on_error = color,
                "m3errorContainer" => c.m3error_container = color,
                "m3onErrorContainer" => c.m3on_error_container = color,
                "m3outline" => c.m3outline = color,
                "m3outlineVariant" => c.m3outline_variant = color,
                "m3shadow" => c.m3shadow = color,
                "m3scrim" => c.m3scrim = color,
                "m3primaryFixed" => c.m3primary_fixed = color,
                "m3primaryFixedDim" => c.m3primary_fixed_dim = color,
                "m3onPrimaryFixed" => c.m3on_primary_fixed = color,
                "m3onPrimaryFixedVariant" => c.m3on_primary_fixed_variant = color,
                "m3secondaryFixed" => c.m3secondary_fixed = color,
                "m3secondaryFixedDim" => c.m3secondary_fixed_dim = color,
                "m3onSecondaryFixed" => c.m3on_secondary_fixed = color,
                "m3onSecondaryFixedVariant" => c.m3on_secondary_fixed_variant = color,
                "m3tertiaryFixed" => c.m3tertiary_fixed = color,
                "m3tertiaryFixedDim" => c.m3tertiary_fixed_dim = color,
                "m3onTertiaryFixed" => c.m3on_tertiary_fixed = color,
                "m3onTertiaryFixedVariant" => c.m3on_tertiary_fixed_variant = color,
                "m3success" => c.m3success = color,
                "m3onSuccess" => c.m3on_success = color,
                "m3successContainer" => c.m3success_container = color,
                "m3onSuccessContainer" => c.m3on_success_container = color,
                other if other.starts_with("term") => {
                    if let Ok(idx) = other[4..].parse::<usize>()
                        && idx < 16
                    {
                        c.term[idx] = color;
                    }
                }
                _ => {}
            }
        }
        // Matches MaterialThemeLoader.qml: darkmode = m3background.hslLightness < 0.5.
        c.darkmode = c.m3background.hsl_lightness() < 0.5;
        Ok(c)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&text)
    }

    pub fn syntax_highlighting_theme(&self) -> &'static str {
        if self.darkmode { "Monokai" } else { "ayu Light" }
    }
}

/// Manages live and lock-screen Material 3 themes with optional `inotify` hot-reload.
pub struct ThemeLoader {
    live_path: PathBuf,
    lock_path: PathBuf,
    live: M3Colors,
    lock: Option<M3Colors>,
    using_lock: bool,
    watcher: Option<InotifyWatcher>,
}

impl ThemeLoader {
    pub fn open(live_path: PathBuf, lock_path: PathBuf) -> Self {
        let live = M3Colors::load(&live_path).unwrap_or_default();
        let lock = M3Colors::load(&lock_path).ok();
        let watcher = InotifyWatcher::new(&[live_path.clone(), lock_path.clone()]).ok();
        Self {
            live_path,
            lock_path,
            live,
            lock,
            using_lock: false,
            watcher,
        }
    }

    pub fn open_default() -> Self {
        Self::open(default_colors_json_path(), default_lock_colors_json_path())
    }

    pub fn active(&self) -> &M3Colors {
        if self.using_lock
            && let Some(lock) = &self.lock
        {
            return lock;
        }
        &self.live
    }

    pub fn use_lock_theme(&mut self) {
        self.lock = M3Colors::load(&self.lock_path).ok();
        self.using_lock = self.lock.is_some();
    }

    pub fn use_live_theme(&mut self) {
        self.using_lock = false;
    }

    pub fn reapply(&mut self) -> Result<&M3Colors, String> {
        self.live = M3Colors::load(&self.live_path)?;
        self.lock = M3Colors::load(&self.lock_path).ok();
        Ok(self.active())
    }

    pub fn fd(&self) -> Option<RawFd> {
        self.watcher.as_ref().map(InotifyWatcher::fd)
    }

    /// Returns `true` if a live or lock `colors*.json` changed and reloaded successfully.
    pub fn poll_reload(&mut self, timeout_ms: i32) -> bool {
        let Some(watcher) = self.watcher.as_mut() else {
            return false;
        };
        let Ok(events) = watcher.poll_events(timeout_ms) else {
            return false;
        };
        if events.is_empty() {
            return false;
        }
        let mut changed = false;
        for ev in events {
            if ev.path == self.live_path
                && let Ok(c) = M3Colors::load(&self.live_path)
            {
                self.live = c;
                changed = true;
            } else if ev.path == self.lock_path
                && let Ok(c) = M3Colors::load(&self.lock_path)
            {
                self.lock = Some(c);
                changed = true;
            }
        }
        changed
    }
}

// ---------------------------------------------------------------------------
// Exact Appearance.qml transparency formulas
// ---------------------------------------------------------------------------

pub fn wallpaper_vibrancy(hsl_saturation: f64, hsl_lightness: f64) -> f64 {
    (hsl_saturation.clamp(0.0, 1.0) + hsl_lightness.clamp(0.0, 1.0)) * 0.5
}

/// Exact raw `Appearance.qml` quadratic formula (may return down to `-0.12` in light mode).
pub fn auto_background_transparency_raw(vibrancy: f64, darkmode: bool) -> f64 {
    let x = vibrancy;
    let y = 0.5768 * (x * x) - 0.759 * x + 0.2896;
    y.clamp(0.0, 0.22) - if darkmode { 0.0 } else { 0.12 }
}

/// Sensibly clamped `autoBackgroundTransparency` in `[0.0, 0.22]` so light mode never goes negative.
pub fn auto_background_transparency(vibrancy: f64, darkmode: bool) -> f64 {
    auto_background_transparency_raw(vibrancy, darkmode).clamp(0.0, 0.22)
}

pub fn glass_content_transparency(glass_enable: bool) -> f64 {
    if glass_enable { 0.6 } else { 0.0 }
}

pub fn background_transparency(
    cfg: &AppearanceConfig,
    vibrancy: f64,
    darkmode: bool,
) -> f64 {
    if !cfg.transparency.enable {
        0.0
    } else if cfg.transparency.automatic {
        auto_background_transparency(vibrancy, darkmode)
    } else {
        cfg.transparency.background_transparency.clamp(0.0, 1.0)
    }
}

/// Matches `Appearance.qml` parity rule:
/// `max(glassContentTransparency, automatic ? 0.9 : cfg.contentTransparency)`.
pub fn content_transparency(cfg: &AppearanceConfig, glass_enable: bool) -> f64 {
    let glass = glass_content_transparency(glass_enable);
    let base = if cfg.transparency.automatic {
        0.9
    } else {
        cfg.transparency.content_transparency.clamp(0.0, 1.0)
    };
    glass.max(base)
}

/// Resolves whether the shell should render dark or light UI surfaces.
pub fn resolve_dark_mode(mode: ThemeMode, m3: &M3Colors, wallpaper_is_light: bool) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::Smart => !wallpaper_is_light && m3.darkmode,
    }
}

pub fn is_light_luminance(bt709_lum: f64) -> bool {
    bt709_lum > LUMINANCE_THRESHOLD
}

/// Readable bar & popup foreground text tokens honoring `smartTheme` light-mode glass rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarTextTokens {
    pub fg: Rgba,
    pub fg_variant: Rgba,
    pub popup_fg: Rgba,
    pub popup_fg_variant: Rgba,
    pub content_color_overridden: bool,
}

pub fn resolve_bar_text_tokens(
    cfg: &AppearanceConfig,
    m3: &M3Colors,
    glass_enable: bool,
    wallpaper_is_light: bool,
    has_captured_window: bool,
) -> BarTextTokens {
    let mode = ThemeMode::parse(&cfg.theme_mode);
    let is_smart = cfg.smart_theme && mode == ThemeMode::Smart;
    let smart_light_glass = glass_enable && is_smart && wallpaper_is_light;

    let (fg, fg_variant, overridden) = if smart_light_glass {
        (hex("#111111"), hex("#333338"), true)
    } else {
        (m3.m3on_surface, m3.m3on_surface_variant, false)
    };

    let (popup_fg, popup_fg_variant) = if has_captured_window && !m3.darkmode {
        (hex("#FFFFFF"), hex("#D0D0D8"))
    } else {
        (m3.m3on_surface, m3.m3on_surface_variant)
    };

    BarTextTokens {
        fg,
        fg_variant,
        popup_fg,
        popup_fg_variant,
        content_color_overridden: overridden,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppearanceRounding {
    pub unsharpen: f64,
    pub unsharpenmore: f64,
    pub verysmall: f64,
    pub small: f64,
    pub normal: f64,
    pub large: f64,
    pub verylarge: f64,
    pub full: f64,
    pub screen_rounding: f64,
    pub window_rounding: f64,
    pub popup_card: f64,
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
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppearanceSizes {
    pub base_bar_height: f64,
    pub bar_height: f64,
    pub bar_exclusive_zone: f64,
    pub bar_center_side_module_width: f64,
    pub bar_center_side_module_width_shortened: f64,
    pub bar_center_side_module_width_hella_shortened: f64,
    pub elevation_margin: f64,
    pub hyprland_gaps_out: f64,
    pub media_controls_width: f64,
    pub media_controls_height: f64,
    pub notification_popup_width: f64,
    pub osd_width: f64,
    pub search_width_collapsed: f64,
    pub search_width: f64,
    pub sidebar_width: f64,
    pub sidebar_width_extended: f64,
    pub base_vertical_bar_width: f64,
    pub vertical_bar_width: f64,
}

impl AppearanceSizes {
    pub fn for_bar(corner_style: i64, verbose: bool) -> Self {
        let base_bar_height = 40.0;
        let hyprland_gaps_out = 5.0;
        let bar_height = if corner_style == 1 {
            base_bar_height + hyprland_gaps_out * 2.0
        } else if matches!(corner_style, 4 | 5 | 6) {
            base_bar_height + 4.0
        } else {
            base_bar_height
        };
        let bar_exclusive_zone = match corner_style {
            1 => base_bar_height + 5.0,
            2 => base_bar_height - 6.0,
            4 | 5 | 6 => base_bar_height + 4.0,
            _ => base_bar_height,
        };
        let base_vertical_bar_width = 46.0;
        let vertical_bar_width = if corner_style == 1 {
            base_vertical_bar_width + 10.0
        } else {
            base_vertical_bar_width
        };
        Self {
            base_bar_height,
            bar_height,
            bar_exclusive_zone,
            bar_center_side_module_width: if verbose { 360.0 } else { 140.0 },
            bar_center_side_module_width_shortened: 280.0,
            bar_center_side_module_width_hella_shortened: 190.0,
            elevation_margin: 10.0,
            hyprland_gaps_out,
            media_controls_width: 440.0,
            media_controls_height: 160.0,
            notification_popup_width: 410.0,
            osd_width: 180.0,
            search_width_collapsed: 210.0,
            search_width: 360.0,
            sidebar_width: 460.0,
            sidebar_width_extended: 750.0,
            base_vertical_bar_width,
            vertical_bar_width,
        }
    }
}

/// Complete derived color/transparency/text token set mirroring `Appearance.qml`.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceTokens {
    pub m3: M3Colors,
    pub darkmode: bool,
    pub bg_transparency: f64,
    pub content_transparency: f64,
    pub glass_content_transparency: f64,
    pub col_layer0_base: Rgba,
    pub col_layer0: Rgba,
    pub col_layer0_border: Rgba,
    pub col_layer0_hover: Rgba,
    pub col_layer0_active: Rgba,
    pub col_on_layer0: Rgba,
    pub col_ui_background: Rgba,
    pub col_ui_popup_background: Rgba,
    pub col_ui_surface_container: Rgba,
    pub col_layer1_base: Rgba,
    pub col_layer1: Rgba,
    pub col_layer1_hover: Rgba,
    pub col_layer1_active: Rgba,
    pub col_on_layer1: Rgba,
    pub col_on_layer1_inactive: Rgba,
    pub col_layer2_base: Rgba,
    pub col_layer2: Rgba,
    pub col_layer2_hover: Rgba,
    pub col_layer2_active: Rgba,
    pub col_layer2_disabled: Rgba,
    pub col_on_layer2: Rgba,
    pub col_on_layer2_disabled: Rgba,
    pub col_layer3: Rgba,
    pub col_layer4: Rgba,
    pub col_primary: Rgba,
    pub col_primary_container: Rgba,
    pub col_secondary: Rgba,
    pub col_secondary_container: Rgba,
    pub col_tertiary: Rgba,
    pub col_tertiary_container: Rgba,
    pub col_error: Rgba,
    pub col_error_container: Rgba,
    pub col_background_surface_container: Rgba,
    pub col_tooltip: Rgba,
    pub col_on_tooltip: Rgba,
    pub col_scrim: Rgba,
    pub col_shadow: Rgba,
    pub text: BarTextTokens,
    pub rounding: AppearanceRounding,
}

impl AppearanceTokens {
    pub fn compute(
        cfg: &AppearanceConfig,
        m3: M3Colors,
        glass_enable: bool,
        wallpaper_vibrancy_val: f64,
        wallpaper_is_light: bool,
        has_captured_window: bool,
    ) -> Self {
        let oled = cfg.ui_background == "oled";
        let darkmode = resolve_dark_mode(ThemeMode::parse(&cfg.theme_mode), &m3, wallpaper_is_light);
        let bg_t = background_transparency(cfg, wallpaper_vibrancy_val, m3.darkmode);
        let glass_t = glass_content_transparency(glass_enable);
        let content_t = content_transparency(cfg, glass_enable);
        let overlay_a = 1.0 - content_t;

        let col_layer0_base = mix(
            m3.m3background,
            m3.m3primary,
            if cfg.extra_background_tint { 0.99 } else { 1.0 },
        );
        let col_layer0 = transparentize(col_layer0_base, bg_t);
        let col_on_layer0 = m3.m3on_background;
        let col_layer0_border = mix(m3.m3outline_variant, col_layer0, 0.4);
        // Fixed version of Appearance.qml:139-140 missing pct argument bug.
        let col_layer0_hover = transparentize(mix(col_layer0, col_on_layer0, 0.9), content_t);
        let col_layer0_active = transparentize(mix(col_layer0, col_on_layer0, 0.8), content_t);

        let col_background_surface_container = transparentize(m3.m3surface_container, bg_t);
        let col_layer1_base = m3.m3surface_container_low;
        let col_layer1 = solve_overlay_color(col_layer0_base, col_layer1_base, overlay_a);
        let col_on_layer1 = m3.m3on_surface;
        let col_on_layer1_inactive = mix(col_on_layer1, col_layer1, 0.45);
        let col_layer1_hover = transparentize(mix(col_layer1, col_on_layer1, 0.92), content_t);
        let col_layer1_active = transparentize(mix(col_layer1, col_on_layer1, 0.85), content_t);

        let col_layer2_base = m3.m3surface_container;
        let col_layer2 = solve_overlay_color(col_layer1_base, col_layer2_base, overlay_a);
        let col_on_layer2 = m3.m3on_surface;
        let col_layer2_hover = solve_overlay_color(
            col_layer1_base,
            mix(col_layer2_base, col_on_layer2, 0.90),
            overlay_a,
        );
        let col_layer2_active = solve_overlay_color(
            col_layer1_base,
            mix(col_layer2_base, col_on_layer2, 0.80),
            overlay_a,
        );
        let col_layer2_disabled = solve_overlay_color(
            col_layer1_base,
            mix(col_layer2_base, m3.m3background, 0.8),
            overlay_a,
        );
        let col_on_layer2_disabled = mix(col_on_layer2, m3.m3background, 0.4);

        let col_layer3 = solve_overlay_color(col_layer2_base, m3.m3surface_container_high, overlay_a);
        let col_layer4 = solve_overlay_color(
            m3.m3surface_container_high,
            m3.m3surface_container_highest,
            overlay_a,
        );

        let col_ui_background = if oled {
            transparentize(Rgba::BLACK, bg_t)
        } else {
            col_layer0
        };
        let col_ui_popup_background = if oled { Rgba::BLACK } else { col_layer1_base };
        let col_ui_surface_container = if oled {
            transparentize(Rgba::BLACK, bg_t)
        } else {
            col_background_surface_container
        };

        let col_primary = if glass_enable {
            transparentize(m3.m3primary, 0.1)
        } else {
            m3.m3primary
        };
        let col_primary_container = soften_for_oled(m3.m3primary_container, oled);
        let col_secondary_container = soften_for_oled(m3.m3secondary_container, oled);
        let col_tertiary_container = soften_for_oled(m3.m3tertiary_container, oled);
        let col_error_container = soften_for_oled(m3.m3error_container, oled);
        let col_tooltip = m3.m3inverse_surface;
        let col_on_tooltip = m3.m3inverse_on_surface;
        let col_scrim = transparentize(m3.m3scrim, 0.5);
        let col_shadow = transparentize(m3.m3shadow, 0.7);
        let text = resolve_bar_text_tokens(cfg, &m3, glass_enable, wallpaper_is_light, has_captured_window);

        Self {
            darkmode,
            bg_transparency: bg_t,
            content_transparency: content_t,
            glass_content_transparency: glass_t,
            col_layer0_base,
            col_layer0,
            col_layer0_border,
            col_layer0_hover,
            col_layer0_active,
            col_on_layer0,
            col_ui_background,
            col_ui_popup_background,
            col_ui_surface_container,
            col_layer1_base,
            col_layer1,
            col_layer1_hover,
            col_layer1_active,
            col_on_layer1,
            col_on_layer1_inactive,
            col_layer2_base,
            col_layer2,
            col_layer2_hover,
            col_layer2_active,
            col_layer2_disabled,
            col_on_layer2,
            col_on_layer2_disabled,
            col_layer3,
            col_layer4,
            col_primary,
            col_primary_container,
            col_secondary: m3.m3secondary,
            col_secondary_container,
            col_tertiary: m3.m3tertiary,
            col_tertiary_container,
            col_error: m3.m3error,
            col_error_container,
            col_background_surface_container,
            col_tooltip,
            col_on_tooltip,
            col_scrim,
            col_shadow,
            text,
            rounding: AppearanceRounding::default(),
            m3,
        }
    }

    /// Exact `Appearance.getColorFromName(name)` mapping.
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
            "onLayer0" => self.col_on_layer0,
            "black" => Rgba::BLACK,
            _ => self.col_primary_container,
        }
    }
}
