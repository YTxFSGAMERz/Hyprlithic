//! `quickshell:settings` — Settings panel & Welcome onboarding state machine.
//!
//! Mirrors:
//! - `modules/ii/settings/{Settings,SettingsContent,DashboardSettingsCatalog,DashboardBarWidgets}.qml`
//! - `modules/ii/settings/pages/{QuickConfig,GeneralConfig,BarConfig,BackgroundConfig,InterfaceConfig,ServicesConfig,HyprlandConfig,Profile,About}.qml`
//! - `services/{SettingsPages,SettingsSearchIndex,SettingsQuickControls,DotsUpdater,FirstRunExperience}.qml`
//! - `welcome.qml`
//!
//! Note: Hyprland-only; `NiriConfig` is intentionally omitted.

pub mod catalog;
pub mod pages_core;
pub mod pages_desktop;
pub mod welcome;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use catalog::{DashboardSettingsCatalog, SearchResult, SettingsQuickControls, SettingsSearchIndex};
use pages_core::CorePagesState;
use pages_desktop::{BarZone, DesktopPagesState};
use welcome::WelcomeState;

pub const NAMESPACE: &str = "quickshell:settings";
pub const GLASS_NAMESPACE: &str = "hyprlithic-settings";
pub const WINDOW_WIDTH: f32 = 980.0;
pub const WINDOW_HEIGHT: f32 = 665.0;
pub const MINIMAL_SCALE: f32 = 0.75;
pub const EXPANDED_NAV_THRESHOLD: f32 = 900.0;
pub const NAV_WIDTH_EXPANDED: f32 = 195.0;
pub const NAV_WIDTH_COMPACT: f32 = 56.0;

/// Settings presentation style (`settings.style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsStyle {
    Default,
    Minimal,
    Dashboard,
}

impl SettingsStyle {
    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Minimal => "minimal",
            Self::Dashboard => "dashboard",
        }
    }

    pub fn from_config_str(s: &str) -> Option<Self> {
        match s {
            "default" => Some(Self::Default),
            "minimal" => Some(Self::Minimal),
            "dashboard" => Some(Self::Dashboard),
            _ => None,
        }
    }

    pub const fn scale_factor(self) -> f32 {
        match self {
            Self::Minimal => MINIMAL_SCALE,
            Self::Default | Self::Dashboard => 1.0,
        }
    }
}

/// Settings page identifier (Hyprland-only; Niri intentionally skipped).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPageId {
    Quick,
    General,
    Bar,
    Desktop,
    Interface,
    Services,
    Hyprland,
    About,
    Profile,
}

impl SettingsPageId {
    /// Sidebar pages in the exact order defined by `SettingsPages.qml`.
    pub const SIDEBAR_PAGES: [Self; 8] = [
        Self::Quick,
        Self::General,
        Self::Bar,
        Self::Desktop,
        Self::Interface,
        Self::Services,
        Self::Hyprland,
        Self::About,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::General => "general",
            Self::Bar => "bar",
            Self::Desktop => "desktop",
            Self::Interface => "interface",
            Self::Services => "services",
            Self::Hyprland => "hyprland",
            Self::About => "about",
            Self::Profile => "profile",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Quick => "Quick",
            Self::General => "General",
            Self::Bar => "Bar",
            Self::Desktop => "Desktop",
            Self::Interface => "Interface",
            Self::Services => "Services",
            Self::Hyprland => "Hyprland",
            Self::About => "About",
            Self::Profile => "Profile",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Quick => "instant_mix",
            Self::General => "browse",
            Self::Bar => "toast",
            Self::Desktop => "texture",
            Self::Interface => "bottom_app_bar",
            Self::Services => "settings",
            Self::Hyprland => "select_window_2",
            Self::About => "info",
            Self::Profile => "person",
        }
    }

    pub const fn icon_rotation(self) -> f32 {
        match self {
            Self::Bar => 180.0,
            _ => 0.0,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "quick" => Some(Self::Quick),
            "general" => Some(Self::General),
            "bar" => Some(Self::Bar),
            "desktop" => Some(Self::Desktop),
            "interface" => Some(Self::Interface),
            "services" => Some(Self::Services),
            "hyprland" => Some(Self::Hyprland),
            "about" => Some(Self::About),
            "profile" => Some(Self::Profile),
            _ => None,
        }
    }
}

