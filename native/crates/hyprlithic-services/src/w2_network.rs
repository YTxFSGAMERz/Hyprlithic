use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::util::run_cmd_timeout;

pub const NM_BUS: &str = "org.freedesktop.NetworkManager";
pub const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub const NM_IFACE: &str = "org.freedesktop.NetworkManager";
pub const NM_DEVICE_IFACE: &str = "org.freedesktop.NetworkManager.Device";
pub const NM_WIRELESS_IFACE: &str = "org.freedesktop.NetworkManager.Device.Wireless";
pub const NM_AP_IFACE: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub const NM_ACTIVE_CONN_IFACE: &str = "org.freedesktop.NetworkManager.Connection.Active";
pub const NM_SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
pub const NM_SETTINGS_IFACE: &str = "org.freedesktop.NetworkManager.Settings";
pub const NM_CONN_IFACE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub const NM_IP4_IFACE: &str = "org.freedesktop.NetworkManager.IP4Config";

/// NMDeviceType values we care about.
pub const NM_DEVICE_TYPE_ETHERNET: u32 = 1;
pub const NM_DEVICE_TYPE_WIFI: u32 = 2;

/// NMDeviceState constants.
pub const NM_DEVICE_STATE_UNAVAILABLE: u32 = 20;
pub const NM_DEVICE_STATE_DISCONNECTED: u32 = 30;
pub const NM_DEVICE_STATE_PREPARE: u32 = 40;
pub const NM_DEVICE_STATE_CONFIG: u32 = 50;
pub const NM_DEVICE_STATE_NEED_AUTH: u32 = 60;
pub const NM_DEVICE_STATE_IP_CONFIG: u32 = 70;
pub const NM_DEVICE_STATE_IP_CHECK: u32 = 80;
pub const NM_DEVICE_STATE_SECONDARIES: u32 = 90;
pub const NM_DEVICE_STATE_ACTIVATED: u32 = 100;

/// NMConnectivityState constants.
pub const NM_CONNECTIVITY_LIMITED: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiAccessPoint {
    pub path: String,
    pub ssid: String,
    pub bssid: String,
    pub strength: u8,
    pub frequency: u32,
    pub security: String,
    pub active: bool,
    pub saved: bool,
    pub asking_password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedNetwork {
    pub path: String,
    pub id: String,
    pub uuid: String,
    pub conn_type: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkSnapshot {
    pub wifi: bool,
    pub ethernet: bool,
    pub wifi_enabled: bool,
    pub wifi_scanning: bool,
    pub airplane_mode: bool,
    pub wifi_status: String,
    pub network_name: String,
    pub network_strength: u8,
    pub network_interface: String,
    pub ip_address: String,
    pub public_ip_address: String,
    pub gateway: String,
    pub mac_address: String,
    pub wifi_networks: Vec<WifiAccessPoint>,
    pub saved_networks: Vec<SavedNetwork>,
}

impl NetworkSnapshot {
    /// Material symbol matching `Network.qml`.
    pub fn material_symbol(&self) -> &'static str {
        if self.ethernet {
            return "lan";
        }
        if self.wifi_enabled && self.wifi_status == "connected" {
            let strength = self
                .wifi_networks
                .iter()
                .find(|n| n.active)
                .map(|n| n.strength)
                .unwrap_or(self.network_strength);
            return match strength {
                84..=u8::MAX => "signal_wifi_4_bar",
                68..=83 => "network_wifi",
                51..=67 => "network_wifi_3_bar",
                34..=50 => "network_wifi_2_bar",
                18..=33 => "network_wifi_1_bar",
                _ => "signal_wifi_0_bar",
            };
        }
        match self.wifi_status.as_str() {
            "connecting" => "signal_wifi_statusbar_not_connected",
            "disconnected" => "wifi_find",
            "disabled" => "signal_wifi_off",
            _ => "signal_wifi_bad",
        }
    }

    pub fn active_ap(&self) -> Option<&WifiAccessPoint> {
        self.wifi_networks.iter().find(|n| n.active)
    }
}

/// Deduplicates APs by SSID (preferring active, then highest signal) and sorts
/// active first, then descending signal strength (matching `Network.qml`).
pub fn dedupe_and_sort_networks(aps: Vec<WifiAccessPoint>) -> Vec<WifiAccessPoint> {
    let mut by_ssid: HashMap<String, WifiAccessPoint> = HashMap::new();
    for ap in aps {
        if ap.ssid.is_empty() {
            continue;
        }
        match by_ssid.get(&ap.ssid) {
            None => {
                by_ssid.insert(ap.ssid.clone(), ap);
            }
            Some(existing) => {
                let replace = (ap.active && !existing.active)
                    || (!ap.active && !existing.active && ap.strength > existing.strength);
                if replace {
                    by_ssid.insert(ap.ssid.clone(), ap);
                }
            }
        }
    }
    let mut out: Vec<WifiAccessPoint> = by_ssid.into_values().collect();
    out.sort_by(|a, b| match (a.active, b.active) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => b.strength.cmp(&a.strength).then_with(|| a.ssid.cmp(&b.ssid)),
    });
    out
}

