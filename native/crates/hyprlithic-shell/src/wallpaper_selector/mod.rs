//! `quickshell:wallpaperSelector` — Wallpaper picker, Wallhaven search, ColorSchemes & Presets.
//!
//! Mirrors `modules/ii/wallpaperSelector/{WallpaperSelector,WallpaperSelectorContent,
//! LocalWallpaperGrid,OnlineWallpaperGrid,WallhavenSearchGrid}.qml`:
//! - Layer-shell namespace `quickshell:wallpaperSelector`, `WlrLayer::Overlay`.
//! - Sources: `Local`, `Online`, `Wallhaven`, `ColorSchemes`, `Presets`.
//! - Quick dirs, back/forward/up history, sort/filter, pagination, keyboard grid nav.
//! - Wallhaven 9-color filter groups matching QML verbatim.
//! - IPC shortcuts: `wallpaperSelectorToggle`, `wallpaperSelectorRandom`.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:wallpaperSelector";
pub const GLASS_NAMESPACE: &str = "hyprlithic-wallpaper-selector";
pub const LAYER_OVERLAY: u32 = 3;
pub const DEFAULT_COLUMNS: usize = 4;
pub const DEFAULT_PAGE_SIZE: usize = 16;
pub const PREVIEW_ASPECT_RATIO: f32 = 4.0 / 3.0;

/// Active view inside the wallpaper selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WallpaperSource {
    Local,
    Online,
    Wallhaven,
    ColorSchemes,
    Presets,
}

impl WallpaperSource {
    pub const ALL: [Self; 5] = [
        Self::Local,
        Self::Online,
        Self::Wallhaven,
        Self::ColorSchemes,
        Self::Presets,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Online => "online",
            Self::Wallhaven => "wallhaven",
            Self::ColorSchemes => "colorschemes",
            Self::Presets => "presets",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Online => "Online",
            Self::Wallhaven => "Wallhaven",
            Self::ColorSchemes => "Schemes",
            Self::Presets => "Presets",
        }
    }
}

/// Target surface to apply a selected wallpaper to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WallpaperTarget {
    Wallpaper,
    LockWall,
}

/// Sort order for local wallpaper listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WallpaperSortOrder {
    NameAsc,
    NameDesc,
    Newest,
    Oldest,
}

/// Wallhaven 9-color filter group mirroring `WallpaperSelectorContent.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallhavenColorGroup {
    pub hex: &'static str,
    pub name: &'static str,
    pub query: &'static str,
}

pub const WALLHAVEN_COLOR_GROUPS: [WallhavenColorGroup; 9] = [
    WallhavenColorGroup { hex: "cc0000", name: "Red", query: "660000,990000,cc0000,cc3333" },
    WallhavenColorGroup { hex: "ff6600", name: "Orange", query: "ffcc33,ff9900,ff6600" },
    WallhavenColorGroup { hex: "cccc33", name: "Yellow", query: "666600,999900,cccc33,ffff00" },
    WallhavenColorGroup { hex: "669900", name: "Green", query: "77cc33,669900,336600" },
    WallhavenColorGroup { hex: "66cccc", name: "Cyan", query: "66cccc,0099cc" },
    WallhavenColorGroup { hex: "0066cc", name: "Blue", query: "0066cc,0099cc,333399" },
    WallhavenColorGroup { hex: "663399", name: "Purple", query: "ea4c88,993399,663399,333399" },
    WallhavenColorGroup { hex: "996633", name: "Brown", query: "cc6633,996633,663300" },
    WallhavenColorGroup { hex: "999999", name: "Grayscale", query: "000000,999999,cccccc,ffffff,424153" },
];

/// Quick directory sidebar shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickDir {
    pub icon: String,
    pub name: String,
    pub path: String,
}

/// Local or online wallpaper item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub thumbnail_path: Option<String>,
    pub resolution: String,
    pub modified_epoch_secs: u64,
    pub is_dir: bool,
}

