use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

use crate::util::run_cmd_timeout;
use crate::w2_network::{
    NM_ACTIVE_CONN_IFACE, NM_BUS, NM_CONN_IFACE, NM_IFACE, NM_PATH, NM_SETTINGS_IFACE,
    NM_SETTINGS_PATH,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnProfile {
    pub name: String,
    pub uuid: String,
    pub conn_type: String,
    pub object_path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnSnapshot {
    pub profiles: Vec<VpnProfile>,
    pub active_uuids: Vec<String>,
    pub selected_uuid: String,
}

impl VpnSnapshot {
    pub fn available(&self) -> bool {
        !self.profiles.is_empty()
    }

    pub fn active_profile(&self) -> Option<&VpnProfile> {
        self.profiles
            .iter()
            .find(|p| self.active_uuids.contains(&p.uuid))
    }

    pub fn selected_profile(&self) -> Option<&VpnProfile> {
        self.active_profile()
            .or_else(|| self.profiles.iter().find(|p| p.uuid == self.selected_uuid))
            .or_else(|| self.profiles.first())
    }

    pub fn connected(&self) -> bool {
        self.active_profile().is_some()
    }
}

/// Escaped colon splitter matching `Vpn.qml`'s `splitFields`.
pub fn split_nmcli_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                current.push(next);
            }
        } else if ch == ':' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}

/// Parses `nmcli -t -f NAME,UUID,TYPE connection show; echo :::ACTIVE; nmcli -t -f UUID connection show --active`.
pub fn parse_nmcli_vpn_output(raw: &str) -> VpnSnapshot {
    let mut parts = raw.split(":::ACTIVE");
    let conn_part = parts.next().unwrap_or("");
    let active_part = parts.next().unwrap_or("");

    let mut profiles = Vec::new();
    for line in conn_part.lines() {
        let fields = split_nmcli_fields(line);
        if fields.len() < 3 {
            continue;
        }
        if fields[2] == "vpn" || fields[2] == "wireguard" {
            profiles.push(VpnProfile {
                name: fields[0].clone(),
                uuid: fields[1].clone(),
                conn_type: fields[2].clone(),
                object_path: String::new(),
            });
        }
    }

    let active_uuids = active_part
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    VpnSnapshot {
        profiles,
        active_uuids,
        selected_uuid: String::new(),
    }
}

