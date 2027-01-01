use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::matugen::parse_hex_rgb;
use crate::sounds::SoundEvent;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns `~/.config/hyprlithic/dock.toml` (honoring `XDG_CONFIG_HOME`).
pub fn default_config_path() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("hyprlithic").join("dock.toml")
}

/// Expands a leading `~` or `~/` using `HOME` without touching the filesystem.
pub fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home);
        }
    } else if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

/// Expands a leading `~` or `~/` on a `Path`.
pub fn expand_tilde_path(path: &Path) -> PathBuf {
    match path.to_str() {
        Some(s) => expand_tilde(s),
        None => path.to_path_buf(),
    }
}

/// Full TOML schema for `~/.config/hyprlithic/dock.toml`, mirroring
/// `com.apple.dock` along with macOS 26 Tahoe switches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DockConfig {
    pub layout: LayoutConfig,
    pub physics: PhysicsConfig,
    pub autohide: AutohideConfig,
    pub glass: GlassConfig,
    pub icons: IconsConfig,
    pub appearance: AppearanceConfig,
    pub animations: AnimationsConfig,
    pub zones: ZonesConfig,
    pub minimize: MinimizeConfig,
    pub interactions: InteractionsConfig,
    pub accessibility: AccessibilityConfig,
    pub app_overrides: BTreeMap<String, String>,
    pub pinned_apps: Vec<PinnedItem>,
    pub stacks: Vec<StackConfig>,
    pub sounds: SoundsConfig,
}

/// Returns the default Downloads stack configuration (`~/Downloads`).
pub fn default_downloads_stack() -> StackConfig {
    StackConfig {
        path: "~/Downloads".into(),
        display_as: StackDisplayAs::Stack,
        view_as: StackViewAs::Auto,
        sort_by: StackSortBy::DateAdded,
    }
}

fn normalize_stack_path(path: &Path) -> PathBuf {
    let expanded = expand_tilde_path(path);
    let mut out = PathBuf::new();
    for comp in expanded.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !expanded.is_absolute() {
                    out.push(comp.as_os_str());
                }
            }
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::Normal(s) => out.push(s),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn canonical_stack_entry_string(raw: &Path) -> Option<String> {
    let s = raw.to_str()?.trim();
    if s.is_empty() {
        return None;
    }
    if s == "~" || s.starts_with("~/") {
        let trimmed = s.trim_end_matches('/');
        if trimmed.is_empty() {
            return Some("~".into());
        }
        return Some(trimmed.into());
    }
    let normalized = normalize_stack_path(Path::new(s));
    Some(normalized.to_string_lossy().into_owned())
}

impl DockConfig {
    /// Returns whether `desktop_id` is currently pinned as an app item.
    pub fn is_pinned(&self, desktop_id: &str) -> bool {
        let id = desktop_id.trim();
        if id.is_empty() {
            return false;
        }
        self.pinned_apps
            .iter()
            .any(|item| item.kind == PinnedItemKind::App && item.desktop_id.as_deref() == Some(id))
    }

    /// Appends `desktop_id` to `pinned_apps` if non-empty and not already pinned.
    pub fn pin_app(&mut self, desktop_id: &str) -> bool {
        let id = desktop_id.trim();
        if id.is_empty() || self.is_pinned(id) {
            return false;
        }
        self.pinned_apps.push(PinnedItem::app(id));
        true
    }

    /// Removes all pinned app entries matching `desktop_id`.
    pub fn unpin_app(&mut self, desktop_id: &str) -> bool {
        let id = desktop_id.trim();
        if id.is_empty() {
            return false;
        }
        let before = self.pinned_apps.len();
        self.pinned_apps
            .retain(|item| !(item.kind == PinnedItemKind::App && item.desktop_id.as_deref() == Some(id)));
        self.pinned_apps.len() != before
    }

    /// Moves the entry at `from_idx` so it lands at index `to_idx`.
    /// Returns `false` if either index is out of bounds or `from_idx == to_idx`.
    pub fn reorder_pinned(&mut self, from_idx: usize, to_idx: usize) -> bool {
        let len = self.pinned_apps.len();
        if from_idx >= len || to_idx >= len || from_idx == to_idx {
            return false;
        }
        let item = self.pinned_apps.remove(from_idx);
        self.pinned_apps.insert(to_idx, item);
        true
    }

