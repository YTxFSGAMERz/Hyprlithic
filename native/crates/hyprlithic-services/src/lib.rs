pub mod audio;
pub mod battery;
pub mod brightness;
pub mod cava;
pub mod datetime;
pub mod hyprsunset;
pub mod idle;
pub mod live_wallpaper;
pub mod notifications;
pub mod pam_auth;
pub mod polkit;
pub mod tasks_apps;
pub mod tray;
pub mod updates;
pub mod util;
pub mod weather;

pub use audio::{AudioNode, AudioProtection, AudioService, AudioSnapshot, PrivacyState};
pub use battery::{
    BatteryState, PeripheralAlert, PeripheralAlertTracker, PeripheralBatteryState, PeripheralKind,
    PowerSnapshot, UPowerChargeState, query_upower_snapshot, read_power_snapshot,
};
pub use brightness::{
    BrightnessMonitor, BrightnessService, BrightnessStepAction, DDC_DEBOUNCE_MS, DdcDebouncer,
};
pub use cava::{CavaService, DEFAULT_BANDS, VisualizerEnvelope};
pub use datetime::{
    DateTimeSnapshot, PomodoroPhase, TimerEvent, TimerKind, TimerService, WorldClockReading,
    WorldClockZone, default_world_clock_zones, format_world_clock,
};
pub use hyprsunset::{
    DCONF_DEBOUNCE_MS, GnomeNightLightState, HyprsunsetBackend, HyprsunsetService, HyprsunsetState,
};
pub use idle::{IdleInhibitorGuard, IdleService, IdleStage, IdleThresholds};
pub use live_wallpaper::{
    LiveWallpaperState, discover_sockets, get_pause, load_file, poll_state, set_all_paused,
    set_pause, set_volume, should_auto_pause,
};
pub use notifications::{
    NOTIFICATION_CAPABILITIES, NotificationAction, NotificationCloseReason, NotificationEvent,
    NotificationRecord, NotificationServerHandle, NotificationStore, NotificationUrgency,
    default_history_path, start_notification_server,
};
pub use pam_auth::{
    FprintdStatus, PamAuthResult, PamAuthenticator, default_pam_service, probe_fprintd,
};
pub use polkit::{
    POLKIT_AGENT_OBJECT_PATH, PolkitAgentState, PolkitCommand, PolkitEvent, PolkitIdentity,
    PolkitPrompt, PolkitServiceHandle, clean_polkit_message, clean_polkit_prompt,
    start_polkit_agent,
};
pub use tasks_apps::{
    AppMatch, AppMatcher, DesktopEntry, DesktopIndex, DesktopSource, MonogramFallback,
    TaskbarAppEntry, build_taskbar_apps, monogram_for_app_id, parse_desktop_entry, parse_exec_argv,
    resolve_icon_path,
};
pub use tray::{
    DBusMenuItem, DBusMenuToggleState, DBusMenuToggleType, SniCategory, SniPixmap, SniStatus,
    SniTooltip, TrayItem, TrayStore, TrayWatcherEvent, argb_to_rgba, fetch_dbusmenu,
    fetch_sni_item, parse_dbusmenu_layout_tuple, parse_dbusmenu_node, send_dbusmenu_event,
    sni_activate, sni_context_menu, sni_scroll, sni_secondary_activate, split_sni_service,
    start_status_notifier_watcher,
};
pub use updates::{UpdateBackend, UpdatesService, UpdatesState, check_updates_now, detect_backend};
pub use util::{ZeroizingBytes, ZeroizingString, atomic_write_file, run_cmd_timeout};
pub use weather::{
    WeatherConfig, WeatherData, WeatherProvider, fetch_weather, parse_open_meteo_json,
    parse_openweather_json,
};

pub mod w2_bluetooth;
pub mod w2_booru;
pub mod w2_cliphist;
pub mod w2_easyeffects;
pub mod w2_emojis;
pub mod w2_football;
pub mod w2_lyrics;
pub mod w2_mpris;
pub mod w2_network;
pub mod w2_secrets;
pub mod w2_songrec;
pub mod w2_todo_notes;
pub mod w2_translator;
pub mod w2_vpn;
pub mod w2_wallpapers;
pub mod w2_webapps;