/// Sidebar navigation item descriptor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavItem {
    pub id: SettingsPageId,
    pub label: &'static str,
    pub icon: &'static str,
    pub icon_rotation: f32,
}

pub fn default_nav_items() -> Vec<NavItem> {
    SettingsPageId::SIDEBAR_PAGES
        .iter()
        .map(|&id| NavItem {
            id,
            label: id.label(),
            icon: id.icon(),
            icon_rotation: id.icon_rotation(),
        })
        .collect()
}

/// Typed value stored in `config.json` paths.
#[derive(Debug, Clone, PartialEq)]
pub enum ConfigValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<String>),
}

/// Tracked dirty-config change entry.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigChange {
    pub path: String,
    pub previous: Option<ConfigValue>,
    pub value: ConfigValue,
}

/// Lightweight, dependency-free draw/layout node descriptor for rendering.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawNode {
    Section {
        title: String,
        icon: String,
    },
    Text {
        label: String,
        value: String,
    },
    Toggle {
        label: String,
        config_path: String,
        value: bool,
    },
    SpinBox {
        label: String,
        config_path: String,
        value: i64,
        min: i64,
        max: i64,
        step: i64,
    },
    Slider {
        label: String,
        config_path: String,
        value: f32,
        min: f32,
        max: f32,
    },
    Select {
        label: String,
        config_path: String,
        selected: String,
        options: Vec<String>,
    },
    Button {
        label: String,
        icon: String,
        action: SettingsAction,
    },
    WidgetChip {
        zone: BarZone,
        index: usize,
        id: String,
        name: String,
        icon: String,
    },
    ProgressStep {
        current: usize,
        total: usize,
        label: String,
    },
}

/// Deep-link target used by search results and IPC navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsTarget {
    pub page: SettingsPageId,
    pub section: String,
    pub subsection: String,
    pub label: String,
}

/// Complete layout descriptor returned by `SettingsState::build_view`.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsView {
    pub open: bool,
    pub width: f32,
    pub height: f32,
    pub nav_expanded: bool,
    pub nav_width: f32,
    pub style: SettingsStyle,
    pub current_page: SettingsPageId,
    pub showing_profile: bool,
    pub nav_items: Vec<NavItem>,
    pub search_query: String,
    pub search_results: Vec<SearchResult>,
    pub content: Vec<DrawNode>,
    pub dirty_count: usize,
    pub scroll_y: f32,
    pub active_target: Option<SettingsTarget>,
}

/// Typed actions emitted by the settings and welcome modules.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsAction {
    Open,
    Close,
    SelectPage(SettingsPageId),
    SetSearchQuery(String),
    NavigateToTarget(SettingsTarget),
    SetConfig {
        path: String,
        value: ConfigValue,
    },
    ResetConfigPath {
        path: String,
    },
    ResetGlassDefaults,
    ExpandAllSections,
    BackupConfig,
    OpenConfigFile,
    CopyConfigPath,
    OpenConfigFolder,
    RestartShell,
    CheckUpdates,
    RunSystemUpdate,
    RunUpdateDots,
    ReorderBarWidgets {
        zone: BarZone,
        widgets: Vec<String>,
    },
    MoveBarWidget {
        from_zone: BarZone,
        from_index: usize,
        to_zone: BarZone,
        to_index: usize,
    },
    AddBarWidget {
        zone: BarZone,
        widget_id: String,
    },
    RemoveBarWidget {
        zone: BarZone,
        index: usize,
    },
    ApplyHyprlandKey {
        key: String,
        value: ConfigValue,
    },
    ApplyHyprlandAnimPreset {
        preset: String,
    },
    ApplyBorderColors,
    ResetBorderColors,
    PickWallpaper,
    RandomKonachanWallpaper,
    SetThemeMode {
        dark: bool,
    },
    CompleteWelcome {
        show_next_time: bool,
    },
    GenerateTranslation {
        locale: String,
    },
    OpenCheatsheet,
    OpenUrl(String),
}