    /// Sets `layout.tile_size` clamped to `[16, 128]`, keeping `physics.large_size >= tile_size`.
    /// Returns `true` if either value changed.
    pub fn set_tile_size(&mut self, tile_size: u32) -> bool {
        let clamped = tile_size.clamp(16, 128);
        let mut changed = self.layout.tile_size != clamped;
        self.layout.tile_size = clamped;
        if self.physics.large_size < clamped {
            self.physics.large_size = clamped;
            changed = true;
        }
        changed
    }

    /// Adds a stack for `path` if non-empty and not already present (after normalization).
    pub fn add_stack(&mut self, path: impl Into<PathBuf>) -> bool {
        let raw = path.into();
        let Some(stored) = canonical_stack_entry_string(&raw) else {
            return false;
        };
        let target_norm = normalize_stack_path(Path::new(&stored));
        if self
            .stacks
            .iter()
            .any(|s| normalize_stack_path(&s.expanded_path()) == target_norm)
        {
            return false;
        }
        self.stacks.push(StackConfig {
            path: stored,
            ..StackConfig::default()
        });
        true
    }

    /// Updates the display/view/sort settings of an existing stack matching `path`.
    /// Returns `true` if a matching stack existed and at least one field changed.
    pub fn update_stack(
        &mut self,
        path: &Path,
        display_as: Option<StackDisplayAs>,
        view_as: Option<StackViewAs>,
        sort_by: Option<StackSortBy>,
    ) -> bool {
        let Some(stored) = canonical_stack_entry_string(path) else {
            return false;
        };
        let target_norm = normalize_stack_path(Path::new(&stored));
        let Some(stack) = self
            .stacks
            .iter_mut()
            .find(|s| normalize_stack_path(&s.expanded_path()) == target_norm)
        else {
            return false;
        };
        let mut changed = false;
        if let Some(d) = display_as
            && stack.display_as != d
        {
            stack.display_as = d;
            changed = true;
        }
        if let Some(v) = view_as
            && stack.view_as != v
        {
            stack.view_as = v;
            changed = true;
        }
        if let Some(s) = sort_by
            && stack.sort_by != s
        {
            stack.sort_by = s;
            changed = true;
        }
        changed
    }

    /// Removes any stack matching `path` (after normalization).
    pub fn remove_stack(&mut self, path: &Path) -> bool {
        let Some(stored) = canonical_stack_entry_string(path) else {
            return false;
        };
        let target_norm = normalize_stack_path(Path::new(&stored));
        let before = self.stacks.len();
        self.stacks
            .retain(|s| normalize_stack_path(&s.expanded_path()) != target_norm);
        self.stacks.len() != before
    }

    pub fn set_glass_material(&mut self, material: GlassMaterial) {
        self.glass.material = material;
    }

    pub fn set_icon_style(&mut self, style: IconStyle) {
        self.icons.style = style;
    }

