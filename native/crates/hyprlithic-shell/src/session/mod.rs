//! `quickshell:session` — full-screen glass session/power overlay with 4x2 grid navigation.
//!
//! Mirrors `modules/ii/sessionScreen/SessionScreen.qml`:
//! - Layer-shell namespace `quickshell:session`, `WlrLayer::Overlay`, keyboard focus `Exclusive`.
//! - Grid: 4 columns × 2 rows, `120x120` buttons, `spacing: 15`, radius `30` idle / `60` focused.
//! - Row 1: `Lock`, `Sleep`, `Logout`, `Task Manager`.
//! - Row 2: `Hibernate`, `Shutdown`, `Reboot`, `Reboot to firmware settings`.
//! - Warning pills for active downloads and running package managers.
//! - Safe argv specs (no shell string interpolation).

pub mod adapter;

pub const NAMESPACE: &str = "quickshell:session";
pub const GLASS_NAMESPACE: &str = "hyprlithic-session";
pub const LAYER_OVERLAY: u32 = 3;
pub const GRID_COLS: usize = 4;
pub const GRID_ROWS: usize = 2;
pub const BUTTON_SIZE_PX: i32 = 120;
pub const BUTTON_GAP_PX: i32 = 15;
pub const BUTTON_RADIUS_IDLE: f32 = 30.0;
pub const BUTTON_RADIUS_FOCUSED: f32 = 60.0;
pub const BUTTON_ICON_SIZE_PX: i32 = 45;

/// All 8 session screen actions in exact 4×2 grid order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionAction {
    Lock,
    Sleep,
    Logout,
    TaskManager,
    Hibernate,
    Shutdown,
    Reboot,
    RebootFirmware,
}

impl SessionAction {
    pub const GRID: [Self; 8] = [
        Self::Lock,
        Self::Sleep,
        Self::Logout,
        Self::TaskManager,
        Self::Hibernate,
        Self::Shutdown,
        Self::Reboot,
        Self::RebootFirmware,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Lock => "Lock",
            Self::Sleep => "Sleep",
            Self::Logout => "Logout",
            Self::TaskManager => "Task Manager",
            Self::Hibernate => "Hibernate",
            Self::Shutdown => "Shutdown",
            Self::Reboot => "Reboot",
            Self::RebootFirmware => "Firmware",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::Sleep => "dark_mode",
            Self::Logout => "logout",
            Self::TaskManager => "browse_activity",
            Self::Hibernate => "downloading",
            Self::Shutdown => "power_settings_new",
            Self::Reboot => "restart_alt",
            Self::RebootFirmware => "settings_applications",
        }
    }

    /// True for destructive actions that close all client windows first.
    pub const fn kills_clients_first(self) -> bool {
        matches!(
            self,
            Self::Logout | Self::Shutdown | Self::Reboot | Self::RebootFirmware
        )
    }

    /// Primary & fallback argv command pairs executed without a shell.
    pub fn command_candidates(self, task_manager_argv: &[String]) -> Vec<Vec<String>> {
        let s = |xs: &[&str]| xs.iter().map(|v| (*v).to_string()).collect::<Vec<_>>();
        match self {
            Self::Lock => Vec::new(), // handled internally by LockScreen
            Self::Sleep => vec![s(&["systemctl", "suspend"]), s(&["loginctl", "suspend"])],
            Self::Logout => vec![s(&["pkill", "-i", "Hyprland"])],
            Self::TaskManager => {
                if task_manager_argv.is_empty() {
                    vec![s(&["missioncenter"]), s(&["btop"])]
                } else {
                    vec![task_manager_argv.to_vec()]
                }
            }
            Self::Hibernate => vec![s(&["systemctl", "hibernate"]), s(&["loginctl", "hibernate"])],
            Self::Shutdown => vec![s(&["systemctl", "poweroff"]), s(&["loginctl", "poweroff"])],
            Self::Reboot => vec![s(&["reboot"]), s(&["loginctl", "reboot"])],
            Self::RebootFirmware => vec![
                s(&["systemctl", "reboot", "--firmware-setup"]),
                s(&["loginctl", "reboot", "--firmware-setup"]),
            ],
        }
    }
}

