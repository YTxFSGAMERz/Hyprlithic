//! Quick toggles panel state and M3 Expressive pill/squircle layout descriptors.
//!
//! Mirrors `modules/ii/sidebarRight/quickToggles/` (`AndroidQuickPanel.qml` and
//! `AndroidToggleDelegateChooser.qml`).

/// All quick toggle types supported in the right sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToggleKind {
    Wifi,
    Bluetooth,
    NightLight,
    Dnd,
    IdleInhibitor,
    AirplaneMode,
    PowerProfile,
    Vpn,
    DarkMode,
    GameMode,
    EasyEffects,
}

impl ToggleKind {
    pub const ALL: [Self; 11] = [
        Self::Wifi,
        Self::Bluetooth,
        Self::NightLight,
        Self::Dnd,
        Self::IdleInhibitor,
        Self::AirplaneMode,
        Self::PowerProfile,
        Self::Vpn,
        Self::DarkMode,
        Self::GameMode,
        Self::EasyEffects,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Wifi => "network",
            Self::Bluetooth => "bluetooth",
            Self::NightLight => "nightLight",
            Self::Dnd => "notifications",
            Self::IdleInhibitor => "idleInhibitor",
            Self::AirplaneMode => "airplaneMode",
            Self::PowerProfile => "powerProfile",
            Self::Vpn => "vpn",
            Self::DarkMode => "darkMode",
            Self::GameMode => "gameMode",
            Self::EasyEffects => "easyEffects",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth => "Bluetooth",
            Self::NightLight => "Night Light",
            Self::Dnd => "Do Not Disturb",
            Self::IdleInhibitor => "Stay Awake",
            Self::AirplaneMode => "Airplane",
            Self::PowerProfile => "Power Profile",
            Self::Vpn => "VPN",
            Self::DarkMode => "Dark Mode",
            Self::GameMode => "Game Mode",
            Self::EasyEffects => "EasyEffects",
        }
    }

    pub const fn icon(self, active: bool) -> &'static str {
        match self {
            Self::Wifi => {
                if active {
                    "wifi"
                } else {
                    "wifi_off"
                }
            }
            Self::Bluetooth => {
                if active {
                    "bluetooth"
                } else {
                    "bluetooth_disabled"
                }
            }
            Self::NightLight => "night_sight_auto",
            Self::Dnd => {
                if active {
                    "notifications_paused"
                } else {
                    "notifications"
                }
            }
            Self::IdleInhibitor => "coffee",
            Self::AirplaneMode => {
                if active {
                    "airplanemode_active"
                } else {
                    "airplanemode_inactive"
                }
            }
            Self::PowerProfile => "bolt",
            Self::Vpn => {
                if active {
                    "vpn_lock"
                } else {
                    "vpn_key"
                }
            }
            Self::DarkMode => {
                if active {
                    "dark_mode"
                } else {
                    "light_mode"
                }
            }
            Self::GameMode => "sports_esports",
            Self::EasyEffects => "graphic_eq",
        }
    }

    /// True if secondary/chevron action opens a detail dialog.
    pub const fn has_detail_dialog(self) -> bool {
        matches!(
            self,
            Self::Wifi | Self::Bluetooth | Self::NightLight | Self::Vpn
        )
    }
}

/// System power profile cycled by the Power Profile toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PowerProfileKind {
    PowerSaver,
    #[default]
    Balanced,
    Performance,
}

impl PowerProfileKind {
    pub const fn next(self) -> Self {
        match self {
            Self::PowerSaver => Self::Balanced,
            Self::Balanced => Self::Performance,
            Self::Performance => Self::PowerSaver,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PowerSaver => "Power Saver",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::PowerSaver => "energy_savings_leaf",
            Self::Balanced => "balance",
            Self::Performance => "speed",
        }
    }

    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::PowerSaver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }
}

/// Visual style of the quick toggle panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToggleStyle {
    #[default]
    Android,
    Classic,
}

/// M3 Expressive shape morph for a toggle tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickToggleShape {
    /// Full capsule/pill (`height / 2` radius) — default active state in Android M3E.
    Pill,
    /// Squircle (`16px` rounded rect) — resting/inactive tile or active secondary state.
    Squircle,
    /// Circular button (`size / 2` radius) — compact 1-column Classic toggle.
    Circle,
}

