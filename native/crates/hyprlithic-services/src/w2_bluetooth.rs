use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

pub const BLUEZ_BUS: &str = "org.bluez";
pub const BLUEZ_ROOT: &str = "/";
pub const OBJECT_MANAGER_IFACE: &str = "org.freedesktop.DBus.ObjectManager";
pub const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
pub const DEVICE_IFACE: &str = "org.bluez.Device1";
pub const BATTERY_IFACE: &str = "org.bluez.Battery1";

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BluetoothAdapter {
    pub path: String,
    pub address: String,
    pub alias: String,
    pub powered: bool,
    pub discovering: bool,
    pub pairable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BluetoothDevice {
    pub path: String,
    pub adapter_path: String,
    pub address: String,
    pub name: String,
    pub icon: String,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

impl BluetoothDevice {
    /// Matches `BluetoothStatus.qml`: Battery1 is only exported while connected.
    pub fn is_effectively_connected(&self) -> bool {
        self.connected || self.battery.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BluetoothSnapshot {
    pub available: bool,
    pub enabled: bool,
    pub discovering: bool,
    pub adapters: Vec<BluetoothAdapter>,
    pub connected_devices: Vec<BluetoothDevice>,
    pub paired_disconnected: Vec<BluetoothDevice>,
    pub unpaired_devices: Vec<BluetoothDevice>,
}

impl BluetoothSnapshot {
    pub fn friendly_device_list(&self) -> Vec<&BluetoothDevice> {
        self.connected_devices
            .iter()
            .chain(self.paired_disconnected.iter())
            .chain(self.unpaired_devices.iter())
            .collect()
    }

    pub fn primary_connected_device(&self) -> Option<&BluetoothDevice> {
        self.connected_devices.first()
    }

    pub fn primary_battery_device(&self) -> Option<&BluetoothDevice> {
        if let Some(d) = self.primary_connected_device()
            && d.battery.is_some()
        {
            return Some(d);
        }
        self.connected_devices.iter().find(|d| d.battery.is_some())
    }
}

/// Detects dash- or colon-separated MAC names so meaningful names sort first.
pub fn looks_like_mac(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() != 17 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i % 3 == 2 {
            if b != b'-' && b != b':' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Sorts devices matching `BluetoothStatus.qml`: meaningful names before MAC addresses,
/// then case-insensitive alphabetical order.
pub fn sort_devices(devices: &mut [BluetoothDevice]) {
    devices.sort_by(|a, b| {
        let a_mac = looks_like_mac(&a.name);
        let b_mac = looks_like_mac(&b.name);
        match (a_mac, b_mac) {
            (false, true) => std::cmp::Ordering::Less,
            (true, false) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });
}

/// Parses BlueZ `ObjectManager.GetManagedObjects` output into a `BluetoothSnapshot`.
pub fn parse_managed_objects(objects: &ManagedObjects) -> BluetoothSnapshot {
    let mut adapters = Vec::new();
    let mut devices = Vec::new();

    for (path, ifaces) in objects {
        if let Some(props) = ifaces.get(ADAPTER_IFACE) {
            adapters.push(BluetoothAdapter {
                path: path.as_str().to_string(),
                address: get_str(props, "Address"),
                alias: get_str(props, "Alias"),
                powered: get_bool(props, "Powered"),
                discovering: get_bool(props, "Discovering"),
                pairable: get_bool(props, "Pairable"),
            });
        }
        if let Some(props) = ifaces.get(DEVICE_IFACE) {
            let address = get_str(props, "Address");
            let alias = get_str(props, "Alias");
            let raw_name = get_str(props, "Name");
            let name = if !alias.is_empty() {
                alias
            } else if !raw_name.is_empty() {
                raw_name
            } else {
                address.clone()
            };
            let adapter_path = props
                .get("Adapter")
                .and_then(|v| <&ObjectPath<'_>>::try_from(v).ok())
                .map(|p| p.to_string())
                .unwrap_or_default();
            let battery = ifaces
                .get(BATTERY_IFACE)
                .and_then(|bp| bp.get("Percentage"))
                .and_then(|v| u8::try_from(v).ok());

            devices.push(BluetoothDevice {
                path: path.as_str().to_string(),
                adapter_path,
                address,
                name,
                icon: get_str(props, "Icon"),
                paired: get_bool(props, "Paired"),
                trusted: get_bool(props, "Trusted"),
                connected: get_bool(props, "Connected"),
                battery,
            });
        }
    }

    adapters.sort_by(|a, b| a.path.cmp(&b.path));
    partition_snapshot(adapters, devices)
}

pub fn partition_snapshot(
    adapters: Vec<BluetoothAdapter>,
    devices: Vec<BluetoothDevice>,
) -> BluetoothSnapshot {
    let available = !adapters.is_empty();
    let enabled = adapters.first().map(|a| a.powered).unwrap_or(false);
    let discovering = adapters.iter().any(|a| a.discovering);

    let mut connected_devices = Vec::new();
    let mut paired_disconnected = Vec::new();
    let mut unpaired_devices = Vec::new();

    for dev in devices {
        if dev.is_effectively_connected() {
            connected_devices.push(dev);
        } else if dev.paired {
            paired_disconnected.push(dev);
        } else {
            unpaired_devices.push(dev);
        }
    }

    sort_devices(&mut connected_devices);
    sort_devices(&mut paired_disconnected);
    sort_devices(&mut unpaired_devices);

    BluetoothSnapshot {
        available,
        enabled,
        discovering,
        adapters,
        connected_devices,
        paired_disconnected,
        unpaired_devices,
    }
}

fn get_str(props: &HashMap<String, OwnedValue>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
        .to_string()
}

fn get_bool(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
    props
        .get(key)
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

/// Queries BlueZ over the system D-Bus for adapters and devices.
pub fn query_bluetooth_snapshot() -> Result<BluetoothSnapshot, String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let om = Proxy::new(&conn, BLUEZ_BUS, BLUEZ_ROOT, OBJECT_MANAGER_IFACE)
        .map_err(|e| format!("bluez ObjectManager proxy error: {e}"))?;
    let objects: ManagedObjects = om
        .call("GetManagedObjects", &())
        .map_err(|e| format!("GetManagedObjects failed: {e}"))?;
    Ok(parse_managed_objects(&objects))
}

fn default_adapter_path(conn: &Connection) -> Result<String, String> {
    let om = Proxy::new(conn, BLUEZ_BUS, BLUEZ_ROOT, OBJECT_MANAGER_IFACE)
        .map_err(|e| format!("bluez proxy error: {e}"))?;
    let objects: ManagedObjects = om
        .call("GetManagedObjects", &())
        .map_err(|e| format!("GetManagedObjects failed: {e}"))?;
    objects
        .into_iter()
        .find(|(_, ifaces)| ifaces.contains_key(ADAPTER_IFACE))
        .map(|(p, _)| p.as_str().to_string())
        .ok_or_else(|| "no Bluetooth adapter found".to_string())
}

pub fn set_adapter_power(powered: bool) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let adapter_path = default_adapter_path(&conn)?;
    let adapter = Proxy::new(&conn, BLUEZ_BUS, adapter_path.as_str(), ADAPTER_IFACE)
        .map_err(|e| format!("adapter proxy error: {e}"))?;
    adapter
        .set_property("Powered", powered)
        .map_err(|e| format!("set Powered failed: {e}"))
}

pub fn toggle_power() -> Result<bool, String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let adapter_path = default_adapter_path(&conn)?;
    let adapter = Proxy::new(&conn, BLUEZ_BUS, adapter_path.as_str(), ADAPTER_IFACE)
        .map_err(|e| format!("adapter proxy error: {e}"))?;
    let current: bool = adapter.get_property("Powered").unwrap_or(false);
    let next = !current;
    adapter
        .set_property("Powered", next)
        .map_err(|e| format!("set Powered failed: {e}"))?;
    Ok(next)
}

pub fn start_discovery() -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let adapter_path = default_adapter_path(&conn)?;
    let adapter = Proxy::new(&conn, BLUEZ_BUS, adapter_path.as_str(), ADAPTER_IFACE)
        .map_err(|e| format!("adapter proxy error: {e}"))?;
    adapter
        .call_noreply("StartDiscovery", &())
        .map_err(|e| format!("StartDiscovery failed: {e}"))
}

pub fn stop_discovery() -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let adapter_path = default_adapter_path(&conn)?;
    let adapter = Proxy::new(&conn, BLUEZ_BUS, adapter_path.as_str(), ADAPTER_IFACE)
        .map_err(|e| format!("adapter proxy error: {e}"))?;
    adapter
        .call_noreply("StopDiscovery", &())
        .map_err(|e| format!("StopDiscovery failed: {e}"))
}

pub fn connect_device(device_path: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let dev = Proxy::new(&conn, BLUEZ_BUS, device_path, DEVICE_IFACE)
        .map_err(|e| format!("device proxy error: {e}"))?;
    dev.call_noreply("Connect", &())
        .map_err(|e| format!("Connect failed: {e}"))
}

pub fn disconnect_device(device_path: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let dev = Proxy::new(&conn, BLUEZ_BUS, device_path, DEVICE_IFACE)
        .map_err(|e| format!("device proxy error: {e}"))?;
    dev.call_noreply("Disconnect", &())
        .map_err(|e| format!("Disconnect failed: {e}"))
}

pub fn pair_device(device_path: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let dev = Proxy::new(&conn, BLUEZ_BUS, device_path, DEVICE_IFACE)
        .map_err(|e| format!("device proxy error: {e}"))?;
    dev.call_noreply("Pair", &())
        .map_err(|e| format!("Pair failed: {e}"))?;
    let _ = dev.set_property("Trusted", true);
    Ok(())
}

pub fn remove_device(device_path: &str) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| format!("system bus error: {e}"))?;
    let adapter_path = default_adapter_path(&conn)?;
    let adapter = Proxy::new(&conn, BLUEZ_BUS, adapter_path.as_str(), ADAPTER_IFACE)
        .map_err(|e| format!("adapter proxy error: {e}"))?;
    let target = ObjectPath::try_from(device_path)
        .map_err(|e| format!("invalid device path: {e}"))?;
    adapter
        .call_noreply("RemoveDevice", &(target,))
        .map_err(|e| format!("RemoveDevice failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_dev(name: &str, paired: bool, connected: bool, battery: Option<u8>) -> BluetoothDevice {
        BluetoothDevice {
            path: format!("/org/bluez/hci0/dev_{name}"),
            adapter_path: "/org/bluez/hci0".into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
            name: name.into(),
            icon: "audio-headset".into(),
            paired,
            trusted: paired,
            connected,
            battery,
        }
    }

    #[test]
    fn partitions_and_sorts_like_qml() {
        let adapter = BluetoothAdapter {
            path: "/org/bluez/hci0".into(),
            address: "00:11:22:33:44:55".into(),
            alias: "Host".into(),
            powered: true,
            discovering: false,
            pairable: true,
        };
        let devices = vec![
            mk_dev("AA-BB-CC-DD-EE-01", false, false, None),
            mk_dev("Keyboard", false, false, None),
            mk_dev("Sony WH-1000XM5", true, false, Some(85)),
            mk_dev("Mouse", true, false, None),
            mk_dev("AirPods", true, true, Some(60)),
        ];

        let snap = partition_snapshot(vec![adapter], devices);
        assert!(snap.available);
        assert!(snap.enabled);
        assert_eq!(snap.connected_devices.len(), 2);
        assert_eq!(snap.connected_devices[0].name, "AirPods");
        assert_eq!(snap.connected_devices[1].name, "Sony WH-1000XM5");
        assert_eq!(snap.paired_disconnected.len(), 1);
        assert_eq!(snap.paired_disconnected[0].name, "Mouse");
        assert_eq!(snap.unpaired_devices[0].name, "Keyboard");
        assert_eq!(snap.unpaired_devices[1].name, "AA-BB-CC-DD-EE-01");
        assert_eq!(
            snap.primary_battery_device().map(|d| d.name.as_str()),
            Some("AirPods")
        );
    }

    #[test]
    fn mac_detection() {
        assert!(looks_like_mac("AA-BB-CC-DD-EE-FF"));
        assert!(looks_like_mac("01:23:45:67:89:ab"));
        assert!(!looks_like_mac("WH-1000XM5"));
        assert!(!looks_like_mac(""));
    }
}