/// Keyboard direction/action events handled by `SessionScreen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKey {
    Left,
    Right,
    Up,
    Down,
    Activate,
    Cancel,
}

/// Outcome of a key/pointer event on the session overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEventResult {
    None,
    FocusChanged(usize),
    Invoke(SessionAction),
    Close,
}

/// Active warnings displayed below the action grid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionWarnings {
    pub download_running: bool,
    pub package_manager_running: bool,
}

impl SessionWarnings {
    pub fn messages(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.package_manager_running {
            out.push("Package manager operation in progress");
        }
        if self.download_running {
            out.push("Active download detected");
        }
        out
    }
}

/// Computed button rect inside the centered 4×2 grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionButtonLayout {
    pub index: usize,
    pub action: SessionAction,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub focused: bool,
    pub pressed: bool,
}

/// Session screen state machine.
#[derive(Debug, Clone)]
pub struct SessionState {
    pub open: bool,
    pub focused_index: usize,
    pub hovered_index: Option<usize>,
    pub pressed_index: Option<usize>,
    pub warnings: SessionWarnings,
    pub dynamic_island_enabled: bool,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            open: false,
            focused_index: 0,
            hovered_index: None,
            pressed_index: None,
            warnings: SessionWarnings::default(),
            dynamic_island_enabled: false,
        }
    }
}