impl QuickToggleShape {
    pub fn corner_radius_for(self, height: f32) -> f32 {
        match self {
            Self::Pill | Self::Circle => height * 0.5,
            Self::Squircle => 16.0_f32.min(height * 0.4),
        }
    }
}

/// A configured toggle slot in the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToggleSlot {
    pub kind: ToggleKind,
    /// Column span (`1` or `2`).
    pub span: u8,
}

impl ToggleSlot {
    pub fn new(kind: ToggleKind, span: u8) -> Self {
        Self {
            kind,
            span: span.clamp(1, 2),
        }
    }
}

/// Render-ready descriptor for a single quick toggle button.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickToggleDescriptor {
    pub kind: ToggleKind,
    pub label: &'static str,
    pub subtitle: String,
    pub icon: &'static str,
    pub active: bool,
    pub available: bool,
    pub expandable: bool,
    pub span: u8,
    pub row: usize,
    pub col_start: usize,
    pub shape: QuickToggleShape,
    pub corner_radius: f32,
}

/// Actions emitted when interacting with quick toggles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickToggleAction {
    SetWifiEnabled(bool),
    SetBluetoothEnabled(bool),
    SetNightLightEnabled(bool),
    SetDndEnabled(bool),
    SetIdleInhibitorEnabled(bool),
    SetAirplaneModeEnabled(bool),
    SetPowerProfile(PowerProfileKind),
    SetVpnEnabled(bool),
    SetDarkModeEnabled(bool),
    SetGameModeEnabled(bool),
    SetEasyEffectsEnabled(bool),
    OpenWifiDialog,
    OpenBluetoothDialog,
    OpenNightLightDialog,
    OpenVpnDialog,
}

/// Live state for all quick toggles and their editable grid layout.
#[derive(Debug, Clone)]
pub struct QuickTogglesState {
    pub style: ToggleStyle,
    pub columns: usize,
    pub slots: Vec<ToggleSlot>,
    pub edit_mode: bool,
    pub focused_index: Option<usize>,

    pub wifi_enabled: bool,
    pub wifi_ssid: Option<String>,
    pub bluetooth_enabled: bool,
    pub bluetooth_device_name: Option<String>,
    pub bluetooth_available: bool,
    pub night_light_enabled: bool,
    pub night_light_temp_k: u16,
    pub dnd_enabled: bool,
    pub idle_inhibitor_enabled: bool,
    pub airplane_mode_enabled: bool,
    pub power_profile: PowerProfileKind,
    pub vpn_enabled: bool,
    pub vpn_profile_name: Option<String>,
    pub dark_mode_enabled: bool,
    pub game_mode_enabled: bool,
    pub game_mode_available: bool,
    pub easyeffects_enabled: bool,

    saved_wifi_before_airplane: Option<bool>,
    saved_bt_before_airplane: Option<bool>,
}

impl Default for QuickTogglesState {
    fn default() -> Self {
        Self {
            style: ToggleStyle::Android,
            columns: 2,
            slots: vec![
                ToggleSlot::new(ToggleKind::Wifi, 1),
                ToggleSlot::new(ToggleKind::Bluetooth, 1),
                ToggleSlot::new(ToggleKind::NightLight, 1),
                ToggleSlot::new(ToggleKind::Dnd, 1),
                ToggleSlot::new(ToggleKind::IdleInhibitor, 1),
                ToggleSlot::new(ToggleKind::AirplaneMode, 1),
                ToggleSlot::new(ToggleKind::PowerProfile, 1),
                ToggleSlot::new(ToggleKind::Vpn, 1),
                ToggleSlot::new(ToggleKind::DarkMode, 1),
                ToggleSlot::new(ToggleKind::GameMode, 1),
                ToggleSlot::new(ToggleKind::EasyEffects, 1),
            ],
            edit_mode: false,
            focused_index: None,

            wifi_enabled: true,
            wifi_ssid: None,
            bluetooth_enabled: false,
            bluetooth_device_name: None,
            bluetooth_available: true,
            night_light_enabled: false,
            night_light_temp_k: 4500,
            dnd_enabled: false,
            idle_inhibitor_enabled: false,
            airplane_mode_enabled: false,
            power_profile: PowerProfileKind::Balanced,
            vpn_enabled: false,
            vpn_profile_name: None,
            dark_mode_enabled: true,
            game_mode_enabled: false,
            game_mode_available: true,
            easyeffects_enabled: false,

            saved_wifi_before_airplane: None,
            saved_bt_before_airplane: None,
        }
    }
}