/// Top-level Settings state machine.
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub open: bool,
    pub style: SettingsStyle,
    pub current_page: SettingsPageId,
    pub showing_profile: bool,
    pub search_query: String,
    pub scroll_y: f32,
    pub copied_path_feedback: bool,
    pub active_target: Option<SettingsTarget>,
    pub dirty: BTreeMap<String, ConfigChange>,
    pub core: CorePagesState,
    pub desktop: DesktopPagesState,
    pub welcome: WelcomeState,
    pub catalog: DashboardSettingsCatalog,
    pub quick_controls: SettingsQuickControls,
    pub search_index: SettingsSearchIndex,
}

impl Default for SettingsState {
    fn default() -> Self {
        let catalog = DashboardSettingsCatalog::default();
        let search_index = SettingsSearchIndex::from_catalog(&catalog, &default_nav_items());
        Self {
            open: false,
            style: SettingsStyle::Default,
            current_page: SettingsPageId::Quick,
            showing_profile: false,
            search_query: String::new(),
            scroll_y: 0.0,
            copied_path_feedback: false,
            active_target: None,
            dirty: BTreeMap::new(),
            core: CorePagesState::default(),
            desktop: DesktopPagesState::default(),
            welcome: WelcomeState::default(),
            catalog,
            quick_controls: SettingsQuickControls::default(),
            search_index,
        }
    }
}

impl SettingsState {
    pub fn open_panel(&mut self) -> SettingsAction {
        self.open = true;
        SettingsAction::Open
    }

    pub fn close_panel(&mut self) -> SettingsAction {
        self.open = false;
        self.search_query.clear();
        SettingsAction::Close
    }

    pub fn toggle(&mut self) -> SettingsAction {
        if self.open {
            self.close_panel()
        } else {
            self.open_panel()
        }
    }

    pub fn select_page(&mut self, page: SettingsPageId) -> SettingsAction {
        if page == SettingsPageId::Profile {
            self.showing_profile = true;
        } else {
            self.current_page = page;
            self.showing_profile = false;
        }
        self.scroll_y = 0.0;
        SettingsAction::SelectPage(page)
    }

    pub fn next_page(&mut self) -> SettingsAction {
        let pages = SettingsPageId::SIDEBAR_PAGES;
        let idx = pages
            .iter()
            .position(|&p| p == self.current_page)
            .unwrap_or(0);
        let next = pages[(idx + 1) % pages.len()];
        self.select_page(next)
    }

    pub fn prev_page(&mut self) -> SettingsAction {
        let pages = SettingsPageId::SIDEBAR_PAGES;
        let idx = pages
            .iter()
            .position(|&p| p == self.current_page)
            .unwrap_or(0);
        let prev = pages[(idx + pages.len() - 1) % pages.len()];
        self.select_page(prev)
    }

    pub fn toggle_profile(&mut self) {
        self.showing_profile = !self.showing_profile;
        self.scroll_y = 0.0;
    }

    pub fn set_search_query(&mut self, query: impl Into<String>) -> SettingsAction {
        let q = query.into();
        self.search_query = q.clone();
        SettingsAction::SetSearchQuery(q)
    }

    /// Mirrors `SettingsContent.handleEscape`: clears search query first.
    /// Returns `true` if Escape was consumed by clearing the search bar.
    pub fn handle_escape(&mut self) -> bool {
        if !self.search_query.is_empty() {
            self.search_query.clear();
            return true;
        }
        false
    }

    pub fn search(&self, limit: usize) -> Vec<SearchResult> {
        self.search_index.search(&self.search_query, limit)
    }

    pub fn go_to_target(&mut self, target: SettingsTarget) -> SettingsAction {
        self.select_page(target.page);
        self.search_query.clear();
        self.active_target = Some(target.clone());
        SettingsAction::NavigateToTarget(target)
    }

    pub fn scroll_by(&mut self, delta: f32, max_y: f32) {
        self.scroll_y = (self.scroll_y + delta).clamp(0.0, max_y.max(0.0));
    }

    pub fn is_dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub fn clear_dirty(&mut self) {
        self.dirty.clear();
    }