/// Formats NM AP security flags into a human-readable string.
pub fn format_ap_security(flags: u32, wpa_flags: u32, rsn_flags: u32) -> String {
    let mut parts = Vec::new();
    if rsn_flags != 0 {
        if (rsn_flags & 0x200) != 0 {
            parts.push("WPA2/WPA3-EAP");
        } else {
            parts.push("WPA2");
        }
    } else if wpa_flags != 0 {
        parts.push("WPA");
    } else if (flags & 0x1) != 0 {
        parts.push("WEP");
    }
    parts.join(" ")
}

/// Maps NMDeviceState + NMConnectivityState into `Network.qml`'s `wifiStatus`.
pub fn wifi_status_from_state(state: u32, connectivity: u32) -> (&'static str, bool) {
    match state {
        NM_DEVICE_STATE_ACTIVATED => {
            if connectivity == NM_CONNECTIVITY_LIMITED {
                ("limited", false)
            } else {
                ("connected", true)
            }
        }
        NM_DEVICE_STATE_PREPARE..=NM_DEVICE_STATE_SECONDARIES => ("connecting", false),
        NM_DEVICE_STATE_UNAVAILABLE => ("disabled", false),
        NM_DEVICE_STATE_DISCONNECTED => ("disconnected", false),
        _ => ("disconnected", false),
    }
}

/// Connects to the system D-Bus and queries a full `NetworkSnapshot`.
pub fn query_network_snapshot() -> Result<NetworkSnapshot, String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    query_network_snapshot_with_conn(&conn)
}