impl QuickTogglesState {
    pub fn is_active(&self, kind: ToggleKind) -> bool {
        match kind {
            ToggleKind::Wifi => self.wifi_enabled,
            ToggleKind::Bluetooth => self.bluetooth_enabled,
            ToggleKind::NightLight => self.night_light_enabled,
            ToggleKind::Dnd => self.dnd_enabled,
            ToggleKind::IdleInhibitor => self.idle_inhibitor_enabled,
            ToggleKind::AirplaneMode => self.airplane_mode_enabled,
            ToggleKind::PowerProfile => self.power_profile != PowerProfileKind::Balanced,
            ToggleKind::Vpn => self.vpn_enabled,
            ToggleKind::DarkMode => self.dark_mode_enabled,
            ToggleKind::GameMode => self.game_mode_enabled,
            ToggleKind::EasyEffects => self.easyeffects_enabled,
        }
    }

    pub fn is_available(&self, kind: ToggleKind) -> bool {
        match kind {
            ToggleKind::Bluetooth => self.bluetooth_available,
            ToggleKind::GameMode => self.game_mode_available,
            _ => true,
        }
    }

    pub fn subtitle(&self, kind: ToggleKind) -> String {
        match kind {
            ToggleKind::Wifi => {
                if !self.wifi_enabled {
                    "Off".to_string()
                } else {
                    self.wifi_ssid
                        .clone()
                        .unwrap_or_else(|| "Disconnected".to_string())
                }
            }
            ToggleKind::Bluetooth => {
                if !self.bluetooth_available {
                    "Unavailable".to_string()
                } else if !self.bluetooth_enabled {
                    "Off".to_string()
                } else {
                    self.bluetooth_device_name
                        .clone()
                        .unwrap_or_else(|| "On".to_string())
                }
            }
            ToggleKind::NightLight => {
                if self.night_light_enabled {
                    format!("{}K", self.night_light_temp_k)
                } else {
                    "Off".to_string()
                }
            }
            ToggleKind::Dnd => if self.dnd_enabled { "On" } else { "Off" }.to_string(),
            ToggleKind::IdleInhibitor => {
                if self.idle_inhibitor_enabled {
                    "Active"
                } else {
                    "Off"
                }
                .to_string()
            }
            ToggleKind::AirplaneMode => {
                if self.airplane_mode_enabled {
                    "On"
                } else {
                    "Off"
                }
                .to_string()
            }
            ToggleKind::PowerProfile => self.power_profile.label().to_string(),
            ToggleKind::Vpn => {
                if !self.vpn_enabled {
                    "Off".to_string()
                } else {
                    self.vpn_profile_name
                        .clone()
                        .unwrap_or_else(|| "Connected".to_string())
                }
            }
            ToggleKind::DarkMode => if self.dark_mode_enabled {
                "Dark"
            } else {
                "Light"
            }
            .to_string(),
            ToggleKind::GameMode => if !self.game_mode_available {
                "Hyprland only"
            } else if self.game_mode_enabled {
                "Active"
            } else {
                "Off"
            }
            .to_string(),
            ToggleKind::EasyEffects => {
                if self.easyeffects_enabled {
                    "On"
                } else {
                    "Off"
                }
                .to_string()
            }
        }
    }

    pub fn shape_for(&self, active: bool) -> QuickToggleShape {
        match self.style {
            ToggleStyle::Classic => QuickToggleShape::Circle,
            ToggleStyle::Android => {
                if active {
                    QuickToggleShape::Pill
                } else {
                    QuickToggleShape::Squircle
                }
            }
        }
    }