    /// Clamps out-of-range numeric values, clears invalid hex colors, and drops
    /// malformed empty entries. Returns non-fatal warning descriptions.
    pub fn validate(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();

        clamp_u32(&mut self.layout.tile_size, 16, 128, "layout.tile_size", &mut warnings);
        clamp_u32(&mut self.layout.gap, 0, 48, "layout.gap", &mut warnings);
        clamp_u32(&mut self.layout.pad_main, 0, 64, "layout.pad_main", &mut warnings);
        clamp_u32(&mut self.layout.pad_cross, 0, 64, "layout.pad_cross", &mut warnings);

        let min_large = self.layout.tile_size;
        clamp_u32(
            &mut self.physics.large_size,
            min_large,
            256,
            "physics.large_size",
            &mut warnings,
        );
        clamp_f64(
            &mut self.physics.influence_radius_tiles,
            0.5,
            10.0,
            3.0,
            "physics.influence_radius_tiles",
            &mut warnings,
        );

        clamp_u32(&mut self.autohide.delay_ms, 0, 5000, "autohide.delay_ms", &mut warnings);
        clamp_u32(
            &mut self.autohide.hide_delay_ms,
            0,
            5000,
            "autohide.hide_delay_ms",
            &mut warnings,
        );
        clamp_u32(
            &mut self.autohide.duration_ms,
            0,
            5000,
            "autohide.duration_ms",
            &mut warnings,
        );

        if let Some(hex) = self.icons.tint_hex.as_deref()
            && parse_hex_rgb(hex).is_none()
        {
            warnings.push(format!("icons.tint_hex '{hex}' is invalid; ignoring"));
            self.icons.tint_hex = None;
        }

        if self.zones.max_recents > 20 {
            warnings.push(format!(
                "zones.max_recents {} out of range [0, 20]; clamped to 20",
                self.zones.max_recents
            ));
            self.zones.max_recents = 20;
        }

        clamp_f32(
            &mut self.sounds.volume,
            0.0,
            1.0,
            0.65,
            "sounds.volume",
            &mut warnings,
        );

        let mut cleaned_pinned = Vec::with_capacity(self.pinned_apps.len());
        for mut item in self.pinned_apps.drain(..) {
            if item.kind == PinnedItemKind::App {
                let valid_id = item
                    .desktop_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                match valid_id {
                    Some(id) => item.desktop_id = Some(id),
                    None => {
                        warnings.push("pinned_apps app entry missing desktop_id; dropped".into());
                        continue;
                    }
                }
            } else {
                item.desktop_id = None;
            }
            cleaned_pinned.push(item);
        }
        self.pinned_apps = cleaned_pinned;

        let before_stacks = self.stacks.len();
        self.stacks.retain(|s| !s.path.trim().is_empty());
        if self.stacks.len() != before_stacks {
            let dropped = before_stacks - self.stacks.len();
            warnings.push(format!("dropped {dropped} stacks entry with empty path"));
        }

        warnings
    }
}

fn clamp_u32(val: &mut u32, min: u32, max: u32, field: &str, warnings: &mut Vec<String>) {
    let clamped = (*val).clamp(min, max);
    if clamped != *val {
        warnings.push(format!(
            "{field} {} out of range [{min}, {max}]; clamped to {clamped}",
            *val
        ));
        *val = clamped;
    }
}

fn clamp_f64(
    val: &mut f64,
    min: f64,
    max: f64,
    fallback: f64,
    field: &str,
    warnings: &mut Vec<String>,
) {
    if !val.is_finite() {
        warnings.push(format!("{field} is not finite; reset to {fallback}"));
        *val = fallback;
        return;
    }
    let clamped = val.clamp(min, max);
    if (clamped - *val).abs() > f64::EPSILON {
        warnings.push(format!(
            "{field} {} out of range [{min}, {max}]; clamped to {clamped}",
            *val
        ));
        *val = clamped;
    }
}

