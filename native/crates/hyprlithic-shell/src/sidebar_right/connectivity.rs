//! Connectivity subpanels: Wi-Fi networks, Bluetooth devices, and VPN profiles.
//!
//! Mirrors `wifiNetworks/`, `bluetoothDevices/`, and `vpn/`.

/// Wi-Fi security type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WifiSecurity {
    Open,
    Wep,
    Wpa2,
    Wpa3,
    Enterprise,
}

impl WifiSecurity {
    pub const fn is_secured(&self) -> bool {
        !matches!(self, Self::Open)
    }

    pub const fn label(&self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Wep => "WEP",
            Self::Wpa2 => "WPA2",
            Self::Wpa3 => "WPA3",
            Self::Enterprise => "Enterprise",
        }
    }
}

/// A discovered Wi-Fi access point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub bssid: String,
    /// Signal strength percentage `0..=100`.
    pub signal: u8,
    pub security: WifiSecurity,
    pub connected: bool,
    pub saved: bool,
    pub frequency_mhz: Option<u32>,
}

impl WifiNetwork {
    /// Converts signal percentage to `0..=4` bars.
    pub fn signal_bars(&self) -> u8 {
        match self.signal {
            0..=9 => 0,
            10..=30 => 1,
            31..=55 => 2,
            56..=80 => 3,
            _ => 4,
        }
    }

    pub fn signal_icon(&self) -> &'static str {
        match self.signal_bars() {
            0 => "signal_wifi_0_bar",
            1 => "network_wifi_1_bar",
            2 => "network_wifi_2_bar",
            3 => "network_wifi_3_bar",
            _ => "signal_wifi_4_bar",
        }
    }

    pub const fn lock_icon(&self) -> Option<&'static str> {
        if self.security.is_secured() {
            Some("lock")
        } else {
            None
        }
    }
}

/// Inline password prompt state when connecting to a secured unsaved Wi-Fi network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiPasswordPrompt {
    pub ssid: String,
    pub password: String,
    pub show_password: bool,
    pub error: Option<String>,
}

/// Wi-Fi dialog state.
#[derive(Debug, Clone, Default)]
pub struct WifiState {
    pub enabled: bool,
    pub scanning: bool,
    pub filter: String,
    pub networks: Vec<WifiNetwork>,
    pub selected_index: usize,
    pub password_prompt: Option<WifiPasswordPrompt>,
}

impl WifiState {
    pub fn sorted_networks(&self) -> Vec<&WifiNetwork> {
        let query = self.filter.trim().to_ascii_lowercase();
        let mut list: Vec<&WifiNetwork> = self
            .networks
            .iter()
            .filter(|n| {
                query.is_empty() || n.ssid.to_ascii_lowercase().contains(&query)
            })
            .collect();
        list.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then_with(|| b.saved.cmp(&a.saved))
                .then_with(|| b.signal.cmp(&a.signal))
                .then_with(|| a.ssid.cmp(&b.ssid))
        });
        list
    }

    pub fn selected_network(&self) -> Option<&WifiNetwork> {
        let list = self.sorted_networks();
        list.get(self.selected_index).copied()
    }

    pub fn set_filter(&mut self, query: impl Into<String>) {
        self.filter = query.into();
        self.selected_index = 0;
    }

    pub fn select_next(&mut self) {
        let len = self.sorted_networks().len();
        if len > 0 {
            self.selected_index = (self.selected_index + 1) % len;
        }
    }

    pub fn select_prev(&mut self) {
        let len = self.sorted_networks().len();
        if len > 0 {
            self.selected_index = if self.selected_index == 0 {
                len - 1
            } else {
                self.selected_index - 1
            };
        }
    }

    pub fn start_scan(&mut self) -> ConnectivityAction {
        self.scanning = true;
        ConnectivityAction::WifiScan
    }

    pub fn request_connect(&mut self, ssid: &str) -> Option<ConnectivityAction> {
        let network = self.networks.iter().find(|n| n.ssid == ssid)?;
        if network.connected {
            return Some(ConnectivityAction::WifiDisconnect(network.ssid.clone()));
        }
        if network.security.is_secured() && !network.saved {
            self.password_prompt = Some(WifiPasswordPrompt {
                ssid: network.ssid.clone(),
                password: String::new(),
                show_password: false,
                error: None,
            });
            return None;
        }
        Some(ConnectivityAction::WifiConnect {
            ssid: network.ssid.clone(),
            password: None,
        })
    }

    pub fn update_password(&mut self, password: impl Into<String>) {
        if let Some(prompt) = &mut self.password_prompt {
            prompt.password = password.into();
            prompt.error = None;
        }
    }

    pub fn toggle_show_password(&mut self) {
        if let Some(prompt) = &mut self.password_prompt {
            prompt.show_password = !prompt.show_password;
        }
    }

    pub fn submit_password(&mut self) -> Option<ConnectivityAction> {
        let prompt = self.password_prompt.as_mut()?;
        if prompt.password.trim().is_empty() {
            prompt.error = Some("Password cannot be empty".to_string());
            return None;
        }
        let ssid = prompt.ssid.clone();
        let password = prompt.password.clone();
        self.password_prompt = None;
        Some(ConnectivityAction::WifiConnect {
            ssid,
            password: Some(password),
        })
    }

    pub fn cancel_password_prompt(&mut self) {
        self.password_prompt = None;
    }

    pub fn forget(&mut self, ssid: &str) -> Option<ConnectivityAction> {
        let network = self.networks.iter_mut().find(|n| n.ssid == ssid)?;
        network.saved = false;
        network.connected = false;
        Some(ConnectivityAction::WifiForget(ssid.to_string()))
    }
}

