use crate::util::{atomic_write_file, now_unix_ms, xdg_cache_home};
use async_channel::{Receiver, Sender};
use futures_lite::future::block_on;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, interface};
use zvariant::OwnedValue;

/// Freedesktop notification capabilities advertised by Hyprlithic.
pub const NOTIFICATION_CAPABILITIES: &[&str] = &[
    "actions",
    "body",
    "body-hyperlinks",
    "body-images",
    "body-markup",
    "icon-static",
    "persistence",
];

pub const DEFAULT_NOTIFICATION_TIMEOUT_MS: i32 = 7_000;
pub const DEFAULT_MAX_HISTORY: usize = 200;

/// Freedesktop urgency levels (`hints["urgency"]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationUrgency {
    Low = 0,
    #[default]
    Normal = 1,
    Critical = 2,
}

impl NotificationUrgency {
    pub fn from_hint(val: u8) -> Self {
        match val {
            0 => NotificationUrgency::Low,
            2 => NotificationUrgency::Critical,
            _ => NotificationUrgency::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            NotificationUrgency::Low => "low",
            NotificationUrgency::Normal => "normal",
            NotificationUrgency::Critical => "critical",
        }
    }
}

/// D-Bus `NotificationClosed` reason codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum NotificationCloseReason {
    Expired = 1,
    DismissedByUser = 2,
    ClosedByCall = 3,
    Undefined = 4,
}

/// Notification action entry matching `notifications.json` schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationAction {
    pub identifier: String,
    pub text: String,
}

/// Persisted + live notification record matching `spec-sys.md` (`notifications.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotificationRecord {
    #[serde(rename = "notificationId")]
    pub id: u32,
    #[serde(default)]
    pub actions: Vec<NotificationAction>,
    #[serde(rename = "appIcon", default)]
    pub app_icon: String,
    #[serde(rename = "appName", default)]
    pub app_name: String,
    #[serde(rename = "desktopEntry", default)]
    pub desktop_entry: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub summary: String,
    /// UNIX epoch timestamp in milliseconds.
    pub time: i64,
    #[serde(default)]
    pub urgency: NotificationUrgency,
    #[serde(skip)]
    pub popup: bool,
    #[serde(skip)]
    pub is_transient: bool,
    #[serde(skip)]
    pub expire_timeout_ms: i32,
    #[serde(skip)]
    pub deadline_ms: Option<i64>,
    #[serde(skip)]
    pub read: bool,
}

/// Events emitted by the notification D-Bus server to UI consumers.
#[derive(Debug, Clone, PartialEq)]
pub enum NotificationEvent {
    Added(NotificationRecord),
    Closed { id: u32, reason: NotificationCloseReason },
    Updated,
}

/// Outbound D-Bus signals requested by UI actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationOutbound {
    InvokeAction { id: u32, action_key: String },
    Close { id: u32, reason: NotificationCloseReason },
}

/// Default JSON history path: `${XDG_CACHE_HOME}/notifications/notifications.json`.
pub fn default_history_path() -> PathBuf {
    xdg_cache_home().join("notifications/notifications.json")
}

/// Normalizes notification body text per `spec-sys.md` (Chromium link header + `<img>` spacing).
pub fn normalize_notification_body(raw: &str) -> String {
    let mut body = raw.to_string();
    if body.starts_with("<a ")
        && let Some(idx) = body.find("\n\n")
    {
        body = body[idx + 2..].to_string();
    }
    if body.contains("<img") && !body.contains("\n\n<img") {
        body = body.replace("<img", "\n\n<img");
    }
    body
}

/// Converts Freedesktop flat action slice `[id0, label0, id1, label1, ...]` into structs.
pub fn parse_action_pairs(raw: &[String]) -> Vec<NotificationAction> {
    raw.chunks_exact(2)
        .map(|pair| NotificationAction {
            identifier: pair[0].clone(),
            text: pair[1].clone(),
        })
        .collect()
}

/// In-memory notification store with atomic JSON persistence.
#[derive(Debug, Clone)]
pub struct NotificationStore {
    next_id: u32,
    default_timeout_ms: i32,
    max_history: usize,
    history_path: PathBuf,
    items: Vec<NotificationRecord>,
    pub silent: bool,
    pub popup_inhibited: bool,
}

impl Default for NotificationStore {
    fn default() -> Self {
        Self::new(default_history_path())
    }
}

