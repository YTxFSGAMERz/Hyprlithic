//! `quickshell:desktopMenu` — Right-click desktop context menu & submenu state machine.
//!
//! Mirrors `modules/ii/desktopMenu/DesktopMenu.qml`:
//! - Layer-shell namespace `quickshell:desktopMenu`, `WlrLayer::Overlay`.
//! - Card width `278px`, submenu width `284px`, viewport margin `8px`.
//! - Full entry set matching QML (New Folder, Files, Terminal, DropShelf w/ count badge,
//!   Widgets submenu, Theme toggle, Screenshot, Settings, Lock Screen, Power Menu).
//! - Automatic bounds clamping & submenu flip-left on right screen edge.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:desktopMenu";
pub const GLASS_NAMESPACE: &str = "hyprlithic-desktop-menu";
pub const MENU_WIDTH: f32 = 278.0;
pub const SUBMENU_WIDTH: f32 = 284.0;
pub const VIEWPORT_MARGIN: f32 = 8.0;
pub const SUBMENU_GAP: f32 = 6.0;
pub const ROW_HEIGHT: f32 = 34.0;
pub const DIVIDER_HEIGHT: f32 = 7.0;
pub const MENU_PADDING: f32 = 6.0;

/// Kind of entry in the desktop context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopMenuItemKind {
    NewFolder,
    OpenFiles,
    OpenTerminal,
    OpenDropShelf,
    WidgetsSubmenu,
    ToggleTheme,
    TakeScreenshot,
    OpenSettings,
    LockScreen,
    PowerMenu,
    WallpaperSelector,
    DisplaySettings,
}

/// Entry or divider rendered in the context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopMenuEntry {
    Divider,
    Item {
        kind: DesktopMenuItemKind,
        icon: &'static str,
        label: String,
        shortcut: &'static str,
        badge_count: Option<usize>,
        has_submenu: bool,
    },
}

/// Submenu widget toggle item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetSubmenuItem {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub enabled: bool,
}

/// Computed card & submenu layout descriptor clamped to viewport bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopMenuLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub entries: Vec<DesktopMenuEntry>,
    pub submenu_rect: Option<(f32, f32, f32, f32)>,
}

/// Typed actions emitted by the desktop menu.
#[derive(Debug, Clone, PartialEq)]
pub enum DesktopMenuAction {
    Close,
    CreateNewFolder,
    OpenFiles,
    OpenTerminal,
    OpenDropShelf { x: f32, y: f32 },
    ToggleWidget { id: String },
    ToggleTheme { target_dark_mode: bool },
    TakeScreenshot,
    OpenSettings,
    OpenWallpaperSelector,
    OpenDisplaySettings,
    LockScreen,
    OpenPowerMenu,
}

/// Right-click desktop context menu state machine.
#[derive(Debug, Clone)]
pub struct DesktopMenuState {
    pub open: bool,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub dark_mode: bool,
    pub dropshelf_count: usize,
    pub submenu_open: bool,
    pub submenu_anchor_y: f32,
    pub widgets: Vec<WidgetSubmenuItem>,
}

impl Default for DesktopMenuState {
    fn default() -> Self {
        Self {
            open: false,
            anchor_x: 0.0,
            anchor_y: 0.0,
            dark_mode: true,
            dropshelf_count: 0,
            submenu_open: false,
            submenu_anchor_y: 0.0,
            widgets: vec![
                WidgetSubmenuItem {
                    id: "clock".into(),
                    label: "Clock Widget".into(),
                    icon: "schedule".into(),
                    enabled: true,
                },
                WidgetSubmenuItem {
                    id: "weather".into(),
                    label: "Weather Widget".into(),
                    icon: "cloud".into(),
                    enabled: false,
                },
                WidgetSubmenuItem {
                    id: "visualizer".into(),
                    label: "Audio Visualizer".into(),
                    icon: "graphic_eq".into(),
                    enabled: false,
                },
            ],
        }
    }
}

impl DesktopMenuState {
    pub fn open_at(&mut self, x: f32, y: f32) {
        self.anchor_x = x;
        self.anchor_y = y;
        self.open = true;
        self.submenu_open = false;
    }

    pub fn open_centered(&mut self, screen_w: f32, screen_h: f32) {
        self.open_at(screen_w * 0.5, screen_h * 0.5);
    }

    pub fn toggle_centered(&mut self, screen_w: f32, screen_h: f32) {
        if self.open {
            self.close();
        } else {
            self.open_centered(screen_w, screen_h);
        }
    }

    pub fn close(&mut self) -> DesktopMenuAction {
        self.open = false;
        self.submenu_open = false;
        DesktopMenuAction::Close
    }