pub fn query_network_snapshot_with_conn(conn: &Connection) -> Result<NetworkSnapshot, String> {
    let nm = Proxy::new(conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;

    let wifi_enabled: bool = nm.get_property("WirelessEnabled").unwrap_or(false);
    let wwan_enabled: bool = nm.get_property("WwanEnabled").unwrap_or(false);
    let connectivity: u32 = nm.get_property("Connectivity").unwrap_or(0);

    let saved_networks = list_saved_connections_with_conn(conn).unwrap_or_default();
    let saved_ids: std::collections::HashSet<&str> =
        saved_networks.iter().map(|s| s.id.as_str()).collect();

    let devices: Vec<OwnedObjectPath> = nm
        .call("GetAllDevices", &())
        .unwrap_or_default();

    let mut has_ethernet = false;
    let mut has_wifi = false;
    let mut wifi_status = if wifi_enabled { "disconnected" } else { "disabled" }.to_string();
    let mut raw_aps = Vec::new();
    let mut active_iface = String::new();
    let mut active_mac = String::new();
    let mut active_ip = String::new();
    let mut active_gw = String::new();
    let mut active_name = String::new();
    let mut active_strength: u8 = 0;

    for dev_path in devices {
        let Ok(dev) = Proxy::new(conn, NM_BUS, dev_path.as_str(), NM_DEVICE_IFACE) else {
            continue;
        };
        let dev_type: u32 = dev.get_property("DeviceType").unwrap_or(0);
        let state: u32 = dev.get_property("State").unwrap_or(0);
        let iface: String = dev.get_property("Interface").unwrap_or_default();

        if dev_type == NM_DEVICE_TYPE_ETHERNET && state == NM_DEVICE_STATE_ACTIVATED {
            has_ethernet = true;
            if active_iface.is_empty() {
                active_iface = iface.clone();
                active_mac = dev.get_property("HwAddress").unwrap_or_default();
                let (ip, gw) = read_ip4_config(conn, &dev);
                active_ip = ip;
                active_gw = gw;
                active_name = read_active_conn_id(conn, &dev).unwrap_or_else(|| iface.clone());
            }
        } else if dev_type == NM_DEVICE_TYPE_WIFI {
            let (status, connected) = wifi_status_from_state(state, connectivity);
            wifi_status = status.to_string();
            if connected {
                has_wifi = true;
                active_iface = iface.clone();
                active_mac = dev.get_property("HwAddress").unwrap_or_default();
                let (ip, gw) = read_ip4_config(conn, &dev);
                active_ip = ip;
                active_gw = gw;
                if let Some(id) = read_active_conn_id(conn, &dev) {
                    active_name = id;
                }
            }
            if let Ok(wireless) = Proxy::new(conn, NM_BUS, dev_path.as_str(), NM_WIRELESS_IFACE) {
                let active_ap_path: Option<OwnedObjectPath> =
                    wireless.get_property("ActiveAccessPoint").ok();
                let active_ap_str = active_ap_path
                    .as_ref()
                    .map(|p| p.as_str())
                    .unwrap_or("/");
                let ap_paths: Vec<OwnedObjectPath> = wireless
                    .call("GetAccessPoints", &())
                    .unwrap_or_default();
                for ap_path in ap_paths {
                    let Ok(ap) = Proxy::new(conn, NM_BUS, ap_path.as_str(), NM_AP_IFACE) else {
                        continue;
                    };
                    let ssid_bytes: Vec<u8> = ap.get_property("Ssid").unwrap_or_default();
                    let ssid = String::from_utf8_lossy(&ssid_bytes).into_owned();
                    if ssid.is_empty() {
                        continue;
                    }
                    let bssid: String = ap.get_property("HwAddress").unwrap_or_default();
                    let strength: u8 = ap.get_property("Strength").unwrap_or(0);
                    let frequency: u32 = ap.get_property("Frequency").unwrap_or(0);
                    let flags: u32 = ap.get_property("Flags").unwrap_or(0);
                    let wpa_flags: u32 = ap.get_property("WpaFlags").unwrap_or(0);
                    let rsn_flags: u32 = ap.get_property("RsnFlags").unwrap_or(0);
                    let is_active = ap_path.as_str() == active_ap_str && active_ap_str != "/";
                    if is_active {
                        active_strength = strength;
                        if active_name.is_empty() {
                            active_name = ssid.clone();
                        }
                    }
                    raw_aps.push(WifiAccessPoint {
                        path: ap_path.as_str().to_string(),
                        saved: saved_ids.contains(ssid.as_str()),
                        ssid,
                        bssid,
                        strength,
                        frequency,
                        security: format_ap_security(flags, wpa_flags, rsn_flags),
                        active: is_active,
                        asking_password: false,
                    });
                }
            }
        }
    }

    let wifi_networks = dedupe_and_sort_networks(raw_aps);

    Ok(NetworkSnapshot {
        wifi: has_wifi,
        ethernet: has_ethernet,
        wifi_enabled,
        wifi_scanning: false,
        airplane_mode: !wifi_enabled && !wwan_enabled,
        wifi_status,
        network_name: active_name,
        network_strength: active_strength,
        network_interface: active_iface,
        ip_address: active_ip,
        public_ip_address: String::new(),
        gateway: active_gw,
        mac_address: active_mac,
        wifi_networks,
        saved_networks,
    })
}

fn read_active_conn_id(conn: &Connection, dev: &Proxy<'_>) -> Option<String> {
    let ac_path: OwnedObjectPath = dev.get_property("ActiveConnection").ok()?;
    if ac_path.as_str() == "/" {
        return None;
    }
    let ac = Proxy::new(conn, NM_BUS, ac_path.as_str(), NM_ACTIVE_CONN_IFACE).ok()?;
    ac.get_property("Id").ok()
}

fn read_ip4_config(conn: &Connection, dev: &Proxy<'_>) -> (String, String) {
    let Ok(ip4_path): Result<OwnedObjectPath, _> = dev.get_property("Ip4Config") else {
        return (String::new(), String::new());
    };
    if ip4_path.as_str() == "/" {
        return (String::new(), String::new());
    }
    let Ok(ip4) = Proxy::new(conn, NM_BUS, ip4_path.as_str(), NM_IP4_IFACE) else {
        return (String::new(), String::new());
    };
    let gateway: String = ip4.get_property("Gateway").unwrap_or_default();
    let addr_data: Vec<HashMap<String, OwnedValue>> =
        ip4.get_property("AddressData").unwrap_or_default();
    let ip = addr_data
        .first()
        .and_then(|m| m.get("address"))
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
        .to_string();
    (ip, gateway)
}

/// Lists all saved NetworkManager connection profiles.
pub fn list_saved_connections() -> Result<Vec<SavedNetwork>, String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    list_saved_connections_with_conn(&conn)
}