/// Queries VPN and WireGuard connections directly over NetworkManager D-Bus.
pub fn query_vpn_snapshot() -> Result<VpnSnapshot, String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let settings = Proxy::new(&conn, NM_BUS, NM_SETTINGS_PATH, NM_SETTINGS_IFACE)
        .map_err(|e| format!("NM settings proxy error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;

    let paths: Vec<OwnedObjectPath> = settings
        .call("ListConnections", &())
        .map_err(|e| format!("ListConnections failed: {e}"))?;

    let mut profiles = Vec::new();
    for path in paths {
        let Ok(cp) = Proxy::new(&conn, NM_BUS, path.as_str(), NM_CONN_IFACE) else {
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
        let conn_type = conn_sec
            .get("type")
            .and_then(|v| <&str>::try_from(v).ok())
            .unwrap_or("");
        if conn_type != "vpn" && conn_type != "wireguard" {
            continue;
        }
        let name = conn_sec
            .get("id")
            .and_then(|v| <&str>::try_from(v).ok())
            .unwrap_or("")
            .to_string();
        let uuid = conn_sec
            .get("uuid")
            .and_then(|v| <&str>::try_from(v).ok())
            .unwrap_or("")
            .to_string();
        profiles.push(VpnProfile {
            name,
            uuid,
            conn_type: conn_type.to_string(),
            object_path: path.as_str().to_string(),
        });
    }

    let active_paths: Vec<OwnedObjectPath> = nm.get_property("ActiveConnections").unwrap_or_default();
    let mut active_uuids = Vec::new();
    for ap in active_paths {
        let Ok(ac) = Proxy::new(&conn, NM_BUS, ap.as_str(), NM_ACTIVE_CONN_IFACE) else {
            continue;
        };
        if let Ok(uuid) = ac.get_property::<String>("Uuid")
            && !uuid.is_empty()
        {
            active_uuids.push(uuid);
        }
    }

    Ok(VpnSnapshot {
        profiles,
        active_uuids,
        selected_uuid: String::new(),
    })
}

/// Activates a VPN profile by UUID via NM D-Bus.
pub fn connect_vpn(uuid: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let settings = Proxy::new(&conn, NM_BUS, NM_SETTINGS_PATH, NM_SETTINGS_IFACE)
        .map_err(|e| format!("NM settings proxy error: {e}"))?;
    let conn_path: OwnedObjectPath = settings
        .call("GetConnectionByUuid", &(uuid,))
        .map_err(|e| format!("GetConnectionByUuid failed: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;
    let root = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
    let _active: OwnedObjectPath = nm
        .call("ActivateConnection", &(conn_path.as_ref(), root.clone(), root))
        .map_err(|e| format!("ActivateConnection failed: {e}"))?;
    Ok(())
}

/// Deactivates an active VPN profile by UUID via NM D-Bus.
pub fn disconnect_vpn(uuid: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let nm = Proxy::new(&conn, NM_BUS, NM_PATH, NM_IFACE)
        .map_err(|e| format!("NM proxy error: {e}"))?;
    let active_paths: Vec<OwnedObjectPath> = nm
        .get_property("ActiveConnections")
        .map_err(|e| format!("get ActiveConnections failed: {e}"))?;
    for ap in active_paths {
        let Ok(ac) = Proxy::new(&conn, NM_BUS, ap.as_str(), NM_ACTIVE_CONN_IFACE) else {
            continue;
        };
        if let Ok(u) = ac.get_property::<String>("Uuid")
            && u == uuid
        {
            nm.call_noreply("DeactivateConnection", &(ap.as_ref(),))
                .map_err(|e| format!("DeactivateConnection failed: {e}"))?;
            return Ok(());
        }
    }
    Err(format!("VPN connection {uuid} is not active"))
}

/// Toggles the selected or first available VPN profile.
pub fn toggle_vpn(selected_uuid: Option<&str>) -> Result<bool, String> {
    let snap = query_vpn_snapshot()?;
    if let Some(active) = snap.active_profile() {
        disconnect_vpn(&active.uuid)?;
        return Ok(false);
    }
    let target = selected_uuid
        .and_then(|id| snap.profiles.iter().find(|p| p.uuid == id))
        .or_else(|| snap.profiles.first())
        .ok_or_else(|| "no VPN profiles configured".to_string())?;
    connect_vpn(&target.uuid)?;
    Ok(true)
}

/// Deletes a VPN connection profile by UUID via NM D-Bus.
pub fn remove_vpn(uuid: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let settings = Proxy::new(&conn, NM_BUS, NM_SETTINGS_PATH, NM_SETTINGS_IFACE)
        .map_err(|e| format!("NM settings proxy error: {e}"))?;
    let conn_path: OwnedObjectPath = settings
        .call("GetConnectionByUuid", &(uuid,))
        .map_err(|e| format!("GetConnectionByUuid failed: {e}"))?;
    let cp = Proxy::new(&conn, NM_BUS, conn_path.as_str(), NM_CONN_IFACE)
        .map_err(|e| format!("connection proxy error: {e}"))?;
    cp.call_noreply("Delete", &())
        .map_err(|e| format!("Delete failed: {e}"))
}

/// Imports an `.ovpn` or WireGuard `.conf` file via bounded `nmcli`.
pub fn import_vpn_file(path: &str) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("empty VPN config path".to_string());
    }
    let kind = if trimmed.to_ascii_lowercase().ends_with(".ovpn") {
        "openvpn"
    } else {
        "wireguard"
    };
    let out = run_cmd_timeout(
        "nmcli",
        &["connection", "import", "type", kind, "file", trimmed],
        None,
        Duration::from_secs(15),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(out.stderr.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nmcli_vpn_output_with_escaped_colons() {
        let raw = "\
Work\\:EU:1111-2222:wireguard
Home-WiFi:3333-4444:802-11-wireless
CorpVPN:5555-6666:vpn
:::ACTIVE
1111-2222
3333-4444
";
        let snap = parse_nmcli_vpn_output(raw);
        assert_eq!(snap.profiles.len(), 2);
        assert_eq!(snap.profiles[0].name, "Work:EU");
        assert_eq!(snap.profiles[0].conn_type, "wireguard");
        assert_eq!(snap.profiles[1].name, "CorpVPN");
        assert!(snap.connected());
        assert_eq!(
            snap.active_profile().map(|p| p.uuid.as_str()),
            Some("1111-2222")
        );
    }
}