fn clamp_f32(
    val: &mut f32,
    min: f32,
    max: f32,
    fallback: f32,
    field: &str,
    warnings: &mut Vec<String>,
) {
    if !val.is_finite() {
        warnings.push(format!("{field} is not finite; reset to {fallback}"));
        *val = fallback;
        return;
    }
    let clamped = val.clamp(min, max);
    if (clamped - *val).abs() > f32::EPSILON {
        warnings.push(format!(
            "{field} {} out of range [{min}, {max}]; clamped to {clamped}",
            *val
        ));
        *val = clamped;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DockEdge {
    #[default]
    Bottom,
    Left,
    Right,
    Top,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub edge: DockEdge,
    pub tile_size: u32,
    pub gap: u32,
    pub pad_main: u32,
    pub pad_cross: u32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            edge: DockEdge::Bottom,
            tile_size: 48,
            gap: 6,
            pad_main: 8,
            pad_cross: 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MagnificationKernelConfig {
    #[default]
    Quintic,
    Cosine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicsConfig {
    pub magnification: bool,
    pub large_size: u32,
    pub kernel: MagnificationKernelConfig,
    pub influence_radius_tiles: f64,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            magnification: true,
            large_size: 78,
            kernel: MagnificationKernelConfig::Quintic,
            influence_radius_tiles: 3.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AutohideMode {
    /// Always auto-hide, leaving a single bold white home-indicator pill line when hidden.
    #[default]
    Always,
    Off,
    DodgeActive,
    DodgeAny,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutohideConfig {
    pub mode: AutohideMode,
    pub delay_ms: u32,
    pub hide_delay_ms: u32,
    pub duration_ms: u32,
    pub hide_in_fullscreen: bool,
}

impl Default for AutohideConfig {
    fn default() -> Self {
        Self {
            mode: AutohideMode::Always,
            delay_ms: 120,
            hide_delay_ms: 220,
            duration_ms: 280,
            hide_in_fullscreen: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlassMaterial {
    #[default]
    Clear,
    Regular,
    Tinted,
    Solid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GlassConfig {
    pub material: GlassMaterial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    #[default]
    Default,
    Dark,
    Clear,
    Tinted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconsConfig {
    pub style: IconStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint_hex: Option<String>,
    pub sync_matugen: bool,
}

impl Default for IconsConfig {
    fn default() -> Self {
        Self {
            style: IconStyle::Default,
            tint_hex: None,
            sync_matugen: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub show_indicators: bool,
    pub dim_minimized: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            show_indicators: true,
            dim_minimized: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationsConfig {
    pub launch_bounce: bool,
}

impl Default for AnimationsConfig {
    fn default() -> Self {
        Self { launch_bounce: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZonesConfig {
    pub show_recents: bool,
    pub max_recents: usize,
    pub running_only: bool,
}

impl Default for ZonesConfig {
    fn default() -> Self {
        Self {
            show_recents: false,
            max_recents: 3,
            running_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MinimizeEffect {
    #[default]
    Genie,
    Scale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MinimizeConfig {
    pub effect: MinimizeEffect,
    pub into_app_icon: bool,
}

impl Default for MinimizeConfig {
    fn default() -> Self {
        Self {
            effect: MinimizeEffect::Genie,
            into_app_icon: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScrollAction {
    #[default]
    Preview,
    CycleWindows,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InteractionsConfig {
    pub scroll_action: ScrollAction,
}

impl Default for InteractionsConfig {
    fn default() -> Self {
        Self {
            scroll_action: ScrollAction::Preview,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AccessibilityConfig {
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub increase_contrast: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PinnedItemKind {
    #[default]
    App,
    Spacer,
    SmallSpacer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedItem {
    #[serde(rename = "type", default)]
    pub kind: PinnedItemKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_id: Option<String>,
}

impl PinnedItem {
    pub fn app(desktop_id: impl Into<String>) -> Self {
        Self {
            kind: PinnedItemKind::App,
            desktop_id: Some(desktop_id.into()),
        }
    }

    pub fn spacer() -> Self {
        Self {
            kind: PinnedItemKind::Spacer,
            desktop_id: None,
        }
    }

    pub fn small_spacer() -> Self {
        Self {
            kind: PinnedItemKind::SmallSpacer,
            desktop_id: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StackDisplayAs {
    #[default]
    Stack,
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StackViewAs {
    #[default]
    Auto,
    Fan,
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StackSortBy {
    #[default]
    Name,
    DateAdded,
    DateModified,
    DateCreated,
    Kind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StackConfig {
    pub path: String,
    pub display_as: StackDisplayAs,
    pub view_as: StackViewAs,
    pub sort_by: StackSortBy,
}

impl Default for StackConfig {
    fn default() -> Self {
        Self {
            path: String::new(),
            display_as: StackDisplayAs::Stack,
            view_as: StackViewAs::Auto,
            sort_by: StackSortBy::Name,
        }
    }
}

impl StackConfig {
    pub fn expanded_path(&self) -> PathBuf {
        expand_tilde(&self.path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SoundPlayer {
    #[default]
    Auto,
    #[serde(rename = "pw-play")]
    PwPlay,
    Paplay,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundsConfig {
    pub enabled: bool,
    pub volume: f32,
    pub player: SoundPlayer,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poof: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trash_move: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trash_empty: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounce: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimize: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restore: Option<PathBuf>,
}

impl Default for SoundsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 0.65,
            player: SoundPlayer::Auto,
            poof: None,
            trash_move: None,
            trash_empty: None,
            bounce: None,
            minimize: None,
            restore: None,
        }
    }
}

impl SoundsConfig {
    /// Returns the optional custom file path override for the given event.
    pub fn override_for(&self, event: SoundEvent) -> Option<&Path> {
        match event {
            SoundEvent::Poof => self.poof.as_deref(),
            SoundEvent::TrashMove => self.trash_move.as_deref(),
            SoundEvent::TrashEmpty => self.trash_empty.as_deref(),
            SoundEvent::Bounce => self.bounce.as_deref(),
            SoundEvent::Minimize => self.minimize.as_deref(),
            SoundEvent::Restore => self.restore.as_deref(),
        }
    }
}

/// Transactional TOML configuration manager.
///
/// Guarantees `config()` is always validated and never replaced by a malformed
/// file: parse or read errors retain the previous known-good configuration and
/// return a human-readable warning string.
#[derive(Debug, Clone)]
pub struct ConfigManager {
    path: PathBuf,
    current: DockConfig,
}

impl ConfigManager {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            current: DockConfig::default(),
        }
    }

    pub fn with_default_path() -> Self {
        Self::new(default_config_path())
    }

    /// Creates a manager for `path` and immediately performs an initial `load()`.
    pub fn load_or_default(path: impl Into<PathBuf>) -> (Self, Option<String>) {
        let mut mgr = Self::new(path);
        let warning = mgr.load();
        (mgr, warning)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn config(&self) -> &DockConfig {
        &self.current
    }

    /// Reloads configuration from disk.
    ///
    /// - Missing file: resets to validated defaults and returns `None`.
    /// - Unreadable file or malformed TOML: retains last-good config and returns `Some(warning)`.
    /// - Valid TOML: validates/clamps, commits atomically, and returns `Some(warning)` only if
    ///   one or more values were clamped or dropped.
    pub fn load(&mut self) -> Option<String> {
        match fs::read_to_string(&self.path) {
            Ok(content) => self.load_from_str(&content),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                self.current = DockConfig::default();
                None
            }
            Err(err) => Some(format!(
                "failed to read config '{}': {err}; retaining previous config",
                self.path.display()
            )),
        }
    }

    /// Parses and validates TOML text transactionally, retaining the previous
    /// configuration on any parse error.
    pub fn load_from_str(&mut self, toml_src: &str) -> Option<String> {
        match toml::from_str::<DockConfig>(toml_src) {
            Ok(mut candidate) => {
                let warnings = candidate.validate();
                self.current = candidate;
                (!warnings.is_empty()).then(|| warnings.join("; "))
            }
            Err(err) => Some(format!(
                "failed to parse config '{}': {err}; retaining previous config",
                self.path.display()
            )),
        }
    }

    /// Validates and commits an in-memory config update.
    pub fn update(&mut self, mut next: DockConfig) -> Option<String> {
        let warnings = next.validate();
        self.current = next;
        (!warnings.is_empty()).then(|| warnings.join("; "))
    }

    pub fn is_pinned(&self, desktop_id: &str) -> bool {
        self.current.is_pinned(desktop_id)
    }

    pub fn pin_app(&mut self, desktop_id: &str) -> bool {
        self.current.pin_app(desktop_id)
    }

    pub fn unpin_app(&mut self, desktop_id: &str) -> bool {
        self.current.unpin_app(desktop_id)
    }

    pub fn reorder_pinned(&mut self, from_idx: usize, to_idx: usize) -> bool {
        self.current.reorder_pinned(from_idx, to_idx)
    }

    pub fn set_tile_size(&mut self, tile_size: u32) -> bool {
        self.current.set_tile_size(tile_size)
    }

    pub fn add_stack(&mut self, path: impl Into<PathBuf>) -> bool {
        self.current.add_stack(path)
    }

    pub fn update_stack(
        &mut self,
        path: &Path,
        display_as: Option<StackDisplayAs>,
        view_as: Option<StackViewAs>,
        sort_by: Option<StackSortBy>,
    ) -> bool {
        self.current.update_stack(path, display_as, view_as, sort_by)
    }

    pub fn remove_stack(&mut self, path: &Path) -> bool {
        self.current.remove_stack(path)
    }

    pub fn set_glass_material(&mut self, material: GlassMaterial) {
        self.current.set_glass_material(material);
    }

    pub fn set_icon_style(&mut self, style: IconStyle) {
        self.current.set_icon_style(style);
    }

    /// Atomically persists the current config using a sibling temp file, fsync,
    /// and rename so readers never observe a truncated TOML file.
    pub fn save_atomic(&self) -> io::Result<()> {
        let serialized = toml::to_string_pretty(&self.current)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;

        let file_name = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("dock.toml");
        let (tmp_path, mut file) = loop {
            let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate =
                parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(file) => break (candidate, file),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        };

        let write_result = (|| -> io::Result<()> {
            file.write_all(serialized.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp_path, &self.path)
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result
    }
}