pub fn list_saved_connections_with_conn(conn: &Connection) -> Result<Vec<SavedNetwork>, String> {
    let settings = Proxy::new(conn, NM_BUS, NM_SETTINGS_PATH, NM_SETTINGS_IFACE)
        .map_err(|e| format!("NM settings proxy error: {e}"))?;
    let paths: Vec<OwnedObjectPath> = settings
        .call("ListConnections", &())
        .map_err(|e| format!("ListConnections failed: {e}"))?;

    let mut out = Vec::new();
    for path in paths {
        let Ok(cp) = Proxy::new(conn, NM_BUS, path.as_str(), NM_CONN_IFACE) else {
            continue;
        };
        let Ok(map): Result<HashMap<String, HashMap<String, OwnedValue>>, _> =
            cp.call("GetSettings", &())
        else {
            continue;
        };
        let Some(conn_sec) = map.get("connection") else {
            continue;
        };
        let id = conn_sec
            .get("id")
            .and_then(|v| <&str>::try_from(v).ok())
            .unwrap_or("")
            .to_string();
        let uuid = conn_sec
            .get("uuid")
            .and_then(|v| <&str>::try_from(v).ok())
            .unwrap_or("")
            .to_string();
        let conn_type = conn_sec
            .get("type")
            .and_then(|v| <&str>::try_from(v).ok())
            .unwrap_or("")
            .to_string();
        out.push(SavedNetwork {
            path: path.as_str().to_string(),
            id,
            uuid,
            conn_type,
        });
    }
    Ok(out)
}

/// Enables or disables the WiFi radio via NetworkManager D-Bus.
pub fn set_wifi_enabled(enabled: bool) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;
    nm.set_property("WirelessEnabled", enabled)
        .map_err(|e| format!("set WirelessEnabled failed: {e}"))
}

/// Toggles airplane mode (disables both WirelessEnabled and WwanEnabled when true).
pub fn set_airplane_mode(enabled: bool) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;
    let radio_on = !enabled;
    nm.set_property("WirelessEnabled", radio_on)
        .map_err(|e| format!("set WirelessEnabled failed: {e}"))?;
    let _ = nm.set_property("WwanEnabled", radio_on);
    Ok(())
}

/// Requests a fresh WiFi scan on all wireless devices.
pub fn request_wifi_scan() -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;
    let devices: Vec<OwnedObjectPath> = nm
        .call("GetAllDevices", &())
        .map_err(|e| format!("GetAllDevices failed: {e}"))?;
    let empty_opts: HashMap<&str, Value<'_>> = HashMap::new();
    let mut found = false;
    for dev_path in devices {
        let Ok(dev) = Proxy::new(&conn, NM_BUS, dev_path.as_str(), NM_DEVICE_IFACE) else {
            continue;
        };
        let dev_type: u32 = dev.get_property("DeviceType").unwrap_or(0);
        if dev_type == NM_DEVICE_TYPE_WIFI {
            found = true;
            let wireless = Proxy::new(&conn, NM_BUS, dev_path.as_str(), NM_WIRELESS_IFACE)
                .map_err(|e| format!("wireless proxy error: {e}"))?;
            wireless
                .call_noreply("RequestScan", &(&empty_opts,))
                .map_err(|e| format!("RequestScan failed: {e}"))?;
        }
    }
    if !found {
        return Err("no WiFi device found".to_string());
    }
    Ok(())
}

