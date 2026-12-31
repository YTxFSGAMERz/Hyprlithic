//! Complete `SettingsSearchIndex`, `DashboardSettingsCatalog`, and
//! `SettingsQuickControls` indexing real Hyprlithic `config.json` paths.
//!
//! Mirrors:
//! - `services/SettingsSearchIndex.qml`
//! - `services/SettingsQuickControls.qml`
//! - `modules/ii/settings/DashboardSettingsCatalog.qml`

use super::{NavItem, SettingsPageId};

/// Type of interactive control for a setting entry.
#[derive(Debug, Clone, PartialEq)]
pub enum ControlKind {
    Switch,
    Spin {
        min: i64,
        max: i64,
        step: i64,
    },
    Slider {
        min: f32,
        max: f32,
        stops: Vec<f32>,
        percent_tooltip: bool,
    },
    Select {
        options: Vec<SelectOption>,
    },
    TextArea,
    ShapeSelect,
}

/// Option item inside a `Select` control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub label: &'static str,
    pub icon: &'static str,
    pub value: &'static str,
}

impl SelectOption {
    pub const fn new(label: &'static str, icon: &'static str, value: &'static str) -> Self {
        Self { label, icon, value }
    }
}

/// Quick-control definition matching `SettingsQuickControls.qml`.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickControlSpec {
    pub page_id: SettingsPageId,
    pub section: &'static str,
    pub subsection: &'static str,
    pub label: &'static str,
    pub config_path: &'static str,
    pub kind: ControlKind,
}

/// Card definition matching `DashboardSettingsCatalog.qml`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogCard {
    pub page_id: SettingsPageId,
    pub section: &'static str,
    pub subsection: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
    pub config_path: &'static str,
    pub kind: ControlKind,
}

/// Kind of searchable entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SearchEntryKind {
    Page,
    Section,
    Option,
}

/// Indexed entry in `SettingsSearchIndex`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEntry {
    pub page_id: SettingsPageId,
    pub page_name: &'static str,
    pub icon: &'static str,
    pub kind: SearchEntryKind,
    pub section: &'static str,
    pub subsection: &'static str,
    pub label: &'static str,
    pub config_path: &'static str,
}

/// Ranked search result returned by `SettingsSearchIndex::search`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub entry: SearchEntry,
    pub score: i32,
}

/// Registry of quick controls backed by real `config.json` paths.
#[derive(Debug, Clone)]
pub struct SettingsQuickControls {
    controls: Vec<QuickControlSpec>,
}

impl Default for SettingsQuickControls {
    fn default() -> Self {
        Self {
            controls: build_quick_controls(),
        }
    }
}

impl SettingsQuickControls {
    pub fn all(&self) -> &[QuickControlSpec] {
        &self.controls
    }

    /// Mirrors `SettingsQuickControls.find(pageId, rawSection, rawSubsection, rawLabel)`.
    pub fn find(
        &self,
        page_id: SettingsPageId,
        section: &str,
        subsection: &str,
        label: &str,
    ) -> Option<&QuickControlSpec> {
        self.controls
            .iter()
            .find(|c| {
                c.page_id == page_id
                    && c.section == section
                    && c.subsection == subsection
                    && c.label == label
            })
            .or_else(|| {
                self.controls.iter().find(|c| {
                    c.page_id == page_id
                        && c.section == section
                        && c.subsection.is_empty()
                        && c.label == label
                })
            })
            .or_else(|| {
                self.controls.iter().find(|c| {
                    c.page_id == page_id
                        && c.section.is_empty()
                        && c.subsection.is_empty()
                        && c.label == label
                })
            })
    }

    pub fn by_config_path(&self, path: &str) -> Option<&QuickControlSpec> {
        self.controls.iter().find(|c| c.config_path == path)
    }

    pub fn for_page(&self, page_id: SettingsPageId) -> Vec<&QuickControlSpec> {
        self.controls
            .iter()
            .filter(|c| c.page_id == page_id)
            .collect()
    }
}

/// Structured catalog of settings cards for Dashboard/Settings views.
#[derive(Debug, Clone)]
pub struct DashboardSettingsCatalog {
    cards: Vec<CatalogCard>,
}

impl Default for DashboardSettingsCatalog {
    fn default() -> Self {
        Self {
            cards: build_catalog_cards(),
        }
    }
}

impl DashboardSettingsCatalog {
    pub fn all(&self) -> &[CatalogCard] {
        &self.cards
    }

    pub fn cards_for_page(&self, page_id: SettingsPageId) -> Vec<&CatalogCard> {
        self.cards.iter().filter(|c| c.page_id == page_id).collect()
    }

    pub fn sections_for_page(&self, page_id: SettingsPageId) -> Vec<&'static str> {
        let mut sections = Vec::new();
        for card in self.cards.iter().filter(|c| c.page_id == page_id) {
            if !card.section.is_empty() && !sections.contains(&card.section) {
                sections.push(card.section);
            }
        }
        sections
    }

    pub fn by_path(&self, config_path: &str) -> Option<&CatalogCard> {
        self.cards.iter().find(|c| c.config_path == config_path)
    }
}

/// Full-text tokenized search index over all settings pages, sections, and options.
#[derive(Debug, Clone)]
pub struct SettingsSearchIndex {
    entries: Vec<SearchEntry>,
}