    /// Apply a `config.json` change, updating page state and recording dirty diff.
    pub fn set_config(
        &mut self,
        path: impl Into<String>,
        value: ConfigValue,
        previous: Option<ConfigValue>,
    ) -> SettingsAction {
        let path = path.into();
        if path == "settings.style" {
            if let ConfigValue::Str(ref s) = value {
                if let Some(style) = SettingsStyle::from_config_str(s) {
                    self.style = style;
                }
            }
        }
        self.core.apply_config(&path, &value);
        self.desktop.apply_config(&path, &value);

        self.dirty
            .entry(path.clone())
            .and_modify(|entry| entry.value = value.clone())
            .or_insert_with(|| ConfigChange {
                path: path.clone(),
                previous,
                value: value.clone(),
            });

        SettingsAction::SetConfig { path, value }
    }

    /// Revert a tracked dirty change if its previous value was captured.
    pub fn revert_config(&mut self, path: &str) -> Option<SettingsAction> {
        let change = self.dirty.remove(path)?;
        let prev = change.previous?;
        self.core.apply_config(path, &prev);
        self.desktop.apply_config(path, &prev);
        Some(SettingsAction::SetConfig {
            path: path.to_string(),
            value: prev,
        })
    }

    pub fn diff_summary(&self) -> Vec<ConfigChange> {
        self.dirty.values().cloned().collect()
    }

    pub fn reset_glass_defaults(&mut self) -> SettingsAction {
        self.desktop.background.glass.reset_defaults();
        let g = &self.desktop.background.glass;
        for (path, value) in [
            ("background.widgets.glass.tint", ConfigValue::Str(g.tint.clone())),
            ("background.widgets.glass.tintStrength", ConfigValue::Float(g.tint_strength as f64)),
            ("background.widgets.glass.rimWidth", ConfigValue::Float(g.rim_width as f64)),
            ("background.widgets.glass.pull", ConfigValue::Float(g.pull as f64)),
            ("background.widgets.glass.split", ConfigValue::Float(g.split as f64)),
            ("background.widgets.glass.haze", ConfigValue::Float(g.haze as f64)),
            ("background.widgets.glass.vividness", ConfigValue::Float(g.vividness as f64)),
            ("background.widgets.glass.sheen", ConfigValue::Float(g.sheen as f64)),
        ] {
            self.dirty.insert(
                path.to_string(),
                ConfigChange {
                    path: path.to_string(),
                    previous: None,
                    value,
                },
            );
        }
        SettingsAction::ResetGlassDefaults
    }

    /// Build complete render/layout descriptor for the current viewport.
    pub fn build_view(&self, viewport_w: f32, viewport_h: f32) -> SettingsView {
        let scale = self.style.scale_factor();
        let pad = if self.style == SettingsStyle::Minimal {
            70.0
        } else {
            80.0
        };
        let width = (WINDOW_WIDTH * scale).min((viewport_w - pad).max(320.0)).max(320.0);
        let height = (WINDOW_HEIGHT * scale).min((viewport_h - 80.0).max(240.0)).max(240.0);
        let nav_expanded = width > EXPANDED_NAV_THRESHOLD;
        let nav_width = if nav_expanded {
            NAV_WIDTH_EXPANDED
        } else {
            NAV_WIDTH_COMPACT
        };

        let content = if self.showing_profile {
            self.core.build_profile_view()
        } else {
            match self.current_page {
                SettingsPageId::Quick => self.core.build_quick_view(),
                SettingsPageId::General => self.core.build_general_view(),
                SettingsPageId::Bar => self.desktop.build_bar_view(),
                SettingsPageId::Desktop => self.desktop.build_background_view(),
                SettingsPageId::Interface => self.core.build_interface_view(),
                SettingsPageId::Services => self.desktop.build_services_view(),
                SettingsPageId::Hyprland => self.desktop.build_hyprland_view(),
                SettingsPageId::About => self.core.build_about_view(),
                SettingsPageId::Profile => self.core.build_profile_view(),
            }
        };

        let search_results = if self.search_query.trim().is_empty() {
            Vec::new()
        } else {
            self.search(15)
        };

        SettingsView {
            open: self.open,
            width,
            height,
            nav_expanded,
            nav_width,
            style: self.style,
            current_page: self.current_page,
            showing_profile: self.showing_profile,
            nav_items: default_nav_items(),
            search_query: self.search_query.clone(),
            search_results,
            content,
            dirty_count: self.dirty.len(),
            scroll_y: self.scroll_y,
            active_target: self.active_target.clone(),
        }
    }
}