/// Connects to a WiFi network by SSID (optional password for WPA-PSK).
pub fn connect_wifi(ssid: &str, password: Option<&str>) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;

    let devices: Vec<OwnedObjectPath> = nm
        .call("GetAllDevices", &())
        .map_err(|e| format!("GetAllDevices failed: {e}"))?;
    let wifi_dev_path = devices
        .into_iter()
        .find(|p| {
            Proxy::new(&conn, NM_BUS, p.as_str(), NM_DEVICE_IFACE)
                .and_then(|d| d.get_property::<u32>("DeviceType"))
                .map(|t| t == NM_DEVICE_TYPE_WIFI)
                .unwrap_or(false)
        })
        .ok_or_else(|| "no WiFi device found".to_string())?;

    if password.is_none()
        && let Ok(saved) = list_saved_connections_with_conn(&conn)
        && let Some(profile) = saved
            .into_iter()
            .find(|s| s.conn_type == "802-11-wireless" && s.id == ssid)
    {
        let conn_path = ObjectPath::try_from(profile.path.as_str())
            .map_err(|e| format!("invalid connection path: {e}"))?;
        let specific = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        let _active: OwnedObjectPath = nm
            .call(
                "ActivateConnection",
                &(conn_path, wifi_dev_path.as_ref(), specific),
            )
            .map_err(|e| format!("ActivateConnection failed: {e}"))?;
        return Ok(());
    }

    let mut conn_settings: HashMap<&str, Value<'_>> = HashMap::new();
    conn_settings.insert("id", Value::from(ssid));
    conn_settings.insert("type", Value::from("802-11-wireless"));

    let mut wifi_settings: HashMap<&str, Value<'_>> = HashMap::new();
    wifi_settings.insert("ssid", Value::from(ssid.as_bytes().to_vec()));
    wifi_settings.insert("mode", Value::from("infrastructure"));

    let mut profile: HashMap<&str, HashMap<&str, Value<'_>>> = HashMap::new();
    profile.insert("connection", conn_settings);
    profile.insert("802-11-wireless", wifi_settings);

    if let Some(psk) = password {
        let mut sec: HashMap<&str, Value<'_>> = HashMap::new();
        sec.insert("key-mgmt", Value::from("wpa-psk"));
        sec.insert("psk", Value::from(psk));
        profile.insert("802-11-wireless-security", sec);
    }

    let specific = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
    let _result: (OwnedObjectPath, OwnedObjectPath) = nm
        .call(
            "AddAndActivateConnection",
            &(profile, wifi_dev_path.as_ref(), specific),
        )
        .map_err(|e| format!("AddAndActivateConnection failed: {e}"))?;
    Ok(())
}

/// Disconnects the currently active WiFi device.
pub fn disconnect_wifi() -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;
    let devices: Vec<OwnedObjectPath> = nm
        .call("GetAllDevices", &())
        .map_err(|e| format!("GetAllDevices failed: {e}"))?;
    for dev_path in devices {
        let Ok(dev) = Proxy::new(&conn, NM_BUS, dev_path.as_str(), NM_DEVICE_IFACE) else {
            continue;
        };
        let dev_type: u32 = dev.get_property("DeviceType").unwrap_or(0);
        let state: u32 = dev.get_property("State").unwrap_or(0);
        if dev_type == NM_DEVICE_TYPE_WIFI && state == NM_DEVICE_STATE_ACTIVATED {
            dev.call_noreply("Disconnect", &())
                .map_err(|e| format!("Disconnect failed: {e}"))?;
            return Ok(());
        }
    }
    Err("no active WiFi connection".to_string())
}