impl SessionState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_overlay(&mut self, warnings: SessionWarnings) {
        self.open = true;
        self.focused_index = 0;
        self.hovered_index = None;
        self.pressed_index = None;
        self.warnings = warnings;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hovered_index = None;
        self.pressed_index = None;
    }

    pub fn toggle(&mut self, warnings: SessionWarnings) {
        if self.open {
            self.close();
        } else {
            self.open_overlay(warnings);
        }
    }

    /// Auto-closes when the screen locks.
    pub fn on_screen_locked(&mut self, locked: bool) {
        if locked && self.open {
            self.close();
        }
    }

    pub fn focused_action(&self) -> SessionAction {
        SessionAction::GRID[self.focused_index.min(SessionAction::GRID.len() - 1)]
    }

    /// Arrow-key navigation across the 4×2 grid without edge wrapping.
    pub fn handle_key(&mut self, key: SessionKey) -> SessionEventResult {
        if !self.open {
            return SessionEventResult::None;
        }
        let col = self.focused_index % GRID_COLS;
        let row = self.focused_index / GRID_COLS;
        match key {
            SessionKey::Left => {
                if col > 0 {
                    self.focused_index -= 1;
                    SessionEventResult::FocusChanged(self.focused_index)
                } else {
                    SessionEventResult::None
                }
            }
            SessionKey::Right => {
                if col + 1 < GRID_COLS {
                    self.focused_index += 1;
                    SessionEventResult::FocusChanged(self.focused_index)
                } else {
                    SessionEventResult::None
                }
            }
            SessionKey::Up => {
                if row > 0 {
                    self.focused_index -= GRID_COLS;
                    SessionEventResult::FocusChanged(self.focused_index)
                } else {
                    SessionEventResult::None
                }
            }
            SessionKey::Down => {
                if row + 1 < GRID_ROWS {
                    self.focused_index += GRID_COLS;
                    SessionEventResult::FocusChanged(self.focused_index)
                } else {
                    SessionEventResult::None
                }
            }
            SessionKey::Activate => {
                let act = self.focused_action();
                self.close();
                SessionEventResult::Invoke(act)
            }
            SessionKey::Cancel => {
                self.close();
                SessionEventResult::Close
            }
        }
    }

    /// Computes backdrop opacity (`darkmode ? 0.95 : 0.88`, matching `transparentize(bg, 0.05|0.12)`).
    pub const fn backdrop_alpha(dark_mode: bool) -> f32 {
        if dark_mode { 0.95 } else { 0.88 }
    }

    /// Computes centered 4×2 button layout rectangles for a screen of `screen_w x screen_h`.
    pub fn layout_buttons(&self, screen_w: f32, screen_h: f32) -> [SessionButtonLayout; 8] {
        let size = BUTTON_SIZE_PX as f32;
        let gap = BUTTON_GAP_PX as f32;
        let grid_w = (GRID_COLS as f32) * size + ((GRID_COLS - 1) as f32) * gap;
        let grid_h = (GRID_ROWS as f32) * size + ((GRID_ROWS - 1) as f32) * gap;
        let origin_x = (screen_w - grid_w) * 0.5;
        let origin_y = (screen_h - grid_h) * 0.5;

        let mut i = 0;
        SessionAction::GRID.map(|action| {
            let idx = i;
            i += 1;
            let col = (idx % GRID_COLS) as f32;
            let row = (idx / GRID_COLS) as f32;
            let focused = idx == self.focused_index || self.hovered_index == Some(idx);
            let pressed = self.pressed_index == Some(idx);
            SessionButtonLayout {
                index: idx,
                action,
                x: origin_x + col * (size + gap),
                y: origin_y + row * (size + gap),
                w: size,
                h: size,
                radius: if focused || pressed {
                    BUTTON_RADIUS_FOCUSED
                } else {
                    BUTTON_RADIUS_IDLE
                },
                focused,
                pressed,
            }
        })
    }

    /// Click handler: clicking a button invokes its action; clicking backdrop closes.
    pub fn handle_click(&mut self, screen_w: f32, screen_h: f32, x: f32, y: f32) -> SessionEventResult {
        if !self.open {
            return SessionEventResult::None;
        }
        let buttons = self.layout_buttons(screen_w, screen_h);
        for btn in buttons {
            if x >= btn.x && x <= btn.x + btn.w && y >= btn.y && y <= btn.y + btn.h {
                self.focused_index = btn.index;
                self.close();
                return SessionEventResult::Invoke(btn.action);
            }
        }
        self.close();
        SessionEventResult::Close
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_keyboard_navigation_and_edges() {
        let mut st = SessionState::new();
        st.open_overlay(SessionWarnings::default());
        assert_eq!(st.focused_action(), SessionAction::Lock);
        assert_eq!(st.handle_key(SessionKey::Left), SessionEventResult::None);
        assert_eq!(st.handle_key(SessionKey::Up), SessionEventResult::None);
        assert_eq!(st.handle_key(SessionKey::Right), SessionEventResult::FocusChanged(1));
        assert_eq!(st.focused_action(), SessionAction::Sleep);
        assert_eq!(st.handle_key(SessionKey::Down), SessionEventResult::FocusChanged(5));
        assert_eq!(st.focused_action(), SessionAction::Shutdown);
        assert_eq!(st.handle_key(SessionKey::Down), SessionEventResult::None);
        assert_eq!(st.handle_key(SessionKey::Right), SessionEventResult::FocusChanged(6));
        assert_eq!(st.handle_key(SessionKey::Right), SessionEventResult::FocusChanged(7));
        assert_eq!(st.handle_key(SessionKey::Right), SessionEventResult::None);
        assert_eq!(
            st.handle_key(SessionKey::Activate),
            SessionEventResult::Invoke(SessionAction::RebootFirmware)
        );
        assert!(!st.open);
    }

    #[test]
    fn layout_click_backdrop_and_warnings() {
        let mut st = SessionState::new();
        st.open_overlay(SessionWarnings {
            download_running: true,
            package_manager_running: true,
        });
        assert_eq!(st.warnings.messages().len(), 2);
        let btns = st.layout_buttons(1920.0, 1080.0);
        assert_eq!(btns[0].radius, BUTTON_RADIUS_FOCUSED);
        assert_eq!(btns[1].radius, BUTTON_RADIUS_IDLE);
        let center_x = btns[2].x + btns[2].w * 0.5;
        let center_y = btns[2].y + btns[2].h * 0.5;
        assert_eq!(
            st.handle_click(1920.0, 1080.0, center_x, center_y),
            SessionEventResult::Invoke(SessionAction::Logout)
        );

        st.open_overlay(SessionWarnings::default());
        assert_eq!(st.handle_click(1920.0, 1080.0, 10.0, 10.0), SessionEventResult::Close);
    }

    #[test]
    fn lock_auto_closes_session() {
        let mut st = SessionState::new();
        st.open_overlay(SessionWarnings::default());
        st.on_screen_locked(true);
        assert!(!st.open);
    }
}