impl NotificationStore {
    pub fn new(history_path: PathBuf) -> Self {
        Self {
            next_id: 1,
            default_timeout_ms: DEFAULT_NOTIFICATION_TIMEOUT_MS,
            max_history: DEFAULT_MAX_HISTORY,
            history_path,
            items: Vec::new(),
            silent: false,
            popup_inhibited: false,
        }
    }

    pub fn set_default_timeout_ms(&mut self, timeout_ms: i32) {
        self.default_timeout_ms = timeout_ms.max(0);
    }

    pub fn load_from_disk(&mut self) -> Result<usize, String> {
        if !self.history_path.is_file() {
            return Ok(0);
        }
        let raw = fs::read_to_string(&self.history_path)
            .map_err(|e| format!("failed to read {}: {e}", self.history_path.display()))?;
        let mut records: Vec<NotificationRecord> = serde_json::from_str(&raw)
            .map_err(|e| format!("failed to parse notification history JSON: {e}"))?;
        let mut max_id = 0u32;
        for rec in &mut records {
            rec.popup = false;
            rec.read = true;
            max_id = max_id.max(rec.id);
        }
        self.next_id = max_id.saturating_add(1).max(1);
        let count = records.len();
        self.items = records;
        Ok(count)
    }

    pub fn save_atomic(&self) -> Result<(), String> {
        let persistent: Vec<&NotificationRecord> =
            self.items.iter().filter(|n| !n.is_transient).collect();
        let bytes = serde_json::to_vec_pretty(&persistent)
            .map_err(|e| format!("failed to serialize notification history: {e}"))?;
        atomic_write_file(&self.history_path, &bytes, 0o600)
            .map_err(|e| format!("failed to write {}: {e}", self.history_path.display()))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn notify(
        &mut self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        desktop_entry: String,
        image: String,
        urgency: NotificationUrgency,
        is_transient: bool,
        expire_timeout: i32,
        now_ms: i64,
    ) -> NotificationRecord {
        let id = if replaces_id > 0 {
            replaces_id
        } else {
            let assigned = self.next_id;
            self.next_id = self.next_id.saturating_add(1).max(1);
            assigned
        };

        let effective_timeout = if expire_timeout < 0 {
            self.default_timeout_ms
        } else {
            expire_timeout
        };
        let deadline_ms = if effective_timeout > 0 {
            Some(now_ms.saturating_add(i64::from(effective_timeout)))
        } else {
            None
        };

        let show_popup = !self.silent && !self.popup_inhibited;
        let rec = NotificationRecord {
            id,
            actions: parse_action_pairs(&actions),
            app_icon,
            app_name,
            desktop_entry,
            body: normalize_notification_body(&body),
            image,
            summary,
            time: now_ms,
            urgency,
            popup: show_popup,
            is_transient,
            expire_timeout_ms: effective_timeout,
            deadline_ms: if show_popup { deadline_ms } else { None },
            read: false,
        };

        if replaces_id > 0 {
            self.items.retain(|n| n.id != replaces_id);
        }
        self.items.insert(0, rec.clone());
        if self.items.len() > self.max_history {
            self.items.truncate(self.max_history);
        }
        rec
    }

    pub fn list(&self) -> &[NotificationRecord] {
        &self.items
    }

    pub fn popup_list(&self) -> Vec<&NotificationRecord> {
        self.items.iter().filter(|n| n.popup).collect()
    }

    pub fn unread_count(&self) -> usize {
        self.items.iter().filter(|n| !n.read && !n.is_transient).count()
    }

    pub fn grouped_by_app(&self) -> Vec<(String, Vec<&NotificationRecord>)> {
        group_notifications(self.items.iter())
    }

    pub fn popup_grouped_by_app(&self) -> Vec<(String, Vec<&NotificationRecord>)> {
        group_notifications(self.items.iter().filter(|n| n.popup))
    }

    pub fn cancel_timeout(&mut self, id: u32) {
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id) {
            n.deadline_ms = None;
        }
    }

    pub fn timeout_notification(&mut self, id: u32) -> Option<NotificationCloseReason> {
        let idx = self.items.iter().position(|n| n.id == id)?;
        let transient = self.items[idx].is_transient;
        if transient {
            self.items.remove(idx);
        } else {
            self.items[idx].popup = false;
            self.items[idx].deadline_ms = None;
        }
        Some(NotificationCloseReason::Expired)
    }

    pub fn timeout_all(&mut self) {
        let ids: Vec<u32> = self.items.iter().filter(|n| n.popup).map(|n| n.id).collect();
        for id in ids {
            let _ = self.timeout_notification(id);
        }
    }

    pub fn mark_all_read(&mut self) {
        for n in &mut self.items {
            n.read = true;
        }
    }

