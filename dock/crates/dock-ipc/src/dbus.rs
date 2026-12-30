use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;
use zbus::zvariant::{OwnedValue, Value};
use zbus::MatchRule;

const UNITY_LAUNCHER_IFACE: &str = "com.canonical.Unity.LauncherEntry";
const PORTAL_BUS_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SETTINGS_IFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
const COLOR_SCHEME_KEY: &str = "color-scheme";
const FILE_MANAGER_BUS_NAME: &str = "org.freedesktop.FileManager1";
const FILE_MANAGER_OBJECT_PATH: &str = "/org/freedesktop/FileManager1";
const FILE_MANAGER_IFACE: &str = "org.freedesktop.FileManager1";

/// Wakeup callback invoked after sending a [`DbusEvent`] so a sleeping Wayland
/// loop (e.g. `calloop` ping / `eventfd`) wakes at 0% idle CPU.
pub type WakeupCallback = Arc<dyn Fn() + Send + Sync>;

/// Desktop appearance preference reported by `org.freedesktop.portal.Settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
}

/// Events emitted from the background D-Bus monitor thread.
#[derive(Debug, Clone, PartialEq)]
pub enum DbusEvent {
    LauncherUpdate {
        desktop_id: String,
        count: Option<i64>,
        count_visible: Option<bool>,
        progress: Option<f64>,
        progress_visible: Option<bool>,
        urgent: Option<bool>,
    },
    ColorScheme(ColorScheme),
}

/// Errors returned by D-Bus IPC operations.
#[derive(Debug)]
pub enum DbusError {
    Zbus(zbus::Error),
    Io(std::io::Error),
}

impl fmt::Display for DbusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zbus(err) => write!(f, "D-Bus error: {err}"),
            Self::Io(err) => write!(f, "D-Bus monitor thread error: {err}"),
        }
    }
}

impl std::error::Error for DbusError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Zbus(err) => Some(err),
            Self::Io(err) => Some(err),
        }
    }
}

impl From<zbus::Error> for DbusError {
    fn from(err: zbus::Error) -> Self {
        Self::Zbus(err)
    }
}

impl From<std::io::Error> for DbusError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Strip `application://` prefix and trailing `.desktop` suffix from a Unity LauncherEntry URI.
pub fn strip_launcher_app_uri(app_uri: &str) -> String {
    let without_scheme = app_uri
        .trim()
        .strip_prefix("application://")
        .unwrap_or_else(|| app_uri.trim());
    without_scheme
        .strip_suffix(".desktop")
        .unwrap_or(without_scheme)
        .to_string()
}

/// Map `org.freedesktop.appearance` `color-scheme` integer value to [`ColorScheme`].
///
/// Per the XDG Desktop Portal spec:
/// - `0` = no preference -> [`ColorScheme::Dark`]
/// - `1` = prefer dark -> [`ColorScheme::Dark`]
/// - `2` = prefer light -> [`ColorScheme::Light`]
pub fn map_color_scheme(code: u32) -> Option<ColorScheme> {
    match code {
        0 | 1 => Some(ColorScheme::Dark),
        2 => Some(ColorScheme::Light),
        _ => None,
    }
}

fn value_to_i64(val: &Value<'_>) -> Option<i64> {
    match val {
        Value::Value(inner) => value_to_i64(inner),
        Value::I64(n) => Some(*n),
        Value::I32(n) => Some(i64::from(*n)),
        Value::I16(n) => Some(i64::from(*n)),
        Value::U64(n) => i64::try_from(*n).ok(),
        Value::U32(n) => Some(i64::from(*n)),
        Value::U16(n) => Some(i64::from(*n)),
        Value::U8(n) => Some(i64::from(*n)),
        _ => None,
    }
}

fn value_to_u32(val: &Value<'_>) -> Option<u32> {
    match val {
        Value::Value(inner) => value_to_u32(inner),
        Value::U32(n) => Some(*n),
        Value::U8(n) => Some(u32::from(*n)),
        Value::U16(n) => Some(u32::from(*n)),
        Value::U64(n) => u32::try_from(*n).ok(),
        Value::I32(n) => u32::try_from(*n).ok(),
        Value::I64(n) => u32::try_from(*n).ok(),
        _ => None,
    }
}

fn value_to_f64(val: &Value<'_>) -> Option<f64> {
    match val {
        Value::Value(inner) => value_to_f64(inner),
        Value::F64(n) if n.is_finite() => Some(n.clamp(0.0, 1.0)),
        other => value_to_i64(other).map(|n| (n as f64).clamp(0.0, 1.0)),
    }
}