impl Default for SettingsSearchIndex {
    fn default() -> Self {
        let catalog = DashboardSettingsCatalog::default();
        Self::from_catalog(&catalog, &super::default_nav_items())
    }
}

impl SettingsSearchIndex {
    pub fn from_catalog(catalog: &DashboardSettingsCatalog, pages: &[NavItem]) -> Self {
        let mut entries = Vec::new();
        let mut seen_sections: Vec<(SettingsPageId, &'static str)> = Vec::new();

        for page in pages {
            entries.push(SearchEntry {
                page_id: page.id,
                page_name: page.label,
                icon: page.icon,
                kind: SearchEntryKind::Page,
                section: "",
                subsection: "",
                label: page.label,
                config_path: "",
            });
        }

        for card in catalog.all() {
            let page_meta = pages.iter().find(|p| p.id == card.page_id);
            let page_name = page_meta.map(|p| p.label).unwrap_or(card.page_id.label());
            let page_icon = page_meta.map(|p| p.icon).unwrap_or(card.icon);

            if !card.section.is_empty() && !seen_sections.contains(&(card.page_id, card.section)) {
                seen_sections.push((card.page_id, card.section));
                entries.push(SearchEntry {
                    page_id: card.page_id,
                    page_name,
                    icon: page_icon,
                    kind: SearchEntryKind::Section,
                    section: card.section,
                    subsection: "",
                    label: card.section,
                    config_path: "",
                });
            }

            entries.push(SearchEntry {
                page_id: card.page_id,
                page_name,
                icon: if card.icon.is_empty() {
                    page_icon
                } else {
                    card.icon
                },
                kind: SearchEntryKind::Option,
                section: card.section,
                subsection: card.subsection,
                label: card.label,
                config_path: card.config_path,
            });
        }

        Self { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Faithful port of `SettingsSearchIndex.scoreText`.
    pub fn score_text(text: &str, tokens: &[String]) -> i32 {
        let lower = text.to_ascii_lowercase();
        let mut score = 0;
        for token in tokens {
            if let Some(at) = lower.find(token.as_str()) {
                if lower == *token {
                    score += 100;
                } else if at == 0 {
                    score += 60;
                } else if lower.as_bytes().get(at - 1) == Some(&b' ') {
                    score += 40;
                } else {
                    score += 20;
                }
            }
        }
        score
    }

    /// Search settings using multi-token AND matching and ranked scoring.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchResult> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }

        let mut results = Vec::new();
        for entry in &self.entries {
            match entry.kind {
                SearchEntryKind::Page => {
                    let page_score = Self::score_text(entry.page_name, &tokens);
                    if page_score > 0 {
                        results.push(SearchResult {
                            entry: entry.clone(),
                            score: page_score + 50,
                        });
                    }
                }
                SearchEntryKind::Section | SearchEntryKind::Option => {
                    let haystack = format!(
                        "{} {} {} {} {}",
                        entry.label,
                        entry.section,
                        entry.subsection,
                        entry.page_name,
                        entry.config_path
                    )
                    .to_ascii_lowercase();
                    if !tokens.iter().all(|t| haystack.contains(t.as_str())) {
                        continue;
                    }
                    let label_score = Self::score_text(entry.label, &tokens);
                    let path_bonus = if !entry.config_path.is_empty()
                        && tokens
                            .iter()
                            .any(|t| entry.config_path.to_ascii_lowercase().contains(t.as_str()))
                    {
                        10
                    } else {
                        0
                    };
                    let section_boost = if entry.kind == SearchEntryKind::Section {
                        10
                    } else {
                        0
                    };
                    results.push(SearchResult {
                        entry: entry.clone(),
                        score: label_score + section_boost + path_bonus,
                    });
                }
            }
        }

        results.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.entry.kind.cmp(&b.entry.kind))
                .then_with(|| a.entry.label.cmp(b.entry.label))
        });
        results.truncate(limit);
        results
    }
}

fn qc_switch(
    page_id: SettingsPageId,
    section: &'static str,
    subsection: &'static str,
    label: &'static str,
    config_path: &'static str,
) -> QuickControlSpec {
    QuickControlSpec {
        page_id,
        section,
        subsection,
        label,
        config_path,
        kind: ControlKind::Switch,
    }
}

fn qc_spin(
    page_id: SettingsPageId,
    section: &'static str,
    subsection: &'static str,
    label: &'static str,
    config_path: &'static str,
    min: i64,
    max: i64,
    step: i64,
) -> QuickControlSpec {
    QuickControlSpec {
        page_id,
        section,
        subsection,
        label,
        config_path,
        kind: ControlKind::Spin { min, max, step },
    }
}

fn qc_slider(
    page_id: SettingsPageId,
    section: &'static str,
    subsection: &'static str,
    label: &'static str,
    config_path: &'static str,
    min: f32,
    max: f32,
    stops: Vec<f32>,
    percent_tooltip: bool,
) -> QuickControlSpec {
    QuickControlSpec {
        page_id,
        section,
        subsection,
        label,
        config_path,
        kind: ControlKind::Slider {
            min,
            max,
            stops,
            percent_tooltip,
        },
    }
}

fn qc_select(
    page_id: SettingsPageId,
    section: &'static str,
    subsection: &'static str,
    label: &'static str,
    config_path: &'static str,
    options: Vec<SelectOption>,
) -> QuickControlSpec {
    QuickControlSpec {
        page_id,
        section,
        subsection,
        label,
        config_path,
        kind: ControlKind::Select { options },
    }
}