/// Color scheme picker entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorSchemeItem {
    pub id: String,
    pub name: String,
    pub palette_hex: Vec<String>,
    pub is_dark: bool,
}

/// Theme/desktop preset gallery entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetItem {
    pub id: String,
    pub name: String,
    pub author: String,
    pub thumbnail_path: Option<String>,
}

/// Computed layout descriptor for a single grid cell.
#[derive(Debug, Clone, PartialEq)]
pub struct WallpaperCellLayout {
    pub global_index: usize,
    pub id: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub selected: bool,
    pub is_dir: bool,
}

/// Full layout descriptor emitted for rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct WallpaperSelectorLayout {
    pub source: WallpaperSource,
    pub current_dir: String,
    pub filter_text: String,
    pub dark_mode: bool,
    pub target: WallpaperTarget,
    pub page: usize,
    pub total_pages: usize,
    pub total_items: usize,
    pub cells: Vec<WallpaperCellLayout>,
}

/// Typed actions emitted by the wallpaper selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WallpaperSelectorAction {
    Close,
    SetWallpaper { path: String, dark_mode: bool, target: WallpaperTarget },
    SetDirectory { path: String },
    SearchWallhaven { query: String, resolution: String, color_group: String, page: usize },
    ApplyColorScheme { id: String, dark_mode: bool },
    ApplyPreset { id: String },
    SetDarkMode { dark_mode: bool },
    OpenFallbackPicker { dark_mode: bool },
}

/// Wallpaper selector state machine.
#[derive(Debug, Clone)]
pub struct WallpaperSelectorState {
    pub open: bool,
    pub source: WallpaperSource,
    pub target: WallpaperTarget,
    pub dark_mode: bool,
    pub use_system_file_dialog: bool,
    pub columns: usize,
    pub page_size: usize,
    pub page: usize,
    pub selected_index: usize,
    pub filter_text: String,
    pub sort_order: WallpaperSortOrder,
    pub show_controls: bool,
    pub current_dir: String,
    pub back_stack: Vec<String>,
    pub forward_stack: Vec<String>,
    pub quick_dirs: Vec<QuickDir>,
    pub local_items: Vec<WallpaperItem>,
    pub online_items: Vec<WallpaperItem>,
    pub wallhaven_items: Vec<WallpaperItem>,
    pub wallhaven_query: String,
    pub wallhaven_resolution: String,
    pub wallhaven_color_group: String,
    pub color_schemes: Vec<ColorSchemeItem>,
    pub active_color_scheme: String,
    pub presets: Vec<PresetItem>,
    pub rng_state: u64,
}

impl Default for WallpaperSelectorState {
    fn default() -> Self {
        Self {
            open: false,
            source: WallpaperSource::Local,
            target: WallpaperTarget::Wallpaper,
            dark_mode: true,
            use_system_file_dialog: false,
            columns: DEFAULT_COLUMNS,
            page_size: DEFAULT_PAGE_SIZE,
            page: 0,
            selected_index: 0,
            filter_text: String::new(),
            sort_order: WallpaperSortOrder::NameAsc,
            show_controls: false,
            current_dir: "/home/user/Pictures/Wallpapers".to_string(),
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            quick_dirs: Vec::new(),
            local_items: Vec::new(),
            online_items: Vec::new(),
            wallhaven_items: Vec::new(),
            wallhaven_query: String::new(),
            wallhaven_resolution: "1080p".to_string(),
            wallhaven_color_group: String::new(),
            color_schemes: Vec::new(),
            active_color_scheme: String::new(),
            presets: Vec::new(),
            rng_state: 0x5EED_CAFE_BABE_1234,
        }
    }
}

impl WallpaperSelectorState {
    /// `wallpaperSelectorToggle`.
    pub fn toggle(&mut self) -> Option<WallpaperSelectorAction> {
        if self.use_system_file_dialog {
            return Some(WallpaperSelectorAction::OpenFallbackPicker {
                dark_mode: self.dark_mode,
            });
        }
        self.open = !self.open;
        None
    }