/// A discovered or paired Bluetooth device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub address: String,
    pub name: String,
    pub icon: String,
    pub paired: bool,
    pub connected: bool,
    pub trusted: bool,
    pub battery_percent: Option<u8>,
    pub rssi: Option<i16>,
}

/// Bluetooth dialog state.
#[derive(Debug, Clone, Default)]
pub struct BluetoothState {
    pub available: bool,
    pub powered: bool,
    pub discovering: bool,
    pub filter: String,
    pub devices: Vec<BluetoothDevice>,
    pub selected_index: usize,
}

impl BluetoothState {
    pub fn sorted_devices(&self) -> Vec<&BluetoothDevice> {
        let query = self.filter.trim().to_ascii_lowercase();
        let mut list: Vec<&BluetoothDevice> = self
            .devices
            .iter()
            .filter(|d| {
                query.is_empty()
                    || d.name.to_ascii_lowercase().contains(&query)
                    || d.address.to_ascii_lowercase().contains(&query)
            })
            .collect();
        list.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then_with(|| b.paired.cmp(&a.paired))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        list
    }

    pub fn paired_devices(&self) -> Vec<&BluetoothDevice> {
        self.sorted_devices()
            .into_iter()
            .filter(|d| d.paired)
            .collect()
    }

    pub fn available_devices(&self) -> Vec<&BluetoothDevice> {
        self.sorted_devices()
            .into_iter()
            .filter(|d| !d.paired)
            .collect()
    }

    pub fn select_next(&mut self) {
        let len = self.sorted_devices().len();
        if len > 0 {
            self.selected_index = (self.selected_index + 1) % len;
        }
    }

    pub fn select_prev(&mut self) {
        let len = self.sorted_devices().len();
        if len > 0 {
            self.selected_index = if self.selected_index == 0 {
                len - 1
            } else {
                self.selected_index - 1
            };
        }
    }

    pub fn toggle_discovery(&mut self) -> ConnectivityAction {
        self.discovering = !self.discovering;
        ConnectivityAction::BluetoothSetDiscovery(self.discovering)
    }

    pub fn pair(&mut self, address: &str) -> Option<ConnectivityAction> {
        let dev = self.devices.iter().find(|d| d.address == address)?;
        if dev.paired {
            return None;
        }
        Some(ConnectivityAction::BluetoothPair(address.to_string()))
    }