fn build_quick_controls() -> Vec<QuickControlSpec> {
    use SettingsPageId::*;
    vec![
        // Quick
        qc_select(
            Quick,
            "Wallpaper & Colors",
            "",
            "Settings style",
            "settings.style",
            vec![
                SelectOption::new("Default", "settings_panorama", "default"),
                SelectOption::new("Minimal", "settings_heart", "minimal"),
                SelectOption::new("Dashboard", "dashboard", "dashboard"),
            ],
        ),
        qc_select(
            Quick,
            "Wallpaper & Colors",
            "",
            "Fake screen rounding",
            "appearance.fakeScreenRounding",
            vec![
                SelectOption::new("None", "crop_square", "0"),
                SelectOption::new("Always", "rounded_corner", "1"),
                SelectOption::new("When not fullscreen", "fullscreen_exit", "2"),
            ],
        ),
        // General
        qc_select(
            General,
            "Time",
            "",
            "Format",
            "time.format",
            vec![
                SelectOption::new("24h", "schedule", "hh:mm"),
                SelectOption::new("12h am/pm", "schedule", "h:mm ap"),
                SelectOption::new("12h AM/PM", "schedule", "h:mm AP"),
            ],
        ),
        qc_switch(General, "Time", "", "Second precision", "time.secondPrecision"),
        qc_switch(General, "Time", "", "Show date", "time.showDate"),
        qc_spin(General, "Pomodoro", "", "Focus (min)", "time.pomodoro.focus", 5, 120, 5),
        qc_spin(General, "Pomodoro", "", "Break (min)", "time.pomodoro.breakTime", 1, 60, 1),
        qc_spin(General, "Pomodoro", "", "Long break (min)", "time.pomodoro.longBreak", 5, 60, 5),
        qc_spin(
            General,
            "Pomodoro",
            "",
            "Cycles before long break",
            "time.pomodoro.cyclesBeforeLongBreak",
            1,
            10,
            1,
        ),
        qc_switch(General, "Night Light", "", "Automatic night light", "light.night.automatic"),
        qc_switch(General, "Night Light", "", "Anti-flashbang", "light.antiFlashbang.enable"),
        qc_spin(
            General,
            "Night Light",
            "",
            "Color temperature (K)",
            "light.night.colorTemperature",
            1500,
            6500,
            100,
        ),
        qc_switch(
            General,
            "Interactions & Scrolling",
            "",
            "Faster touchpad scrolling in shell",
            "interactions.scrolling.fasterTouchpadScroll",
        ),
        qc_spin(
            General,
            "Interactions & Scrolling",
            "",
            "Touchpad sensitivity (%)",
            "interactions.scrolling.touchpadSensitivity",
            50,
            800,
            25,
        ),
        qc_switch(
            General,
            "Interactions & Scrolling",
            "",
            "Hyprland right-edge dead pixel workaround",
            "interactions.deadPixelWorkaround.enable",
        ),
        qc_spin(General, "Battery", "", "Low warning", "battery.low", 0, 100, 5),
        qc_spin(General, "Battery", "", "Critical warning", "battery.critical", 0, 100, 5),
        qc_switch(General, "Battery", "", "Automatic suspend", "battery.automaticSuspend"),
        qc_spin(General, "Battery", "", "Full warning", "battery.full", 0, 101, 5),
        qc_switch(General, "Audio", "", "Earbang protection", "audio.protection.enable"),
        qc_spin(
            General,
            "Audio",
            "",
            "Max allowed increase",
            "audio.protection.maxAllowedIncrease",
            0,
            100,
            2,
        ),
        qc_spin(General, "Audio", "", "Volume limit", "audio.protection.maxAllowed", 0, 200, 2),
        qc_switch(General, "Sounds", "", "Battery", "sounds.battery"),
        qc_switch(General, "Sounds", "", "Pomodoro", "sounds.pomodoro"),
        qc_switch(
            General,
            "Work safety",
            "",
            "Hide clipboard images copied from sussy sources",
            "workSafety.enable.clipboard",
        ),
        qc_switch(
            General,
            "Work safety",
            "",
            "Hide sussy/anime wallpapers",
            "workSafety.enable.wallpaper",
        ),
        // Bar
        qc_select(
            Bar,
            "Positioning & Styles",
            "",
            "Bar position",
            "bar.bottom",
            vec![
                SelectOption::new("Top", "arrow_upward", "top"),
                SelectOption::new("Left", "arrow_back", "left"),
                SelectOption::new("Bottom", "arrow_downward", "bottom"),
                SelectOption::new("Right", "arrow_forward", "right"),
            ],
        ),
        qc_select(
            Bar,
            "Positioning & Styles",
            "",
            "Corner style",
            "bar.cornerStyle",
            vec![
                SelectOption::new("Hug", "line_curve", "0"),
                SelectOption::new("Float", "page_header", "1"),
                SelectOption::new("Rect", "toolbar", "2"),
                SelectOption::new("M3", "interests", "3"),
                SelectOption::new("M3 Hug", "category", "4"),
                SelectOption::new("Panel", "toolbar", "5"),
                SelectOption::new("Split Hug", "view_column", "6"),
            ],
        ),
        qc_select(
            Bar,
            "Positioning & Styles",
            "",
            "Group style",
            "bar.borderless",
            vec![
                SelectOption::new("Transparent", "block", "transparent"),
                SelectOption::new("Pills", "pill", "pills"),
                SelectOption::new("Separated", "view_column_2", "separated"),
                SelectOption::new("Segmented", "tablet", "segmented"),
            ],
        ),
        qc_switch(Bar, "Positioning & Styles", "", "Show Background", "bar.showBackground"),
        qc_switch(Bar, "Positioning & Styles", "", "Float style shadow", "bar.floatStyleShadow"),
        qc_switch(Bar, "Positioning & Styles", "", "Show Frame", "bar.showFrame"),
        qc_spin(Bar, "Positioning & Styles", "", "Frame thickness", "bar.frameThickness", 2, 10, 1),
        qc_switch(Bar, "Positioning & Styles", "", "Follow Frame Color", "bar.followFrameColor"),
        qc_switch(
            Bar,
            "Positioning & Styles",
            "",
            "Overlap windows when center-only",
            "bar.centerOnlyReserveFrame",
        ),
        qc_switch(Bar, "Positioning & Styles", "", "Verbose bar labels", "bar.verbose"),
        qc_select(
            Bar,
            "Positioning & Styles",
            "",
            "Autohide",
            "bar.autoHide.enable",
            vec![
                SelectOption::new("No", "close", "false"),
                SelectOption::new("Yes", "check", "true"),
            ],
        ),
        qc_spin(
            Bar,
            "Positioning & Styles",
            "",
            "Hover region width (px)",
            "bar.autoHide.hoverRegionWidth",
            1,
            20,
            1,
        ),
        qc_switch(Bar, "Positioning & Styles", "", "Push windows", "bar.autoHide.pushWindows"),
        qc_switch(
            Bar,
            "Positioning & Styles",
            "",
            "Show when pressing Super",
            "bar.autoHide.showWhenPressingSuper.enable",
        ),
        qc_spin(
            Bar,
            "Positioning & Styles",
            "",
            "Super reveal delay (ms)",
            "bar.autoHide.showWhenPressingSuper.delay",
            0,
            1000,
            20,
        ),
        qc_switch(Bar, "Dynamic Island", "", "Show media controls", "bar.dynamicIsland.showMediaControls"),
        qc_switch(
            Bar,
            "Notifications",
            "",
            "Unread indicator: show count",
            "bar.indicators.notifications.showUnreadCount",
        ),
        qc_switch(Bar, "Tray", "", "Make icons pinned by default", "tray.invertPinnedItems"),
        qc_switch(Bar, "Tray", "", "Tint icons", "tray.monochromeIcons"),
        qc_switch(Bar, "Tray", "", "Filter passive items", "tray.filterPassive"),
        qc_switch(Bar, "Tray", "", "Show item IDs", "tray.showItemId"),
        qc_spin(Bar, "Divider", "", "Space width (px)", "bar.divider.spacing", 4, 400, 2),
        qc_select(
            Bar,
            "Divider",
            "",
            "Style",
            "bar.divider.style",
            vec![
                SelectOption::new("Line", "more_vert", "rect"),
                SelectOption::new("Dot", "fiber_manual_record", "dot"),
                SelectOption::new("Space", "space_bar", "space"),
            ],
        ),
        qc_switch(Bar, "Utility buttons", "", "Screen snip", "bar.utilButtons.showScreenSnip"),
        qc_switch(Bar, "Utility buttons", "", "Color picker", "bar.utilButtons.showColorPicker"),
        qc_switch(Bar, "Utility buttons", "", "Keyboard toggle", "bar.utilButtons.showKeyboardToggle"),
        qc_switch(Bar, "Utility buttons", "", "Mic toggle", "bar.utilButtons.showMicToggle"),
        qc_switch(Bar, "Utility buttons", "", "Dark/Light toggle", "bar.utilButtons.showDarkModeToggle"),
        qc_switch(
            Bar,
            "Utility buttons",
            "",
            "Performance Profile",
            "bar.utilButtons.showPerformanceProfileToggle",
        ),
        qc_switch(Bar, "Utility buttons", "", "Record Screen", "bar.utilButtons.showScreenRecord"),
        qc_switch(Bar, "Utility buttons", "", "Wallpapers Toggle", "bar.utilButtons.showWallpaperToggle"),
        qc_spin(Bar, "Workspaces", "", "Workspaces shown", "bar.workspaces.shown", 1, 30, 1),
        qc_switch(Bar, "Workspaces", "", "Always show numbers", "bar.workspaces.alwaysShowNumbers"),
        qc_switch(Bar, "Workspaces", "", "Show app icons", "bar.workspaces.showAppIcons"),
        qc_switch(Bar, "Workspaces", "", "Monochrome workspace icons", "bar.workspaces.monochromeIcons"),
        qc_switch(Bar, "Workspaces", "", "Use Nerd Font glyphs", "bar.workspaces.useNerdFont"),
        qc_spin(
            Bar,
            "Workspaces",
            "",
            "Number reveal delay (ms)",
            "bar.workspaces.showNumberDelay",
            0,
            1500,
            50,
        ),
        qc_switch(Bar, "Battery", "", "Show percentage", "bar.battery.showPercentage"),
        qc_switch(Bar, "Battery", "", "Show charging", "bar.battery.showCharging"),
        qc_select(
            Bar,
            "Battery",
            "",
            "Style",
            "bar.battery.style",
            vec![
                SelectOption::new("Android", "battery_android_full", "bar"),
                SelectOption::new("Ring", "donut_large", "ring"),
                SelectOption::new("Icon", "battery_android_6", "icon"),
                SelectOption::new("Number", "pin", "number"),
                SelectOption::new("iOS", "tablet_mac", "ios"),
                SelectOption::new("macOS", "laptop_mac", "macos"),
                SelectOption::new("Windows", "desktop_windows", "windows"),
            ],
        ),
        qc_switch(Bar, "Resources", "", "CPU", "bar.resources.alwaysShowCpu"),
        qc_switch(Bar, "Resources", "", "CPU Temperature", "bar.resources.alwaysShowCpuTemp"),
        qc_switch(Bar, "Resources", "", "RAM", "bar.resources.alwaysShowRam"),
        qc_switch(Bar, "Resources", "", "Disk", "bar.resources.alwaysShowDisk"),
        qc_switch(Bar, "Resources", "", "Swap", "bar.resources.alwaysShowSwap"),
        qc_switch(Bar, "Resources", "", "Show Percentage", "bar.resources.showValue"),
        qc_spin(Bar, "Resources", "", "Polling interval (ms)", "resources.updateInterval", 100, 10000, 100),
        qc_spin(Bar, "Resources", "", "History samples", "resources.historyLength", 10, 300, 10),
        qc_spin(Bar, "Resources", "", "CPU warning (%)", "bar.resources.cpuWarningThreshold", 50, 100, 5),
        qc_spin(Bar, "Resources", "", "RAM warning (%)", "bar.resources.memoryWarningThreshold", 50, 100, 5),
        qc_spin(Bar, "Resources", "", "Swap warning (%)", "bar.resources.swapWarningThreshold", 50, 100, 5),
        qc_switch(Bar, "Media", "", "Pin media controls", "bar.media.alwaysVisible"),
        qc_switch(Bar, "Media", "", "Show only title", "bar.media.onlyTitle"),
        qc_switch(Bar, "Media", "", "Show lyrics in bar", "bar.media.showLyrics"),
        qc_spin(Bar, "Media", "", "Min media width", "bar.media.minWidth", 60, 300, 10),
        qc_spin(Bar, "Media", "", "Max media width", "bar.media.maxWidth", 100, 500, 10),
        qc_switch(Bar, "Tooltips", "", "Enable", "bar.tooltips.enable"),
        qc_switch(Bar, "Tooltips", "", "Click to show", "bar.tooltips.clickToShow"),
        qc_select(
            Bar,
            "Tooltips",
            "",
            "Style",
            "bar.tooltips.style",
            vec![
                SelectOption::new("Default", "tooltip", "default"),
                SelectOption::new("Morph", "join_inner", "morph"),
            ],
        ),
        // Desktop
        qc_switch(Desktop, "Wallpaper", "", "Preview wallpaper", "background.enableWallpaperPreview"),
        qc_switch(Desktop, "Wallpaper", "", "Blur wall", "background.showBlur"),
        qc_slider(Desktop, "Wallpaper", "", "Blur Size", "background.blurRadius", 1.0, 64.0, vec![32.0], false),
        qc_switch(Desktop, "Wallpaper", "", "Hide wallpaper when fullscreen", "background.hideWhenFullscreen"),
        qc_switch(Desktop, "Wallpaper", "Centered wallpaper", "Enable", "background.centeredWallpaper"),
        qc_slider(
            Desktop,
            "Wallpaper",
            "Centered wallpaper",
            "Size",
            "background.centeredWallpaperSize",
            400.0,
            800.0,
            vec![400.0],
            false,
        ),
        qc_switch(Desktop, "Parallax", "", "Workspace parallax", "background.parallax.enableWorkspace"),
        qc_switch(Desktop, "Parallax", "", "Sidebar parallax", "background.parallax.enableSidebar"),
        qc_switch(Desktop, "Parallax", "", "Vertical parallax", "background.parallax.vertical"),
        qc_switch(Desktop, "Parallax", "", "Auto vertical", "background.parallax.autoVertical"),
        qc_switch(Desktop, "Collage", "", "Enable collage", "background.collage.enable"),
        qc_spin(Desktop, "Collage", "", "Collage gap", "background.collage.gap", 0, 64, 2),
        qc_spin(Desktop, "Collage", "", "Collage margin", "background.collage.margin", 0, 96, 2),
        qc_spin(Desktop, "Collage", "", "Collage radius", "background.collage.radius", 0, 64, 2),
        qc_switch(Desktop, "Clock", "", "Enable", "background.widgets.clock.enable"),
        qc_switch(Desktop, "Clock", "", "Show only when locked", "background.widgets.clock.showOnlyWhenLocked"),
        qc_select(
            Desktop,
            "Clock",
            "",
            "Clock style",
            "background.widgets.clock.style",
            vec![
                SelectOption::new("Digital", "timer_10", "digital"),
                SelectOption::new("Cookie", "cookie", "cookie"),
                SelectOption::new("Daily", "today", "daily"),
                SelectOption::new("Pixel", "grid_view", "pixel"),
            ],
        ),
        qc_switch(Desktop, "Widgets", "", "Lock widget positions", "background.widgetsLocked"),
        qc_switch(Desktop, "Widgets", "", "Widget shadows", "background.widgets.shadow"),
        qc_switch(Desktop, "Widgets", "", "Blur behind widgets", "background.widgets.blurWidgets"),
        qc_slider(
            Desktop,
            "Widgets",
            "",
            "Widget blur radius",
            "background.widgets.blurRadius",
            1.0,
            64.0,
            vec![32.0],
            false,
        ),
        qc_switch(Desktop, "Widgets", "", "Show alignment grid while dragging", "background.showGrid"),
        qc_switch(Desktop, "Widgets", "", "Show snap lines when dropping", "background.showSnapLines"),
        qc_switch(Desktop, "Liquid Glass", "", "Enable Liquid Glass", "background.widgets.glass.enable"),
        qc_slider(Desktop, "Liquid Glass", "", "Tint strength", "background.widgets.glass.tintStrength", 0.0, 1.0, vec![0.1], true),
        qc_slider(Desktop, "Liquid Glass", "", "Rim width", "background.widgets.glass.rimWidth", 0.0, 64.0, vec![18.0], false),
        qc_slider(Desktop, "Liquid Glass", "", "Pull", "background.widgets.glass.pull", 0.0, 80.0, vec![32.0], false),
        qc_slider(Desktop, "Liquid Glass", "", "Split", "background.widgets.glass.split", 0.0, 0.5, vec![0.08], false),
        qc_slider(Desktop, "Liquid Glass", "", "Haze", "background.widgets.glass.haze", 0.0, 20.0, vec![2.0], false),
        qc_slider(Desktop, "Liquid Glass", "", "Vividness", "background.widgets.glass.vividness", 0.5, 2.5, vec![1.35], false),
        qc_slider(Desktop, "Liquid Glass", "", "Sheen", "background.widgets.glass.sheen", 0.0, 1.5, vec![0.75], false),
        // Interface
        qc_select(
            Interface,
            "Theme & Background",
            "",
            "Theme mode",
            "appearance.themeMode",
            vec![
                SelectOption::new("Smart", "auto_awesome", "smart"),
                SelectOption::new("Dark", "dark_mode", "dark"),
                SelectOption::new("Light", "light_mode", "light"),
            ],
        ),
        qc_switch(Interface, "Theme & Background", "", "Smart theme", "appearance.smartTheme"),
        qc_switch(Interface, "Theme & Background", "", "Extra background tint", "appearance.extraBackgroundTint"),
        qc_switch(Interface, "Transparency", "", "Enable", "appearance.transparency.enable"),
        qc_switch(Interface, "Transparency", "", "Automatic (from wallpaper)", "appearance.transparency.automatic"),
        qc_slider(
            Interface,
            "Transparency",
            "",
            "Background",
            "appearance.transparency.backgroundTransparency",
            0.0,
            0.6,
            vec![0.11],
            true,
        ),
        qc_slider(
            Interface,
            "Transparency",
            "",
            "Content",
            "appearance.transparency.contentTransparency",
            0.0,
            1.0,
            vec![0.57],
            true,
        ),
        qc_select(
            Interface,
            "Settings Panel",
            "",
            "Style",
            "settings.style",
            vec![
                SelectOption::new("Default", "settings_panorama", "default"),
                SelectOption::new("Minimal", "settings_heart", "minimal"),
                SelectOption::new("Dashboard", "dashboard", "dashboard"),
            ],
        ),
        qc_spin(Interface, "Settings Panel", "", "Border width", "settings.borderSize", 0, 10, 1),
        qc_switch(Interface, "Overview", "", "Enable", "overview.enable"),
        qc_spin(Interface, "Overview", "", "Rows", "overview.rows", 1, 20, 1),
        qc_spin(Interface, "Overview", "", "Columns", "overview.columns", 1, 20, 1),
        qc_spin(Interface, "Overview", "", "Scale (%)", "overview.scale", 1, 100, 1),
        qc_switch(Interface, "Dock", "", "Enable", "dock.enable"),
        qc_spin(Interface, "Dock", "", "Dock height", "dock.height", 36, 100, 2),
        qc_switch(Interface, "Dock", "", "Magnify", "dock.magnify"),
        qc_switch(Interface, "Dock", "", "Hover to reveal", "dock.hoverToReveal"),
        qc_switch(Interface, "Dock", "", "Pinned on startup", "dock.pinnedOnStartup"),
        qc_switch(Interface, "Dock", "", "Tint app icons", "dock.monochromeIcons"),
        qc_switch(Interface, "Lock screen", "", "Use Hyprlock (instead of Quickshell)", "lock.useHyprlock"),
        qc_switch(Interface, "Lock screen", "", "Enable blur", "lock.blur.enable"),
        qc_switch(Interface, "Lock screen", "", "Center clock", "lock.centerClock"),
        qc_switch(Interface, "Lock screen", "", "Require password to power off/restart", "lock.security.requirePasswordToPower"),
        // Services
        qc_select(
            Services,
            "AI",
            "",
            "AI tool mode",
            "ai.tool",
            vec![
                SelectOption::new("Functions", "function", "functions"),
                SelectOption::new("Search", "search", "search"),
                SelectOption::new("None", "block", "none"),
            ],
        ),
        qc_spin(Services, "Music Recognition", "", "Total duration timeout (s)", "musicRecognition.timeout", 10, 100, 2),
        qc_spin(Services, "Music Recognition", "", "Polling interval (s)", "musicRecognition.interval", 2, 10, 1),
        qc_switch(Services, "Search", "", "Use Levenshtein distance-based algorithm instead of fuzzy", "search.sloppy"),
        qc_switch(Services, "Search", "", "Show clipboard preview popups", "search.clipboardPreviewPopup"),
        qc_switch(Services, "Omni-search", "", "File & folder search (/)", "search.omni.enableFileSearch"),
        qc_switch(Services, "Omni-search", "", "Browser & launcher history suggestions", "search.omni.enableBrowserHistory"),
        qc_switch(Services, "Omni-search", "", "Direct URL / domain launch", "search.omni.enableDirectUrl"),
        qc_switch(Services, "Omni-search", "", "AI quick-launch shortcuts", "search.omni.enableAiShortcuts"),
        qc_switch(Services, "Omni-search", "", "Spotify play & queue shortcuts", "search.omni.enableSpotify"),
        qc_switch(Services, "System updates (Arch only)", "", "Enable update checks", "updates.enableCheck"),
        qc_spin(Services, "System updates (Arch only)", "", "Check interval (mins)", "updates.checkInterval", 60, 1440, 60),
        qc_spin(Services, "System updates (Arch only)", "", "Advise update threshold", "updates.adviseUpdateThreshold", 10, 500, 25),
        qc_spin(Services, "System updates (Arch only)", "", "Urgent update threshold", "updates.stronglyAdviseUpdateThreshold", 25, 1000, 25),
        qc_switch(Services, "Media & Conflict Killer", "", "Filter duplicate MPRIS media players", "media.filterDuplicatePlayers"),
        qc_switch(
            Services,
            "Media & Conflict Killer",
            "",
            "Auto-kill conflicting notification daemons",
            "conflictKiller.autoKillNotificationDaemons",
        ),
        qc_switch(
            Services,
            "Media & Conflict Killer",
            "",
            "Auto-kill conflicting trays",
            "conflictKiller.autoKillTrays",
        ),
        qc_switch(Services, "Weather", "", "Enable GPS based location", "bar.weather.enableGPS"),
        qc_switch(Services, "Weather", "", "Fahrenheit unit", "bar.weather.useUSCS"),
        qc_spin(Services, "Weather", "", "Polling interval (m)", "bar.weather.fetchInterval", 5, 50, 5),
        // Hyprland (Hyprland-only; Niri skipped)
        qc_select(
            Hyprland,
            "Layout",
            "",
            "Tiling Layout",
            "hyprland.general.layout",
            vec![
                SelectOption::new("Dwindle", "browse", "dwindle"),
                SelectOption::new("Master", "auto_awesome_mosaic", "master"),
                SelectOption::new("Scrolling", "view_carousel", "scrolling"),
            ],
        ),
        qc_spin(Hyprland, "Layout", "", "Gaps In", "hyprland.general.gapsIn", 0, 40, 1),
        qc_spin(Hyprland, "Layout", "", "Gaps Out", "hyprland.general.gapsOut", 0, 60, 1),
        qc_spin(Hyprland, "Layout", "", "Border Size", "hyprland.general.borderSize", 0, 10, 1),
        qc_switch(Hyprland, "Input", "", "Numlock by default", "hyprland.input.numlock"),
        qc_select(
            Hyprland,
            "Input",
            "",
            "Follow mouse",
            "hyprland.input.followMouse",
            vec![
                SelectOption::new("Disabled", "mouse", "0"),
                SelectOption::new("Full", "open_with", "1"),
                SelectOption::new("Loose", "drag_pan", "2"),
                SelectOption::new("Explicit", "ads_click", "3"),
            ],
        ),
        qc_spin(Hyprland, "Input", "Keyboard", "Repeat delay (ms)", "hyprland.input.repeatDelay", 100, 1000, 10),
        qc_spin(Hyprland, "Input", "Keyboard", "Repeat rate", "hyprland.input.repeatRate", 10, 100, 1),
        qc_switch(Hyprland, "Input", "Touchpad", "Natural scroll", "hyprland.input.touchpad.naturalScroll"),
        qc_switch(
            Hyprland,
            "Input",
            "Touchpad",
            "Disable while typing",
            "hyprland.input.touchpad.disableWhileTyping",
        ),
        qc_switch(
            Hyprland,
            "Input",
            "Touchpad",
            "Clickfinger behavior",
            "hyprland.input.touchpad.clickfingerBehavior",
        ),
        qc_spin(Hyprland, "Input", "Touchpad", "Scroll factor", "hyprland.input.touchpad.scrollFactor", 1, 30, 1),
        qc_switch(Hyprland, "Visual & Aesthetics", "", "Custom border colors", "hyprland.general.borderColor.enable"),
        qc_spin(Hyprland, "Visual & Aesthetics", "", "Window Rounding", "hyprland.decoration.rounding", 0, 30, 1),
        qc_spin(Hyprland, "Visual & Aesthetics", "", "Active Opacity", "hyprland.decoration.activeOpacity", 10, 100, 5),
        qc_spin(Hyprland, "Visual & Aesthetics", "", "Inactive Opacity", "hyprland.decoration.inactiveOpacity", 10, 100, 5),
        qc_switch(Hyprland, "Visual & Aesthetics", "Shadows, dimming & blur", "Blur", "hyprland.decoration.blur.enabled"),
        qc_spin(Hyprland, "Visual & Aesthetics", "Shadows, dimming & blur", "Blur Size", "hyprland.decoration.blur.size", 1, 20, 1),
        qc_spin(Hyprland, "Visual & Aesthetics", "Shadows, dimming & blur", "Blur Passes", "hyprland.decoration.blur.passes", 1, 6, 1),
        qc_switch(Hyprland, "Misc", "", "Focus on activate", "hyprland.misc.focusOnActivate"),
        qc_switch(Hyprland, "Animations", "", "Enable", "hyprland.animations.enable"),
        qc_select(
            Hyprland,
            "Animations",
            "",
            "Presets",
            "hyprland.animations.animation",
            vec![
                SelectOption::new("Elastic", "move_selection_right", "fast"),
                SelectOption::new("Normal", "animation", "normal"),
                SelectOption::new("Niri Like", "mobiledata_arrows", "niri"),
            ],
        ),
    ]
}