    pub fn close(&mut self) -> WallpaperSelectorAction {
        self.open = false;
        self.target = WallpaperTarget::Wallpaper;
        WallpaperSelectorAction::Close
    }

    pub fn set_source(&mut self, source: WallpaperSource) {
        if self.source != source {
            self.source = source;
            self.page = 0;
            self.selected_index = 0;
        }
    }

    pub fn set_filter(&mut self, text: &str) {
        self.filter_text = text.to_string();
        self.page = 0;
        self.selected_index = 0;
    }

    pub fn set_sort_order(&mut self, order: WallpaperSortOrder) {
        self.sort_order = order;
        self.page = 0;
        self.selected_index = 0;
    }

    pub fn toggle_dark_mode(&mut self) -> WallpaperSelectorAction {
        self.dark_mode = !self.dark_mode;
        WallpaperSelectorAction::SetDarkMode {
            dark_mode: self.dark_mode,
        }
    }

    /// Navigate to a directory, recording history.
    pub fn navigate_to(&mut self, path: &str) -> WallpaperSelectorAction {
        let normalized = path.trim_end_matches('/');
        let target = if normalized.is_empty() { "/" } else { normalized };
        if self.current_dir != target {
            self.back_stack.push(self.current_dir.clone());
            self.forward_stack.clear();
            self.current_dir = target.to_string();
            self.page = 0;
            self.selected_index = 0;
        }
        WallpaperSelectorAction::SetDirectory {
            path: self.current_dir.clone(),
        }
    }

    pub fn navigate_up(&mut self) -> Option<WallpaperSelectorAction> {
        let trimmed = self.current_dir.trim_end_matches('/');
        let parent = match trimmed.rfind('/') {
            Some(0) => "/",
            Some(idx) => &trimmed[..idx],
            None => return None,
        };
        let parent = parent.to_string();
        if parent == self.current_dir {
            return None;
        }
        Some(self.navigate_to(&parent))
    }

    pub fn navigate_back(&mut self) -> Option<WallpaperSelectorAction> {
        let prev = self.back_stack.pop()?;
        self.forward_stack.push(self.current_dir.clone());
        self.current_dir = prev;
        self.page = 0;
        self.selected_index = 0;
        Some(WallpaperSelectorAction::SetDirectory {
            path: self.current_dir.clone(),
        })
    }

    pub fn navigate_forward(&mut self) -> Option<WallpaperSelectorAction> {
        let next = self.forward_stack.pop()?;
        self.back_stack.push(self.current_dir.clone());
        self.current_dir = next;
        self.page = 0;
        self.selected_index = 0;
        Some(WallpaperSelectorAction::SetDirectory {
            path: self.current_dir.clone(),
        })
    }