/// Deletes a saved network connection by object path.
pub fn delete_saved_connection(object_path: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let proxy = Proxy::new(&conn, NM_BUS, object_path, NM_CONN_IFACE)
        .map_err(|e| format!("connection proxy error: {e}"))?;
    proxy
        .call_noreply("Delete", &())
        .map_err(|e| format!("Delete failed: {e}"))
}

/// Fetches the current public IP address via bounded `curl` (matching `Network.qml`).
pub fn fetch_public_ip() -> Result<String, String> {
    let out = run_cmd_timeout(
        "curl",
        &["-fsS", "--max-time", "5", "https://api.ipify.org"],
        None,
        Duration::from_secs(7),
    )?;
    if !out.success {
        return Err(out.stderr.trim().to_string());
    }
    let candidate = out.stdout.trim();
    if is_valid_ip_string(candidate) {
        Ok(candidate.to_string())
    } else {
        Err("invalid IP response".to_string())
    }
}

pub fn is_valid_ip_string(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'.' || b == b':')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupe_and_sort_prefers_active_then_signal() {
        let aps = vec![
            WifiAccessPoint {
                path: "/1".into(),
                ssid: "Home".into(),
                bssid: "AA".into(),
                strength: 40,
                frequency: 2412,
                security: "WPA2".into(),
                active: true,
                saved: true,
                asking_password: false,
            },
            WifiAccessPoint {
                path: "/2".into(),
                ssid: "Home".into(),
                bssid: "BB".into(),
                strength: 90,
                frequency: 5180,
                security: "WPA2".into(),
                active: false,
                saved: true,
                asking_password: false,
            },
            WifiAccessPoint {
                path: "/3".into(),
                ssid: "Cafe".into(),
                bssid: "CC".into(),
                strength: 80,
                frequency: 2437,
                security: "".into(),
                active: false,
                saved: false,
                asking_password: false,
            },
            WifiAccessPoint {
                path: "/4".into(),
                ssid: "Office".into(),
                bssid: "DD".into(),
                strength: 55,
                frequency: 5200,
                security: "WPA2".into(),
                active: false,
                saved: false,
                asking_password: false,
            },
            WifiAccessPoint {
                path: "/5".into(),
                ssid: "Office".into(),
                bssid: "EE".into(),
                strength: 75,
                frequency: 5220,
                security: "WPA2".into(),
                active: false,
                saved: false,
                asking_password: false,
            },
        ];

        let sorted = dedupe_and_sort_networks(aps);
        assert_eq!(sorted.len(), 3);
        assert_eq!(sorted[0].ssid, "Home");
        assert!(sorted[0].active);
        assert_eq!(sorted[0].strength, 40);
        assert_eq!(sorted[1].ssid, "Cafe");
        assert_eq!(sorted[2].ssid, "Office");
        assert_eq!(sorted[2].strength, 75);
    }

    #[test]
    fn material_symbol_matches_qml_thresholds() {
        let mut snap = NetworkSnapshot {
            wifi_enabled: true,
            wifi_status: "connected".into(),
            network_strength: 85,
            ..Default::default()
        };
        assert_eq!(snap.material_symbol(), "signal_wifi_4_bar");
        snap.network_strength = 60;
        assert_eq!(snap.material_symbol(), "network_wifi_3_bar");
        snap.ethernet = true;
        assert_eq!(snap.material_symbol(), "lan");
        snap.ethernet = false;
        snap.wifi_status = "disabled".into();
        assert_eq!(snap.material_symbol(), "signal_wifi_off");
    }

    #[test]
    fn security_and_ip_helpers_work() {
        assert_eq!(format_ap_security(1, 0, 0x100), "WPA2");
        assert_eq!(format_ap_security(1, 0, 0x200), "WPA2/WPA3-EAP");
        assert_eq!(format_ap_security(1, 1, 0), "WPA");
        assert_eq!(format_ap_security(1, 0, 0), "WEP");
        assert_eq!(format_ap_security(0, 0, 0), "");
        assert!(is_valid_ip_string("203.0.113.42"));
        assert!(is_valid_ip_string("2001:db8::1"));
        assert!(!is_valid_ip_string("not-an-ip!"));
    }
}
