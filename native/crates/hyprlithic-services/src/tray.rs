use async_channel::{Receiver, Sender};
use futures_lite::future::block_on;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, interface};
use zvariant::{OwnedValue, Structure, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SniStatus {
    Passive,
    #[default]
    Active,
    NeedsAttention,
}

impl SniStatus {
    pub fn from_sni(s: &str) -> Self {
        match s {
            "Passive" => SniStatus::Passive,
            "NeedsAttention" => SniStatus::NeedsAttention,
            _ => SniStatus::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SniCategory {
    #[default]
    ApplicationStatus,
    Communications,
    SystemServices,
    Hardware,
}

impl SniCategory {
    pub fn from_sni(s: &str) -> Self {
        match s {
            "Communications" => SniCategory::Communications,
            "SystemServices" => SniCategory::SystemServices,
            "Hardware" => SniCategory::Hardware,
            _ => SniCategory::ApplicationStatus,
        }
    }
}

/// Decoded RGBA8 bitmap extracted from SNI `IconPixmap` (network byte order ARGB32).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SniPixmap {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

/// Converts SNI network-endian ARGB32 bytes into straight RGBA8 bytes.
pub fn argb_to_rgba(width: i32, height: i32, argb: &[u8]) -> Option<SniPixmap> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if argb.len() != expected {
        return None;
    }
    let mut rgba = Vec::with_capacity(expected);
    for px in argb.chunks_exact(4) {
        let (a, r, g, b) = (px[0], px[1], px[2], px[3]);
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    Some(SniPixmap { width, height, rgba })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SniTooltip {
    pub icon_name: String,
    pub title: String,
    pub description: String,
}

/// StatusNotifierItem metadata snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub bus_name: String,
    pub object_path: String,
    pub id: String,
    pub category: SniCategory,
    pub title: String,
    pub status: SniStatus,
    pub icon_name: String,
    pub icon_pixmap: Option<SniPixmap>,
    pub attention_icon_name: String,
    pub overlay_icon_name: String,
    pub tooltip: SniTooltip,
    pub menu_path: Option<String>,
    pub item_is_menu: bool,
}

impl TrayItem {
    pub fn key(&self) -> String {
        if !self.id.is_empty() {
            self.id.clone()
        } else {
            self.bus_name.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DBusMenuToggleType {
    #[default]
    None,
    Checkmark,
    Radio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DBusMenuToggleState {
    #[default]
    Unchecked,
    Checked,
    Indeterminate,
}

/// Parsed node from `com.canonical.dbusmenu.GetLayout`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DBusMenuItem {
    pub id: i32,
    pub is_separator: bool,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub icon_name: String,
    pub toggle_type: DBusMenuToggleType,
    pub toggle_state: DBusMenuToggleState,
    pub has_submenu: bool,
    pub shortcut: Vec<Vec<String>>,
    pub children: Vec<DBusMenuItem>,
}

/// Parses a `com.canonical.dbusmenu` `(ia{sv}av)` layout node recursively.
pub fn parse_dbusmenu_node(value: &Value<'_>) -> Option<DBusMenuItem> {
    let structure = match value {
        Value::Structure(s) => s,
        _ => return None,
    };
    let fields = structure.fields();
    if fields.len() < 3 {
        return None;
    }
    let id = i32::try_from(&fields[0]).ok()?;
    let mut item = DBusMenuItem {
        id,
        enabled: true,
        visible: true,
        ..DBusMenuItem::default()
    };

    if let Value::Dict(dict) = &fields[1] {
        for (k, raw_v) in dict.iter() {
            let Ok(key) = <&str>::try_from(k) else {
                continue;
            };
            let v = match raw_v {
                Value::Value(boxed) => boxed.as_ref(),
                other => other,
            };
            match key {
                "type" => {
                    if let Ok(t) = <&str>::try_from(v) {
                        item.is_separator = t == "separator";
                    }
                }
                "label" => {
                    if let Ok(lbl) = <&str>::try_from(v) {
                        item.label = lbl.replace('_', "");
                    }
                }
                "enabled" => {
                    if let Ok(b) = bool::try_from(v) {
                        item.enabled = b;
                    }
                }
                "visible" => {
                    if let Ok(b) = bool::try_from(v) {
                        item.visible = b;
                    }
                }
                "icon-name" => {
                    if let Ok(ic) = <&str>::try_from(v) {
                        item.icon_name = ic.to_string();
                    }
                }
                "toggle-type" => {
                    if let Ok(tt) = <&str>::try_from(v) {
                        item.toggle_type = match tt {
                            "checkmark" => DBusMenuToggleType::Checkmark,
                            "radio" => DBusMenuToggleType::Radio,
                            _ => DBusMenuToggleType::None,
                        };
                    }
                }
                "toggle-state" => {
                    if let Ok(ts) = i32::try_from(v) {
                        item.toggle_state = match ts {
                            1 => DBusMenuToggleState::Checked,
                            0 => DBusMenuToggleState::Unchecked,
                            _ => DBusMenuToggleState::Indeterminate,
                        };
                    }
                }
                "children-display" => {
                    if let Ok(cd) = <&str>::try_from(v) {
                        item.has_submenu = cd == "submenu";
                    }
                }
                "shortcut" => {
                    if let Value::Array(outer) = v {
                        for chord in outer.iter() {
                            if let Value::Array(keys) = chord {
                                let kvec: Vec<String> = keys
                                    .iter()
                                    .filter_map(|x| <&str>::try_from(x).ok().map(str::to_string))
                                    .collect();
                                if !kvec.is_empty() {
                                    item.shortcut.push(kvec);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if let Value::Array(children) = &fields[2] {
        for child_val in children.iter() {
            let inner = match child_val {
                Value::Value(boxed) => boxed.as_ref(),
                other => other,
            };
            if let Some(parsed) = parse_dbusmenu_node(inner) {
                item.children.push(parsed);
            }
        }
    }

    Some(item)
}

/// Parses a `com.canonical.dbusmenu.GetLayout` reply `(u(ia{sv}av))`.
pub fn parse_dbusmenu_layout_tuple(layout: &OwnedValue) -> Option<DBusMenuItem> {
    let mut val: &Value<'_> = layout;
    while let Value::Value(inner) = val {
        val = inner.as_ref();
    }
    match val {
        Value::Structure(s) if s.fields().len() == 2 => parse_dbusmenu_node(&s.fields()[1]),
        other => parse_dbusmenu_node(other),
    }
}

/// Smart tray pinning & passive filtering matching `TrayService.qml` in `spec-sys.md`.
#[derive(Debug, Clone)]
pub struct TrayStore {
    pub smart_tray: bool,
    pub invert_pins: bool,
    pinned: BTreeSet<String>,
    items: Vec<TrayItem>,
}

impl Default for TrayStore {
    fn default() -> Self {
        Self {
            smart_tray: true,
            invert_pins: true,
            pinned: BTreeSet::new(),
            items: Vec::new(),
        }
    }
}

impl TrayStore {
    pub fn upsert(&mut self, item: TrayItem) {
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|i| i.bus_name == item.bus_name && i.object_path == item.object_path)
        {
            *existing = item;
        } else {
            self.items.push(item);
        }
    }

    pub fn remove(&mut self, service: &str) {
        self.items
            .retain(|i| i.bus_name != service && format!("{}{}", i.bus_name, i.object_path) != service);
    }

    pub fn all_items(&self) -> &[TrayItem] {
        &self.items
    }

    pub fn pin(&mut self, item_id: &str) {
        self.pinned.insert(item_id.to_string());
    }

    pub fn unpin(&mut self, item_id: &str) {
        self.pinned.remove(item_id);
    }

    pub fn is_pinned(&self, item_id: &str) -> bool {
        self.pinned.contains(item_id)
    }

    pub fn toggle_pin(&mut self, item_id: &str) -> bool {
        if self.pinned.remove(item_id) {
            false
        } else {
            self.pinned.insert(item_id.to_string());
            true
        }
    }

    pub fn pinned_items(&self) -> Vec<&TrayItem> {
        self.items
            .iter()
            .filter(|i| self.visible(i) && self.is_pinned(&i.key()) != self.invert_pins)
            .collect()
    }

    pub fn unpinned_items(&self) -> Vec<&TrayItem> {
        self.items
            .iter()
            .filter(|i| self.visible(i) && self.is_pinned(&i.key()) == self.invert_pins)
            .collect()
    }

    fn visible(&self, item: &TrayItem) -> bool {
        !self.smart_tray || item.status != SniStatus::Passive
    }
}

/// Splits an SNI registration string into `(bus_name, object_path)`.
pub fn split_sni_service(service: &str) -> (String, String) {
    if service.starts_with('/') {
        (String::new(), service.to_string())
    } else if let Some(idx) = service.find('/') {
        (service[..idx].to_string(), service[idx..].to_string())
    } else {
        (service.to_string(), "/StatusNotifierItem".to_string())
    }
}

/// Events emitted by the `StatusNotifierWatcher` D-Bus service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayWatcherEvent {
    ItemRegistered(String),
    ItemUnregistered(String),
    HostRegistered,
}

#[derive(Default)]
struct WatcherState {
    items: Vec<String>,
    hosts: Vec<String>,
}

struct StatusNotifierWatcherIface {
    state: Arc<Mutex<WatcherState>>,
    event_tx: Sender<TrayWatcherEvent>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcherIface {
    async fn register_status_notifier_item(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        service: String,
    ) -> zbus::fdo::Result<()> {
        let entry = if service.starts_with('/') {
            let sender = header
                .sender()
                .map(|s| s.to_string())
                .unwrap_or_default();
            format!("{sender}{service}")
        } else {
            service
        };

        let inserted = {
            let mut st = self.state.lock().expect("watcher state poisoned");
            if !st.items.contains(&entry) {
                st.items.push(entry.clone());
                true
            } else {
                false
            }
        };
        if inserted {
            let _ = Self::status_notifier_item_registered(&emitter, &entry).await;
            let _ = self.event_tx.try_send(TrayWatcherEvent::ItemRegistered(entry));
        }
        Ok(())
    }

    async fn register_status_notifier_host(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        service: String,
    ) -> zbus::fdo::Result<()> {
        {
            let mut st = self.state.lock().expect("watcher state poisoned");
            if !st.hosts.contains(&service) {
                st.hosts.push(service);
            }
        }
        let _ = Self::status_notifier_host_registered(&emitter).await;
        let _ = self.event_tx.try_send(TrayWatcherEvent::HostRegistered);
        Ok(())
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.state
            .lock()
            .map(|st| st.items.clone())
            .unwrap_or_default()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.state
            .lock()
            .map(|st| !st.hosts.is_empty())
            .unwrap_or(false)
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Fetches a `StatusNotifierItem` over an active session D-Bus connection.
pub async fn fetch_sni_item(conn: &Connection, bus_name: &str, object_path: &str) -> Result<TrayItem, String> {
    let proxy = zbus::Proxy::new(conn, bus_name, object_path, "org.kde.StatusNotifierItem")
        .await
        .map_err(|e| format!("SNI proxy failed: {e}"))?;

    let id: String = proxy.get_property("Id").await.unwrap_or_default();
    let title: String = proxy.get_property("Title").await.unwrap_or_default();
    let status: String = proxy.get_property("Status").await.unwrap_or_default();
    let category: String = proxy.get_property("Category").await.unwrap_or_default();
    let icon_name: String = proxy.get_property("IconName").await.unwrap_or_default();
    let attention_icon_name: String = proxy.get_property("AttentionIconName").await.unwrap_or_default();
    let overlay_icon_name: String = proxy.get_property("OverlayIconName").await.unwrap_or_default();
    let item_is_menu: bool = proxy.get_property("ItemIsMenu").await.unwrap_or(false);
    let menu_path = proxy
        .get_property::<zvariant::OwnedObjectPath>("Menu")
        .await
        .ok()
        .map(|p| p.to_string())
        .filter(|s| !s.is_empty() && s != "/");

    let icon_pixmap = proxy
        .get_property::<Vec<(i32, i32, Vec<u8>)>>("IconPixmap")
        .await
        .ok()
        .and_then(|list| {
            list.into_iter()
                .max_by_key(|(w, h, _)| w.saturating_mul(*h))
                .and_then(|(w, h, bytes)| argb_to_rgba(w, h, &bytes))
        });

    let tooltip = proxy
        .get_property::<(String, Vec<(i32, i32, Vec<u8>)>, String, String)>("ToolTip")
        .await
        .map(|(ic, _, t, desc)| SniTooltip {
            icon_name: ic,
            title: t,
            description: desc,
        })
        .unwrap_or_default();

    Ok(TrayItem {
        bus_name: bus_name.to_string(),
        object_path: object_path.to_string(),
        id,
        category: SniCategory::from_sni(&category),
        title,
        status: SniStatus::from_sni(&status),
        icon_name,
        icon_pixmap,
        attention_icon_name,
        overlay_icon_name,
        tooltip,
        menu_path,
        item_is_menu,
    })
}

/// Fetches and parses a `com.canonical.dbusmenu` tree via `GetLayout(0, -1, [])`.
pub async fn fetch_dbusmenu(
    conn: &Connection,
    bus_name: &str,
    menu_path: &str,
) -> Result<DBusMenuItem, String> {
    let reply = conn
        .call_method(
            Some(bus_name),
            menu_path,
            Some("com.canonical.dbusmenu"),
            "GetLayout",
            &(0i32, -1i32, Vec::<String>::new()),
        )
        .await
        .map_err(|e| format!("DBusMenu GetLayout failed: {e}"))?;
    let body: (u32, OwnedValue) = reply
        .body()
        .deserialize()
        .map_err(|e| format!("DBusMenu deserialize failed: {e}"))?;
    parse_dbusmenu_layout_tuple(&body.1)
        .ok_or_else(|| "failed to parse DBusMenu layout tree".to_string())
}

/// Sends a `com.canonical.dbusmenu.Event` (`"clicked"`, `"hovered"`, etc.).
pub async fn send_dbusmenu_event(
    conn: &Connection,
    bus_name: &str,
    menu_path: &str,
    item_id: i32,
    event_id: &str,
) -> Result<(), String> {
    conn.call_method(
        Some(bus_name),
        menu_path,
        Some("com.canonical.dbusmenu"),
        "Event",
        &(item_id, event_id, Value::new(0i32), 0u32),
    )
    .await
    .map_err(|e| format!("DBusMenu Event failed: {e}"))?;
    Ok(())
}

/// Invokes `org.kde.StatusNotifierItem.Activate(x, y)`.
pub async fn sni_activate(conn: &Connection, bus_name: &str, object_path: &str, x: i32, y: i32) -> Result<(), String> {
    conn.call_method(
        Some(bus_name),
        object_path,
        Some("org.kde.StatusNotifierItem"),
        "Activate",
        &(x, y),
    )
    .await
    .map_err(|e| format!("SNI Activate failed: {e}"))?;
    Ok(())
}

/// Invokes `org.kde.StatusNotifierItem.SecondaryActivate(x, y)`.
pub async fn sni_secondary_activate(conn: &Connection, bus_name: &str, object_path: &str, x: i32, y: i32) -> Result<(), String> {
    conn.call_method(
        Some(bus_name),
        object_path,
        Some("org.kde.StatusNotifierItem"),
        "SecondaryActivate",
        &(x, y),
    )
    .await
    .map_err(|e| format!("SNI SecondaryActivate failed: {e}"))?;
    Ok(())
}

/// Invokes `org.kde.StatusNotifierItem.ContextMenu(x, y)`.
pub async fn sni_context_menu(conn: &Connection, bus_name: &str, object_path: &str, x: i32, y: i32) -> Result<(), String> {
    conn.call_method(
        Some(bus_name),
        object_path,
        Some("org.kde.StatusNotifierItem"),
        "ContextMenu",
        &(x, y),
    )
    .await
    .map_err(|e| format!("SNI ContextMenu failed: {e}"))?;
    Ok(())
}

/// Invokes `org.kde.StatusNotifierItem.Scroll(delta, orientation)` (`"vertical"` or `"horizontal"`).
pub async fn sni_scroll(
    conn: &Connection,
    bus_name: &str,
    object_path: &str,
    delta: i32,
    orientation: &str,
) -> Result<(), String> {
    conn.call_method(
        Some(bus_name),
        object_path,
        Some("org.kde.StatusNotifierItem"),
        "Scroll",
        &(delta, orientation),
    )
    .await
    .map_err(|e| format!("SNI Scroll failed: {e}"))?;
    Ok(())
}

/// Runs the `org.kde.StatusNotifierWatcher` D-Bus daemon on a dedicated async-io thread.
pub fn start_status_notifier_watcher() -> Result<(Receiver<TrayWatcherEvent>, JoinHandle<()>), String> {
    let (event_tx, event_rx) = async_channel::bounded(128);
    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

    let handle = thread::Builder::new()
        .name("hl-sni-watcher".into())
        .spawn(move || {
            let res = block_on(async move {
                let conn = Connection::session()
                    .await
                    .map_err(|e| format!("session bus failed: {e}"))?;
                let watcher = StatusNotifierWatcherIface {
                    state: Arc::new(Mutex::new(WatcherState::default())),
                    event_tx,
                };
                conn.object_server()
                    .at("/StatusNotifierWatcher", watcher)
                    .await
                    .map_err(|e| format!("failed to export StatusNotifierWatcher: {e}"))?;
                conn.request_name("org.kde.StatusNotifierWatcher")
                    .await
                    .map_err(|e| format!("failed to claim StatusNotifierWatcher: {e}"))?;
                let _ = ready_tx.send(Ok(()));
                // Keep serving until process exits.
                let (_drop_tx, drop_rx) = async_channel::bounded::<()>(1);
                let _ = drop_rx.recv().await;
                Ok::<(), String>(())
            });
            if let Err(e) = res {
                let _ = e;
            }
        })
        .map_err(|e| format!("failed to spawn SNI watcher thread: {e}"))?;

    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => Ok((event_rx, handle)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("timed out starting StatusNotifierWatcher".to_string()),
    }
}

/// Helper to build a synthetic `DBusMenu` `(ia{sv}av)` value (re-exported for tests).
pub fn build_test_menu_structure() -> OwnedValue {
    let mut child_props: HashMap<String, Value<'_>> = HashMap::new();
    child_props.insert("label".into(), Value::from("_Quit"));
    child_props.insert("enabled".into(), Value::from(true));
    child_props.insert("visible".into(), Value::from(true));
    child_props.insert("toggle-type".into(), Value::from("checkmark"));
    child_props.insert("toggle-state".into(), Value::from(1i32));
    let child = Structure::from((2i32, child_props, Vec::<Value<'_>>::new()));

    let mut root_props: HashMap<String, Value<'_>> = HashMap::new();
    root_props.insert("children-display".into(), Value::from("submenu"));
    let root = Structure::from((0i32, root_props, vec![Value::from(child)]));
    let owned: Value<'_> = Value::from(root);
    owned.try_to_owned().expect("owned menu value")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_argb_pixmap_to_rgba() {
        let argb = [255u8, 10, 20, 30];
        let pix = argb_to_rgba(1, 1, &argb).expect("convert");
        assert_eq!(pix.rgba, vec![10, 20, 30, 255]);
        assert!(argb_to_rgba(2, 2, &argb).is_none());
    }

    #[test]
    fn parses_dbusmenu_tree_recursively() {
        let val = build_test_menu_structure();
        let tree = parse_dbusmenu_layout_tuple(&val).expect("parse dbusmenu");
        assert_eq!(tree.id, 0);
        assert!(tree.has_submenu);
        assert_eq!(tree.children.len(), 1);
        let c = &tree.children[0];
        assert_eq!(c.id, 2);
        assert_eq!(c.label, "Quit");
        assert_eq!(c.toggle_type, DBusMenuToggleType::Checkmark);
        assert_eq!(c.toggle_state, DBusMenuToggleState::Checked);
    }

    #[test]
    fn tray_store_filters_passive_and_handles_pins() {
        let mut store = TrayStore::default();
        store.upsert(TrayItem {
            bus_name: ":1.10".into(),
            object_path: "/StatusNotifierItem".into(),
            id: "passive-app".into(),
            category: SniCategory::ApplicationStatus,
            title: "P".into(),
            status: SniStatus::Passive,
            icon_name: String::new(),
            icon_pixmap: None,
            attention_icon_name: String::new(),
            overlay_icon_name: String::new(),
            tooltip: SniTooltip::default(),
            menu_path: None,
            item_is_menu: false,
        });
        store.upsert(TrayItem {
            bus_name: ":1.11".into(),
            object_path: "/StatusNotifierItem".into(),
            id: "discord".into(),
            category: SniCategory::Communications,
            title: "Discord".into(),
            status: SniStatus::Active,
            icon_name: "discord".into(),
            icon_pixmap: None,
            attention_icon_name: String::new(),
            overlay_icon_name: String::new(),
            tooltip: SniTooltip::default(),
            menu_path: Some("/MenuBar".into()),
            item_is_menu: false,
        });
        assert_eq!(store.pinned_items().len(), 1); // invert_pins = true
        store.pin("discord");
        assert_eq!(store.unpinned_items().len(), 1);
        assert_eq!(split_sni_service(":1.42/org/ayatana/item"), (":1.42".into(), "/org/ayatana/item".into()));
    }
}