    /// Filter and sort local wallpaper items (directories always come first).
    pub fn filtered_local_items(&self) -> Vec<&WallpaperItem> {
        let needle = self.filter_text.to_lowercase();
        let mut items: Vec<&WallpaperItem> = self
            .local_items
            .iter()
            .filter(|item| needle.is_empty() || item.name.to_lowercase().contains(&needle))
            .collect();
        items.sort_by(|a, b| match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => match self.sort_order {
                WallpaperSortOrder::NameAsc => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                WallpaperSortOrder::NameDesc => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
                WallpaperSortOrder::Newest => b.modified_epoch_secs.cmp(&a.modified_epoch_secs),
                WallpaperSortOrder::Oldest => a.modified_epoch_secs.cmp(&b.modified_epoch_secs),
            },
        });
        items
    }

    /// Total items visible in the active source tab after filtering.
    pub fn active_item_count(&self) -> usize {
        let needle = self.filter_text.to_lowercase();
        match self.source {
            WallpaperSource::Local => self.filtered_local_items().len(),
            WallpaperSource::Online => self
                .online_items
                .iter()
                .filter(|i| needle.is_empty() || i.name.to_lowercase().contains(&needle))
                .count(),
            WallpaperSource::Wallhaven => self.wallhaven_items.len(),
            WallpaperSource::ColorSchemes => self
                .color_schemes
                .iter()
                .filter(|s| needle.is_empty() || s.name.to_lowercase().contains(&needle))
                .count(),
            WallpaperSource::Presets => self
                .presets
                .iter()
                .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle))
                .count(),
        }
    }

    pub fn total_pages(&self) -> usize {
        let count = self.active_item_count();
        let ps = self.page_size.max(1);
        count.div_ceil(ps).max(1)
    }

    pub fn set_page(&mut self, page: usize) {
        let max_page = self.total_pages().saturating_sub(1);
        self.page = page.min(max_page);
        let start = self.page * self.page_size.max(1);
        self.selected_index = start;
    }

    pub fn next_page(&mut self) {
        self.set_page(self.page.saturating_add(1));
    }

    pub fn prev_page(&mut self) {
        self.set_page(self.page.saturating_sub(1));
    }

    /// Move keyboard selection by `delta` cells (`±1` or `±columns`), syncing current page.
    pub fn move_selection(&mut self, delta: i32) {
        let count = self.active_item_count();
        if count == 0 {
            self.selected_index = 0;
            self.page = 0;
            return;
        }
        let next = (self.selected_index as i32 + delta).clamp(0, count as i32 - 1) as usize;
        self.selected_index = next;
        self.page = next / self.page_size.max(1);
    }

    /// Activate the currently selected item.
    pub fn activate_current(&mut self) -> Option<WallpaperSelectorAction> {
        let needle = self.filter_text.to_lowercase();
        match self.source {
            WallpaperSource::Local => {
                let items = self.filtered_local_items();
                let item = (*items.get(self.selected_index)?).clone();
                if item.is_dir {
                    Some(self.navigate_to(&item.path))
                } else {
                    let target = self.target;
                    if target == WallpaperTarget::LockWall {
                        self.target = WallpaperTarget::Wallpaper;
                        self.open = false;
                    }
                    Some(WallpaperSelectorAction::SetWallpaper {
                        path: item.path,
                        dark_mode: self.dark_mode,
                        target,
                    })
                }
            }
            WallpaperSource::Online => {
                let item = self
                    .online_items
                    .iter()
                    .filter(|i| needle.is_empty() || i.name.to_lowercase().contains(&needle))
                    .nth(self.selected_index)?;
                Some(WallpaperSelectorAction::SetWallpaper {
                    path: item.path.clone(),
                    dark_mode: self.dark_mode,
                    target: self.target,
                })
            }
            WallpaperSource::Wallhaven => {
                let item = self.wallhaven_items.get(self.selected_index)?;
                Some(WallpaperSelectorAction::SetWallpaper {
                    path: item.path.clone(),
                    dark_mode: self.dark_mode,
                    target: self.target,
                })
            }
            WallpaperSource::ColorSchemes => {
                let scheme = self
                    .color_schemes
                    .iter()
                    .filter(|s| needle.is_empty() || s.name.to_lowercase().contains(&needle))
                    .nth(self.selected_index)?;
                self.active_color_scheme = scheme.id.clone();
                Some(WallpaperSelectorAction::ApplyColorScheme {
                    id: scheme.id.clone(),
                    dark_mode: self.dark_mode,
                })
            }
            WallpaperSource::Presets => {
                let preset = self
                    .presets
                    .iter()
                    .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle))
                    .nth(self.selected_index)?;
                Some(WallpaperSelectorAction::ApplyPreset {
                    id: preset.id.clone(),
                })
            }
        }
    }

    /// `wallpaperSelectorRandom`: pick a random non-directory wallpaper from `local_items`.
    pub fn select_random(&mut self) -> Option<WallpaperSelectorAction> {
        let candidates: Vec<&WallpaperItem> =
            self.local_items.iter().filter(|i| !i.is_dir).collect();
        if candidates.is_empty() {
            return None;
        }
        // Xorshift64* deterministic PRNG (zero external deps).
        let mut x = self.rng_state;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let idx = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % candidates.len();
        Some(WallpaperSelectorAction::SetWallpaper {
            path: candidates[idx].path.clone(),
            dark_mode: self.dark_mode,
            target: WallpaperTarget::Wallpaper,
        })
    }

    /// Build a Wallhaven search action for the current query/filters.
    pub fn trigger_wallhaven_search(&mut self, query: &str, page: usize) -> WallpaperSelectorAction {
        self.source = WallpaperSource::Wallhaven;
        self.wallhaven_query = query.to_string();
        self.page = page;
        WallpaperSelectorAction::SearchWallhaven {
            query: self.wallhaven_query.clone(),
            resolution: self.wallhaven_resolution.clone(),
            color_group: self.wallhaven_color_group.clone(),
            page,
        }
    }

    /// Toggle a Wallhaven color filter group by hex (`"cc0000"`, etc.).
    pub fn select_wallhaven_color(&mut self, hex: &str) -> WallpaperSelectorAction {
        if let Some(group) = WALLHAVEN_COLOR_GROUPS.iter().find(|g| g.hex == hex) {
            if self.wallhaven_color_group == group.query {
                self.wallhaven_color_group.clear();
            } else {
                self.wallhaven_color_group = group.query.to_string();
            }
        }
        let q = self.wallhaven_query.clone();
        self.trigger_wallhaven_search(&q, 0)
    }

    /// Build the paginated grid layout descriptor.
    pub fn build_layout(&self, grid_width: f32) -> WallpaperSelectorLayout {
        let cols = self.columns.max(1);
        let ps = self.page_size.max(1);
        let cell_gap = 10.0;
        let cell_w = ((grid_width - cell_gap * (cols.saturating_sub(1) as f32)) / cols as f32)
            .max(40.0);
        let cell_h = cell_w / PREVIEW_ASPECT_RATIO;
        let start = self.page * ps;
        let needle = self.filter_text.to_lowercase();

        let entries: Vec<(String, String, bool)> = match self.source {
            WallpaperSource::Local => self
                .filtered_local_items()
                .into_iter()
                .map(|i| (i.id.clone(), i.name.clone(), i.is_dir))
                .collect(),
            WallpaperSource::Online => self
                .online_items
                .iter()
                .filter(|i| needle.is_empty() || i.name.to_lowercase().contains(&needle))
                .map(|i| (i.id.clone(), i.name.clone(), false))
                .collect(),
            WallpaperSource::Wallhaven => self
                .wallhaven_items
                .iter()
                .map(|i| (i.id.clone(), i.name.clone(), false))
                .collect(),
            WallpaperSource::ColorSchemes => self
                .color_schemes
                .iter()
                .filter(|s| needle.is_empty() || s.name.to_lowercase().contains(&needle))
                .map(|s| (s.id.clone(), s.name.clone(), false))
                .collect(),
            WallpaperSource::Presets => self
                .presets
                .iter()
                .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle))
                .map(|p| (p.id.clone(), p.name.clone(), false))
                .collect(),
        };

        let total_items = entries.len();
        let total_pages = total_items.div_ceil(ps).max(1);
        let cells = entries
            .into_iter()
            .enumerate()
            .skip(start)
            .take(ps)
            .enumerate()
            .map(|(slot, (global_index, (id, label, is_dir)))| {
                let r = slot / cols;
                let c = slot % cols;
                WallpaperCellLayout {
                    global_index,
                    id,
                    label,
                    x: c as f32 * (cell_w + cell_gap),
                    y: r as f32 * (cell_h + cell_gap),
                    w: cell_w,
                    h: cell_h,
                    selected: global_index == self.selected_index,
                    is_dir,
                }
            })
            .collect();

        WallpaperSelectorLayout {
            source: self.source,
            current_dir: self.current_dir.clone(),
            filter_text: self.filter_text.clone(),
            dark_mode: self.dark_mode,
            target: self.target,
            page: self.page.min(total_pages - 1),
            total_pages,
            total_items,
            cells,
        }
    }
}