    pub fn entries(&self) -> Vec<DesktopMenuEntry> {
        vec![
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::NewFolder,
                icon: "create_new_folder",
                label: "New Folder".into(),
                shortcut: "",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::OpenFiles,
                icon: "folder_open",
                label: "Open Desktop in Files".into(),
                shortcut: "",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::OpenTerminal,
                icon: "terminal",
                label: "Open Terminal".into(),
                shortcut: "Super+Enter",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::OpenDropShelf,
                icon: "stacks",
                label: "DropShelf".into(),
                shortcut: "",
                badge_count: (self.dropshelf_count > 0).then_some(self.dropshelf_count),
                has_submenu: false,
            },
            DesktopMenuEntry::Divider,
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::WallpaperSelector,
                icon: "wallpaper",
                label: "Change Wallpaper...".into(),
                shortcut: "",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::WidgetsSubmenu,
                icon: "widgets",
                label: "Widgets".into(),
                shortcut: "",
                badge_count: None,
                has_submenu: true,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::ToggleTheme,
                icon: if self.dark_mode { "light_mode" } else { "dark_mode" },
                label: if self.dark_mode {
                    "Switch to Light Mode".into()
                } else {
                    "Switch to Dark Mode".into()
                },
                shortcut: "",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Divider,
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::TakeScreenshot,
                icon: "screenshot_region",
                label: "Take Screenshot".into(),
                shortcut: "Super+Shift+S",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::DisplaySettings,
                icon: "monitor",
                label: "Display Settings...".into(),
                shortcut: "",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::OpenSettings,
                icon: "settings",
                label: "Settings...".into(),
                shortcut: "Super+Esc",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Divider,
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::LockScreen,
                icon: "lock",
                label: "Lock Screen".into(),
                shortcut: "",
                badge_count: None,
                has_submenu: false,
            },
            DesktopMenuEntry::Item {
                kind: DesktopMenuItemKind::PowerMenu,
                icon: "power_settings_new",
                label: "Power Menu...".into(),
                shortcut: "Ctrl+Alt+Del",
                badge_count: None,
                has_submenu: false,
            },
        ]
    }

    pub fn menu_height(&self) -> f32 {
        let entries = self.entries();
        let rows_h: f32 = entries
            .iter()
            .map(|e| match e {
                DesktopMenuEntry::Divider => DIVIDER_HEIGHT,
                DesktopMenuEntry::Item { .. } => ROW_HEIGHT,
            })
            .sum();
        let spacing_h = entries.len().saturating_sub(1) as f32 * 2.0;
        rows_h + spacing_h + MENU_PADDING * 2.0
    }

    pub fn submenu_height(&self) -> f32 {
        self.widgets.len() as f32 * ROW_HEIGHT
            + self.widgets.len().saturating_sub(1) as f32 * 2.0
            + MENU_PADDING * 2.0
    }

    pub fn toggle_submenu(&mut self, anchor_y: f32) {
        self.submenu_anchor_y = anchor_y;
        self.submenu_open = !self.submenu_open;
    }

    pub fn activate(&mut self, kind: DesktopMenuItemKind) -> Option<DesktopMenuAction> {
        if kind == DesktopMenuItemKind::WidgetsSubmenu {
            self.submenu_open = !self.submenu_open;
            return None;
        }
        let x = self.anchor_x;
        let y = self.anchor_y;
        let target_dark = !self.dark_mode;
        self.close();
        let action = match kind {
            DesktopMenuItemKind::NewFolder => DesktopMenuAction::CreateNewFolder,
            DesktopMenuItemKind::OpenFiles => DesktopMenuAction::OpenFiles,
            DesktopMenuItemKind::OpenTerminal => DesktopMenuAction::OpenTerminal,
            DesktopMenuItemKind::OpenDropShelf => DesktopMenuAction::OpenDropShelf { x, y },
            DesktopMenuItemKind::WallpaperSelector => DesktopMenuAction::OpenWallpaperSelector,
            DesktopMenuItemKind::ToggleTheme => {
                self.dark_mode = target_dark;
                DesktopMenuAction::ToggleTheme {
                    target_dark_mode: target_dark,
                }
            }
            DesktopMenuItemKind::TakeScreenshot => DesktopMenuAction::TakeScreenshot,
            DesktopMenuItemKind::DisplaySettings => DesktopMenuAction::OpenDisplaySettings,
            DesktopMenuItemKind::OpenSettings => DesktopMenuAction::OpenSettings,
            DesktopMenuItemKind::LockScreen => DesktopMenuAction::LockScreen,
            DesktopMenuItemKind::PowerMenu => DesktopMenuAction::OpenPowerMenu,
            DesktopMenuItemKind::WidgetsSubmenu => unreachable!(),
        };
        Some(action)
    }

    pub fn toggle_widget(&mut self, id: &str) -> Option<DesktopMenuAction> {
        let w = self.widgets.iter_mut().find(|w| w.id == id)?;
        w.enabled = !w.enabled;
        Some(DesktopMenuAction::ToggleWidget { id: w.id.clone() })
    }

    /// Compute clamped menu card and submenu coordinates inside `screen_w x screen_h`.
    pub fn build_layout(&self, screen_w: f32, screen_h: f32) -> DesktopMenuLayout {
        let height = self.menu_height();
        let max_x = (screen_w - MENU_WIDTH - VIEWPORT_MARGIN).max(VIEWPORT_MARGIN);
        let max_y = (screen_h - height - VIEWPORT_MARGIN).max(VIEWPORT_MARGIN);
        let x = self.anchor_x.clamp(VIEWPORT_MARGIN, max_x);
        let y = self.anchor_y.clamp(VIEWPORT_MARGIN, max_y);

        let submenu_rect = if self.submenu_open {
            let sub_h = self.submenu_height();
            let sx = if x + MENU_WIDTH + SUBMENU_GAP + SUBMENU_WIDTH > screen_w {
                (x - SUBMENU_WIDTH - SUBMENU_GAP).max(VIEWPORT_MARGIN)
            } else {
                x + MENU_WIDTH + SUBMENU_GAP
            };
            let max_sy = (screen_h - sub_h - VIEWPORT_MARGIN).max(VIEWPORT_MARGIN);
            let sy = self.submenu_anchor_y.clamp(VIEWPORT_MARGIN, max_sy);
            Some((sx, sy, SUBMENU_WIDTH, sub_h))
        } else {
            None
        };

        DesktopMenuLayout {
            x,
            y,
            width: MENU_WIDTH,
            height,
            entries: self.entries(),
            submenu_rect,
        }
    }
}