fn build_catalog_cards() -> Vec<CatalogCard> {
    let quick_controls = build_quick_controls();
    let mut cards: Vec<CatalogCard> = quick_controls
        .into_iter()
        .map(|qc| CatalogCard {
            page_id: qc.page_id,
            section: qc.section,
            subsection: qc.subsection,
            label: qc.label,
            description: qc.config_path,
            icon: qc.page_id.icon(),
            config_path: qc.config_path,
            kind: qc.kind,
        })
        .collect();

    use SettingsPageId::*;
    let extra = [
        (
            Quick,
            "Wallpaper & Colors",
            "Wallpaper path",
            "wallpaper",
            "background.wallpaperPath",
            ControlKind::TextArea,
        ),
        (
            Quick,
            "Wallpaper & Colors",
            "Palette type",
            "palette",
            "appearance.palette.type",
            ControlKind::Select {
                options: vec![
                    SelectOption::new("Tonal Spot", "palette", "scheme-tonal-spot"),
                    SelectOption::new("Fruit Salad", "palette", "scheme-fruit-salad"),
                    SelectOption::new("Expressive", "palette", "scheme-expressive"),
                    SelectOption::new("Monochrome", "palette", "scheme-monochrome"),
                    SelectOption::new("Neutral", "palette", "scheme-neutral"),
                    SelectOption::new("Rainbow", "palette", "scheme-rainbow"),
                    SelectOption::new("Vibrant", "palette", "scheme-vibrant"),
                ],
            },
        ),
        (
            General,
            "Language",
            "UI language",
            "language",
            "language.ui",
            ControlKind::TextArea,
        ),
        (
            Bar,
            "Bar layout",
            "Bar widgets layout",
            "view_column",
            "bar.layouts",
            ControlKind::ShapeSelect,
        ),
        (
            Desktop,
            "Wallpaper",
            "Lock screen wallpaper",
            "lock",
            "background.lockWall",
            ControlKind::TextArea,
        ),
        (
            Desktop,
            "Clock",
            "Quote text",
            "format_quote",
            "background.widgets.clock.quote.text",
            ControlKind::TextArea,
        ),
        (
            Services,
            "AI",
            "vLLM endpoint",
            "smart_toy",
            "ai.vllmEndpoint",
            ControlKind::TextArea,
        ),
        (
            Services,
            "Save paths",
            "Screen record path",
            "videocam",
            "screenRecord.savePath",
            ControlKind::TextArea,
        ),
        (
            Services,
            "Save paths",
            "Screenshot save path",
            "screenshot",
            "screenSnip.savePath",
            ControlKind::TextArea,
        ),
        (
            Services,
            "Weather",
            "City",
            "location_city",
            "bar.weather.city",
            ControlKind::TextArea,
        ),
        (
            Profile,
            "Identity",
            "Display name",
            "person",
            "profile.displayName",
            ControlKind::TextArea,
        ),
        (
            Profile,
            "Identity",
            "Description text",
            "badge",
            "profile.descriptionText",
            ControlKind::TextArea,
        ),
        (
            Profile,
            "Avatar",
            "Avatar path",
            "account_circle",
            "profile.avatarPath",
            ControlKind::TextArea,
        ),
        (
            About,
            "Config & Shell Actions",
            "Update Dots",
            "system_update_alt",
            "updates.dots",
            ControlKind::Switch,
        ),
        (
            About,
            "Config & Shell Actions",
            "Restart shell",
            "restart_alt",
            "shell.restart",
            ControlKind::Switch,
        ),
        (
            About,
            "Config & Shell Actions",
            "Backup config.json",
            "save",
            "settings.backup",
            ControlKind::Switch,
        ),
        (
            About,
            "Config & Shell Actions",
            "Reset glass defaults",
            "water_drop",
            "background.widgets.glass",
            ControlKind::Switch,
        ),
        (
            About,
            "Config & Shell Actions",
            "Expand all sections",
            "unfold_more",
            "settings.collapsedSections",
            ControlKind::Switch,
        ),
    ];

    for (page_id, section, label, icon, config_path, kind) in extra {
        cards.push(CatalogCard {
            page_id,
            section,
            subsection: "",
            label,
            description: config_path,
            icon,
            config_path,
            kind,
        });
    }

    cards
}