    pub fn discard_notification(&mut self, id: u32) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        self.items.len() != before
    }

    pub fn discard_notifications(&mut self, ids: &[u32]) -> usize {
        let before = self.items.len();
        self.items.retain(|n| !ids.contains(&n.id));
        before - self.items.len()
    }

    pub fn discard_all(&mut self) -> Vec<u32> {
        let ids: Vec<u32> = self.items.iter().map(|n| n.id).collect();
        self.items.clear();
        ids
    }

    /// Expires any popup whose deadline passed at `now_ms`.
    pub fn tick_timeouts(&mut self, now_ms: i64) -> Vec<u32> {
        let due: Vec<u32> = self
            .items
            .iter()
            .filter(|n| n.popup && n.deadline_ms.is_some_and(|dl| now_ms >= dl))
            .map(|n| n.id)
            .collect();
        for &id in &due {
            let _ = self.timeout_notification(id);
        }
        due
    }
}

fn group_notifications<'a>(
    iter: impl Iterator<Item = &'a NotificationRecord>,
) -> Vec<(String, Vec<&'a NotificationRecord>)> {
    let mut map: BTreeMap<String, Vec<&'a NotificationRecord>> = BTreeMap::new();
    for item in iter {
        let key = if item.app_name.is_empty() {
            "System".to_string()
        } else {
            item.app_name.clone()
        };
        map.entry(key).or_default().push(item);
    }
    let mut groups: Vec<(String, Vec<&'a NotificationRecord>)> = map.into_iter().collect();
    for (_, list) in &mut groups {
        list.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
    }
    groups.sort_by(|a, b| {
        let ta = a.1.first().map(|n| n.time).unwrap_or(0);
        let tb = b.1.first().map(|n| n.time).unwrap_or(0);
        tb.cmp(&ta)
    });
    groups
}

struct NotificationIface {
    store: Arc<Mutex<NotificationStore>>,
    event_tx: Sender<NotificationEvent>,
}

#[interface(name = "org.freedesktop.Notifications")]
impl NotificationIface {
    fn get_capabilities(&self) -> Vec<String> {
        NOTIFICATION_CAPABILITIES.iter().map(|s| (*s).to_string()).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v.clone()).ok())
            .map(NotificationUrgency::from_hint)
            .unwrap_or(NotificationUrgency::Normal);
        let is_transient = hints
            .get("transient")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false);
        let desktop_entry = hints
            .get("desktop-entry")
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        let image = hints
            .get("image-path")
            .or_else(|| hints.get("image_path"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();

        let rec = {
            let mut guard = self.store.lock().expect("notification store poisoned");
            let rec = guard.notify(
                app_name,
                replaces_id,
                app_icon,
                summary,
                body,
                actions,
                desktop_entry,
                image,
                urgency,
                is_transient,
                expire_timeout,
                now_unix_ms(),
            );
            let _ = guard.save_atomic();
            rec
        };
        let id = rec.id;
        let _ = self.event_tx.try_send(NotificationEvent::Added(rec));
        id
    }

    async fn close_notification(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        id: u32,
    ) -> zbus::fdo::Result<()> {
        let removed = {
            let mut guard = self.store.lock().expect("notification store poisoned");
            let r = guard.discard_notification(id);
            let _ = guard.save_atomic();
            r
        };
        if removed {
            let _ = Self::notification_closed(&emitter, id, NotificationCloseReason::ClosedByCall as u32).await;
            let _ = self.event_tx.try_send(NotificationEvent::Closed {
                id,
                reason: NotificationCloseReason::ClosedByCall,
            });
        }
        Ok(())
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "hyprlithic".to_string(),
            "Hyprlithic".to_string(),
            env!("CARGO_PKG_VERSION").to_string(),
            "1.2".to_string(),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// Handle to a running `org.freedesktop.Notifications` D-Bus server thread.
pub struct NotificationServerHandle {
    pub store: Arc<Mutex<NotificationStore>>,
    pub events: Receiver<NotificationEvent>,
    outbound_tx: Sender<NotificationOutbound>,
    _thread: Option<JoinHandle<()>>,
}

impl NotificationServerHandle {
    pub fn invoke_action(&self, id: u32, action_key: String) {
        let _ = self
            .outbound_tx
            .try_send(NotificationOutbound::InvokeAction { id, action_key });
    }

    pub fn close_and_emit(&self, id: u32, reason: NotificationCloseReason) {
        let _ = self
            .outbound_tx
            .try_send(NotificationOutbound::Close { id, reason });
    }
}

/// Spawns the `org.freedesktop.Notifications` D-Bus daemon on a dedicated async-io thread.
pub fn start_notification_server(store: Arc<Mutex<NotificationStore>>) -> Result<NotificationServerHandle, String> {
    let (event_tx, event_rx) = async_channel::bounded(256);
    let (outbound_tx, outbound_rx) = async_channel::bounded(128);
    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

    let store_clone = Arc::clone(&store);
    let handle = thread::Builder::new()
        .name("hl-notifications-dbus".into())
        .spawn(move || {
            let res = block_on(async move {
                let iface = NotificationIface {
                    store: store_clone,
                    event_tx,
                };
                let conn = Connection::session()
                    .await
                    .map_err(|e| format!("session bus failed: {e}"))?;
                conn.object_server()
                    .at("/org/freedesktop/Notifications", iface)
                    .await
                    .map_err(|e| format!("failed to register Notifications object: {e}"))?;
                conn.request_name("org.freedesktop.Notifications")
                    .await
                    .map_err(|e| format!("failed to claim org.freedesktop.Notifications: {e}"))?;

                let _ = ready_tx.send(Ok(()));

                let iface_ref = conn
                    .object_server()
                    .interface::<_, NotificationIface>("/org/freedesktop/Notifications")
                    .await
                    .map_err(|e| format!("failed to fetch Notifications interface ref: {e}"))?;

                while let Ok(cmd) = outbound_rx.recv().await {
                    let emitter = iface_ref.signal_emitter();
                    match cmd {
                        NotificationOutbound::InvokeAction { id, action_key } => {
                            let _ = NotificationIface::action_invoked(emitter, id, &action_key).await;
                        }
                        NotificationOutbound::Close { id, reason } => {
                            let _ = NotificationIface::notification_closed(emitter, id, reason as u32).await;
                        }
                    }
                }
                Ok::<(), String>(())
            });
            if let Err(e) = res {
                let _ = e;
            }
        })
        .map_err(|e| format!("failed to spawn notifications thread: {e}"))?;

    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(NotificationServerHandle {
            store,
            events: event_rx,
            outbound_tx,
            _thread: Some(handle),
        }),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("timed out starting org.freedesktop.Notifications".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn capabilities_match_spec_sys() {
        for cap in [
            "actions",
            "body",
            "body-hyperlinks",
            "body-images",
            "body-markup",
            "icon-static",
            "persistence",
        ] {
            assert!(NOTIFICATION_CAPABILITIES.contains(&cap));
        }
    }

    #[test]
    fn store_handles_replace_urgency_timeouts_and_atomic_history() {
        let dir = TestTempDir::new("hl-notif");
        let hist = dir.path.join("notifications/notifications.json");
        let mut store = NotificationStore::new(hist.clone());

        let n1 = store.notify(
            "App".into(),
            0,
            "icon".into(),
            "Hello".into(),
            "<a href='https://x'>link</a>\n\nBody<img src='a.png'>".into(),
            vec!["open".into(), "Open".into()],
            "app".into(),
            String::new(),
            NotificationUrgency::Critical,
            false,
            -1,
            1000,
        );
        assert_eq!(n1.id, 1);
        assert_eq!(n1.urgency, NotificationUrgency::Critical);
        assert_eq!(n1.expire_timeout_ms, DEFAULT_NOTIFICATION_TIMEOUT_MS);
        assert!(n1.body.starts_with("Body\n\n<img"));
        assert_eq!(n1.actions[0].identifier, "open");

        let n2 = store.notify(
            "App".into(),
            1,
            "icon".into(),
            "Replaced".into(),
            "New body".into(),
            vec![],
            "app".into(),
            String::new(),
            NotificationUrgency::Normal,
            false,
            0,
            2000,
        );
        assert_eq!(n2.id, 1);
        assert_eq!(store.list().len(), 1);
        assert!(store.tick_timeouts(999_999).is_empty());

        store.notify(
            "TransientApp".into(),
            0,
            String::new(),
            "Temp".into(),
            "Temp".into(),
            vec![],
            String::new(),
            String::new(),
            NotificationUrgency::Low,
            true,
            500,
            2000,
        );
        assert_eq!(store.tick_timeouts(2600), vec![2]);
        assert_eq!(store.list().len(), 1);

        store.save_atomic().expect("save atomic");
        let mut reloaded = NotificationStore::new(hist);
        let loaded = reloaded.load_from_disk().expect("load history");
        assert_eq!(loaded, 1);
        assert_eq!(reloaded.list()[0].summary, "Replaced");
    }
}