fn value_to_bool(val: &Value<'_>) -> Option<bool> {
    match val {
        Value::Value(inner) => value_to_bool(inner),
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

fn parse_color_scheme_value(val: &OwnedValue) -> Option<ColorScheme> {
    let raw: &Value<'_> = val;
    value_to_u32(raw).and_then(map_color_scheme)
}

fn parse_launcher_update(
    app_uri: &str,
    properties: &HashMap<String, OwnedValue>,
) -> Option<DbusEvent> {
    let desktop_id = strip_launcher_app_uri(app_uri);
    if desktop_id.is_empty() {
        return None;
    }
    let count = properties.get("count").and_then(|v| value_to_i64(v));
    let count_visible = properties.get("count-visible").and_then(|v| value_to_bool(v));
    let progress = properties.get("progress").and_then(|v| value_to_f64(v));
    let progress_visible = properties
        .get("progress-visible")
        .and_then(|v| value_to_bool(v));
    let urgent = properties.get("urgent").and_then(|v| value_to_bool(v));

    Some(DbusEvent::LauncherUpdate {
        desktop_id,
        count,
        count_visible,
        progress,
        progress_visible,
        urgent,
    })
}

fn read_initial_color_scheme(conn: &Connection) -> Option<ColorScheme> {
    let reply = conn
        .call_method(
            Some(PORTAL_BUS_NAME),
            PORTAL_OBJECT_PATH,
            Some(PORTAL_SETTINGS_IFACE),
            "Read",
            &(APPEARANCE_NAMESPACE, COLOR_SCHEME_KEY),
        )
        .ok()?;
    let body = reply.body();
    let val: OwnedValue = body.deserialize().ok()?;
    parse_color_scheme_value(&val)
}

fn add_match_rule(conn: &Connection, rule: &MatchRule<'_>) -> Result<(), zbus::Error> {
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "AddMatch",
        &(rule.to_string(),),
    )?;
    Ok(())
}

/// Reveal one or more file URIs in the user's file manager via `org.freedesktop.FileManager1`.
pub fn show_items_in_file_manager(uris: &[String]) -> Result<(), DbusError> {
    if uris.is_empty() {
        return Ok(());
    }
    let conn = Connection::session()?;
    conn.call_method(
        Some(FILE_MANAGER_BUS_NAME),
        FILE_MANAGER_OBJECT_PATH,
        Some(FILE_MANAGER_IFACE),
        "ShowItems",
        &(uris, ""),
    )?;
    Ok(())
}

fn emit(tx: &Sender<DbusEvent>, wakeup: Option<&WakeupCallback>, event: DbusEvent) -> bool {
    if tx.send(event).is_err() {
        return false;
    }
    if let Some(cb) = wakeup {
        cb();
    }
    true
}

/// Background D-Bus listener for Unity LauncherEntry badges/progress/urgency
/// and XDG portal `color-scheme` changes.
///
/// Uses `zbus` with `async-io` / `blocking-api` (no Tokio runtime) and blocks
/// directly on the D-Bus socket for 0% idle CPU. Calling [`DbusMonitor::stop`]
/// or dropping the handle closes the connection and joins the thread cleanly.
pub struct DbusMonitor {
    stop_flag: Arc<AtomicBool>,
    connection: Option<Connection>,
    thread: Option<JoinHandle<()>>,
}

impl DbusMonitor {
    /// Start listening on the session bus on a dedicated lightweight thread.
    pub fn spawn(tx: Sender<DbusEvent>, wakeup: Option<WakeupCallback>) -> Result<Self, DbusError> {
        let conn = Connection::session()?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop_flag);
        let thread_conn = conn.clone();

        let thread = thread::Builder::new()
            .name("dock-dbus".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                run_monitor_loop(thread_conn, thread_stop, tx, wakeup);
            })?;

        Ok(Self {
            stop_flag,
            connection: Some(conn),
            thread: Some(thread),
        })
    }

    /// Close the session bus connection and join the background monitor thread.
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(conn) = self.connection.take() {
            let _ = conn.close();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for DbusMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_monitor_loop(
    conn: Connection,
    stop_flag: Arc<AtomicBool>,
    tx: Sender<DbusEvent>,
    wakeup: Option<WakeupCallback>,
) {
    if stop_flag.load(Ordering::Acquire) {
        return;
    }

    let unity_rule = match MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(UNITY_LAUNCHER_IFACE)
        .and_then(|b| b.member("Update"))
        .map(|b| b.build())
    {
        Ok(rule) => rule,
        Err(_) => return,
    };

    let portal_rule = match MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(PORTAL_SETTINGS_IFACE)
        .and_then(|b| b.path(PORTAL_OBJECT_PATH))
        .and_then(|b| b.member("SettingChanged"))
        .map(|b| b.build())
    {
        Ok(rule) => rule,
        Err(_) => return,
    };

    // Subscribe the iterator before AddMatch and initial Read so no signal is missed.
    let iter = MessageIterator::from(&conn);
    let _ = add_match_rule(&conn, &unity_rule);
    let _ = add_match_rule(&conn, &portal_rule);

    if let Some(scheme) = read_initial_color_scheme(&conn)
        && !emit(&tx, wakeup.as_ref(), DbusEvent::ColorScheme(scheme))
    {
        return;
    }

    for msg_result in iter {
        if stop_flag.load(Ordering::Acquire) {
            break;
        }
        let Ok(msg) = msg_result else {
            break;
        };
        let header = msg.header();
        if header.message_type() != MessageType::Signal {
            continue;
        }
        let iface = header.interface().map(|i| i.as_str());
        let member = header.member().map(|m| m.as_str());

        match (iface, member) {
            (Some(UNITY_LAUNCHER_IFACE), Some("Update")) => {
                if let Ok((app_uri, props)) =
                    msg.body().deserialize::<(String, HashMap<String, OwnedValue>)>()
                    && let Some(event) = parse_launcher_update(&app_uri, &props)
                    && !emit(&tx, wakeup.as_ref(), event)
                {
                    break;
                }
            }
            (Some(PORTAL_SETTINGS_IFACE), Some("SettingChanged")) => {
                if let Ok((namespace, key, value)) =
                    msg.body().deserialize::<(String, String, OwnedValue)>()
                    && namespace == APPEARANCE_NAMESPACE
                    && key == COLOR_SCHEME_KEY
                    && let Some(scheme) = parse_color_scheme_value(&value)
                    && !emit(&tx, wakeup.as_ref(), DbusEvent::ColorScheme(scheme))
                {
                    break;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_launcher_app_uri() {
        assert_eq!(
            strip_launcher_app_uri("application://firefox.desktop"),
            "firefox"
        );
        assert_eq!(
            strip_launcher_app_uri("application://thunderbird_thunderbird.desktop"),
            "thunderbird_thunderbird"
        );
        assert_eq!(strip_launcher_app_uri("org.gnome.Nautilus.desktop"), "org.gnome.Nautilus");
        assert_eq!(strip_launcher_app_uri("application://discord"), "discord");
        assert_eq!(strip_launcher_app_uri("  application://code.desktop  "), "code");
    }

    #[test]
    fn maps_portal_color_scheme_codes() {
        assert_eq!(map_color_scheme(0), Some(ColorScheme::Dark));
        assert_eq!(map_color_scheme(1), Some(ColorScheme::Dark));
        assert_eq!(map_color_scheme(2), Some(ColorScheme::Light));
        assert_eq!(map_color_scheme(99), None);
    }

    #[test]
    fn parses_nested_variant_color_scheme() {
        let inner = OwnedValue::from(2u32);
        let nested = OwnedValue::try_from(Value::from(inner)).unwrap();
        assert_eq!(parse_color_scheme_value(&nested), Some(ColorScheme::Light));

        let direct = OwnedValue::from(1u32);
        assert_eq!(parse_color_scheme_value(&direct), Some(ColorScheme::Dark));
    }

    #[test]
    fn parses_partial_launcher_update_properties() {
        let mut props = HashMap::new();
        props.insert("count".to_string(), OwnedValue::from(7i64));
        props.insert("count-visible".to_string(), OwnedValue::from(true));
        props.insert("progress".to_string(), OwnedValue::from(1.5f64));
        props.insert("progress-visible".to_string(), OwnedValue::from(true));

        let ev = parse_launcher_update("application://firefox.desktop", &props).unwrap();
        assert_eq!(
            ev,
            DbusEvent::LauncherUpdate {
                desktop_id: "firefox".to_string(),
                count: Some(7),
                count_visible: Some(true),
                progress: Some(1.0),
                progress_visible: Some(true),
                urgent: None,
            }
        );
    }
}