    /// Primary click on a toggle tile. Returns all resulting side-effect actions.
    pub fn click(&mut self, kind: ToggleKind) -> Vec<QuickToggleAction> {
        if !self.is_available(kind) {
            return Vec::new();
        }
        match kind {
            ToggleKind::Wifi => {
                self.wifi_enabled = !self.wifi_enabled;
                if self.wifi_enabled {
                    self.airplane_mode_enabled = false;
                }
                vec![QuickToggleAction::SetWifiEnabled(self.wifi_enabled)]
            }
            ToggleKind::Bluetooth => {
                self.bluetooth_enabled = !self.bluetooth_enabled;
                if self.bluetooth_enabled {
                    self.airplane_mode_enabled = false;
                }
                vec![QuickToggleAction::SetBluetoothEnabled(
                    self.bluetooth_enabled,
                )]
            }
            ToggleKind::NightLight => {
                self.night_light_enabled = !self.night_light_enabled;
                vec![QuickToggleAction::SetNightLightEnabled(
                    self.night_light_enabled,
                )]
            }
            ToggleKind::Dnd => {
                self.dnd_enabled = !self.dnd_enabled;
                vec![QuickToggleAction::SetDndEnabled(self.dnd_enabled)]
            }
            ToggleKind::IdleInhibitor => {
                self.idle_inhibitor_enabled = !self.idle_inhibitor_enabled;
                vec![QuickToggleAction::SetIdleInhibitorEnabled(
                    self.idle_inhibitor_enabled,
                )]
            }
            ToggleKind::AirplaneMode => {
                let mut actions = Vec::new();
                if !self.airplane_mode_enabled {
                    self.saved_wifi_before_airplane = Some(self.wifi_enabled);
                    self.saved_bt_before_airplane = Some(self.bluetooth_enabled);
                    self.airplane_mode_enabled = true;
                    actions.push(QuickToggleAction::SetAirplaneModeEnabled(true));
                    if self.wifi_enabled {
                        self.wifi_enabled = false;
                        actions.push(QuickToggleAction::SetWifiEnabled(false));
                    }
                    if self.bluetooth_enabled {
                        self.bluetooth_enabled = false;
                        actions.push(QuickToggleAction::SetBluetoothEnabled(false));
                    }
                } else {
                    self.airplane_mode_enabled = false;
                    actions.push(QuickToggleAction::SetAirplaneModeEnabled(false));
                    if let Some(prev_wifi) = self.saved_wifi_before_airplane.take()
                        && self.wifi_enabled != prev_wifi
                    {
                        self.wifi_enabled = prev_wifi;
                        actions.push(QuickToggleAction::SetWifiEnabled(prev_wifi));
                    }
                    if let Some(prev_bt) = self.saved_bt_before_airplane.take()
                        && self.bluetooth_enabled != prev_bt
                    {
                        self.bluetooth_enabled = prev_bt;
                        actions.push(QuickToggleAction::SetBluetoothEnabled(prev_bt));
                    }
                }
                actions
            }
            ToggleKind::PowerProfile => {
                self.power_profile = self.power_profile.next();
                vec![QuickToggleAction::SetPowerProfile(self.power_profile)]
            }
            ToggleKind::Vpn => {
                self.vpn_enabled = !self.vpn_enabled;
                vec![QuickToggleAction::SetVpnEnabled(self.vpn_enabled)]
            }
            ToggleKind::DarkMode => {
                self.dark_mode_enabled = !self.dark_mode_enabled;
                vec![QuickToggleAction::SetDarkModeEnabled(self.dark_mode_enabled)]
            }
            ToggleKind::GameMode => {
                self.game_mode_enabled = !self.game_mode_enabled;
                vec![QuickToggleAction::SetGameModeEnabled(self.game_mode_enabled)]
            }
            ToggleKind::EasyEffects => {
                self.easyeffects_enabled = !self.easyeffects_enabled;
                vec![QuickToggleAction::SetEasyEffectsEnabled(
                    self.easyeffects_enabled,
                )]
            }
        }
    }