    pub fn connect(&mut self, address: &str) -> Option<ConnectivityAction> {
        let dev = self.devices.iter().find(|d| d.address == address)?;
        if dev.connected {
            return None;
        }
        Some(ConnectivityAction::BluetoothConnect(address.to_string()))
    }

    pub fn disconnect(&mut self, address: &str) -> Option<ConnectivityAction> {
        let dev = self.devices.iter().find(|d| d.address == address)?;
        if !dev.connected {
            return None;
        }
        Some(ConnectivityAction::BluetoothDisconnect(address.to_string()))
    }

    pub fn remove(&mut self, address: &str) -> Option<ConnectivityAction> {
        let before = self.devices.len();
        self.devices.retain(|d| d.address != address);
        if self.devices.len() == before {
            return None;
        }
        let new_len = self.sorted_devices().len();
        if new_len == 0 {
            self.selected_index = 0;
        } else if self.selected_index >= new_len {
            self.selected_index = new_len - 1;
        }
        Some(ConnectivityAction::BluetoothRemove(address.to_string()))
    }
}

/// VPN tunnel protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpnProtocol {
    WireGuard,
    OpenVpn,
    Other,
}

impl VpnProtocol {
    pub const fn label(self) -> &'static str {
        match self {
            Self::WireGuard => "WireGuard",
            Self::OpenVpn => "OpenVPN",
            Self::Other => "VPN",
        }
    }
}

/// A configured VPN profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpnProfile {
    pub id: String,
    pub name: String,
    pub protocol: VpnProtocol,
    pub server: Option<String>,
    pub connected: bool,
    pub connecting: bool,
}

/// VPN dialog state.
#[derive(Debug, Clone, Default)]
pub struct VpnState {
    pub busy: bool,
    pub profiles: Vec<VpnProfile>,
    pub selected_index: usize,
}

impl VpnState {
    pub fn active_profile(&self) -> Option<&VpnProfile> {
        self.profiles.iter().find(|p| p.connected)
    }

    pub fn select_next(&mut self) {
        if !self.profiles.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.profiles.len();
        }
    }

    pub fn select_prev(&mut self) {
        if !self.profiles.is_empty() {
            self.selected_index = if self.selected_index == 0 {
                self.profiles.len() - 1
            } else {
                self.selected_index - 1
            };
        }
    }

    pub fn toggle_profile(&mut self, id: &str) -> Option<ConnectivityAction> {
        let profile = self.profiles.iter().find(|p| p.id == id)?;
        if profile.connected {
            Some(ConnectivityAction::VpnDisconnect(id.to_string()))
        } else {
            Some(ConnectivityAction::VpnConnect(id.to_string()))
        }
    }

    pub fn refresh(&mut self) -> ConnectivityAction {
        self.busy = true;
        ConnectivityAction::VpnRefresh
    }

    pub fn import_profile(&self) -> ConnectivityAction {
        ConnectivityAction::VpnImport
    }

    pub fn remove_profile(&mut self, id: &str) -> Option<ConnectivityAction> {
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        if self.profiles.len() == before {
            return None;
        }
        if self.profiles.is_empty() {
            self.selected_index = 0;
        } else if self.selected_index >= self.profiles.len() {
            self.selected_index = self.profiles.len() - 1;
        }
        Some(ConnectivityAction::VpnRemove(id.to_string()))
    }
}

/// Actions emitted by the connectivity subpanels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectivityAction {
    WifiScan,
    WifiConnect {
        ssid: String,
        password: Option<String>,
    },
    WifiDisconnect(String),
    WifiForget(String),
    BluetoothSetDiscovery(bool),
    BluetoothPair(String),
    BluetoothConnect(String),
    BluetoothDisconnect(String),
    BluetoothRemove(String),
    VpnConnect(String),
    VpnDisconnect(String),
    VpnRefresh,
    VpnImport,
    VpnRemove(String),
}

/// Combined state for Wi-Fi, Bluetooth, and VPN dialogs.
#[derive(Debug, Clone, Default)]
pub struct ConnectivityState {
    pub wifi: WifiState,
    pub bluetooth: BluetoothState,
    pub vpn: VpnState,
}