    /// Secondary click (or chevron press) opens the associated detail dialog if any.
    pub fn secondary_click(&self, kind: ToggleKind) -> Option<QuickToggleAction> {
        match kind {
            ToggleKind::Wifi => Some(QuickToggleAction::OpenWifiDialog),
            ToggleKind::Bluetooth if self.bluetooth_available => {
                Some(QuickToggleAction::OpenBluetoothDialog)
            }
            ToggleKind::NightLight => Some(QuickToggleAction::OpenNightLightDialog),
            ToggleKind::Vpn => Some(QuickToggleAction::OpenVpnDialog),
            _ => None,
        }
    }

    pub fn set_columns(&mut self, columns: usize) {
        self.columns = columns.clamp(1, 8);
    }

    /// Returns toggle kinds not currently placed in the active grid.
    pub fn unused_toggles(&self) -> Vec<ToggleKind> {
        ToggleKind::ALL
            .iter()
            .copied()
            .filter(|k| !self.slots.iter().any(|s| s.kind == *k))
            .collect()
    }

    pub fn add_slot(&mut self, kind: ToggleKind, span: u8) -> bool {
        if self.slots.iter().any(|s| s.kind == kind) {
            return false;
        }
        self.slots.push(ToggleSlot::new(kind, span));
        true
    }

    pub fn remove_slot(&mut self, kind: ToggleKind) -> bool {
        let before = self.slots.len();
        self.slots.retain(|s| s.kind != kind);
        self.slots.len() != before
    }

    pub fn move_slot(&mut self, from: usize, to: usize) -> bool {
        if from >= self.slots.len() || to >= self.slots.len() || from == to {
            return false;
        }
        let item = self.slots.remove(from);
        self.slots.insert(to, item);
        true
    }

    pub fn toggle_slot_span(&mut self, index: usize) -> Option<u8> {
        let slot = self.slots.get_mut(index)?;
        slot.span = if slot.span == 1 { 2 } else { 1 };
        Some(slot.span)
    }

    /// Computes wrapped rows matching `AndroidQuickPanel.toggleRowsForList`.
    pub fn layout_rows(&self, tile_height: f32) -> Vec<Vec<QuickToggleDescriptor>> {
        let cols = self.columns.max(1);
        let mut rows: Vec<Vec<QuickToggleDescriptor>> = Vec::new();
        let mut current_row: Vec<QuickToggleDescriptor> = Vec::new();
        let mut col_used = 0usize;

        for slot in &self.slots {
            if !self.is_available(slot.kind) && !self.edit_mode {
                continue;
            }
            let effective_span = (slot.span as usize).min(cols);
            if col_used + effective_span > cols && !current_row.is_empty() {
                rows.push(current_row);
                current_row = Vec::new();
                col_used = 0;
            }
            let active = self.is_active(slot.kind);
            let shape = self.shape_for(active);
            let icon = match slot.kind {
                ToggleKind::PowerProfile => self.power_profile.icon(),
                other => other.icon(active),
            };
            current_row.push(QuickToggleDescriptor {
                kind: slot.kind,
                label: slot.kind.label(),
                subtitle: self.subtitle(slot.kind),
                icon,
                active,
                available: self.is_available(slot.kind),
                expandable: slot.kind.has_detail_dialog(),
                span: effective_span as u8,
                row: rows.len(),
                col_start: col_used,
                shape,
                corner_radius: shape.corner_radius_for(tile_height),
            });
            col_used += effective_span;
        }

        if !current_row.is_empty() {
            rows.push(current_row);
        }
        rows
    }

    pub fn focus_next(&mut self) -> Option<usize> {
        if self.slots.is_empty() {
            self.focused_index = None;
            return None;
        }
        let next = match self.focused_index {
            Some(i) => (i + 1) % self.slots.len(),
            None => 0,
        };
        self.focused_index = Some(next);
        Some(next)
    }

    pub fn focus_prev(&mut self) -> Option<usize> {
        if self.slots.is_empty() {
            self.focused_index = None;
            return None;
        }
        let prev = match self.focused_index {
            Some(0) | None => self.slots.len() - 1,
            Some(i) => i - 1,
        };
        self.focused_index = Some(prev);
        Some(prev)
    }
}
