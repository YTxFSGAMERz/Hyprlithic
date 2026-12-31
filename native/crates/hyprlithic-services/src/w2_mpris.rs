use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zvariant::OwnedValue;

pub const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
pub const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
pub const MPRIS_ROOT_IFACE: &str = "org.mpris.MediaPlayer2";
pub const MPRIS_PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MprisPlaybackStatus {
    Playing,
    Paused,
    #[default]
    Stopped,
}

impl MprisPlaybackStatus {
    pub fn from_dbus(s: &str) -> Self {
        match s {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            _ => Self::Stopped,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MprisLoopStatus {
    #[default]
    None,
    Track,
    Playlist,
}

impl MprisLoopStatus {
    pub fn from_dbus(s: &str) -> Self {
        match s {
            "Track" => Self::Track,
            "Playlist" => Self::Playlist,
            _ => Self::None,
        }
    }

    pub fn as_dbus(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Track => "Track",
            Self::Playlist => "Playlist",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MprisTrack {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub length_us: i64,
}

impl MprisTrack {
    pub fn length_secs(&self) -> f64 {
        (self.length_us.max(0) as f64) / 1_000_000.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MprisPlayerState {
    pub bus_name: String,
    pub identity: String,
    pub desktop_entry: String,
    pub playback_status: MprisPlaybackStatus,
    pub track: MprisTrack,
    pub position_us: i64,
    pub volume: f64,
    pub loop_status: MprisLoopStatus,
    pub shuffle: bool,
    pub can_control: bool,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_go_next: bool,
    pub can_go_previous: bool,
    pub can_seek: bool,
}

impl MprisPlayerState {
    pub fn is_playing(&self) -> bool {
        self.playback_status == MprisPlaybackStatus::Playing
    }

    pub fn position_secs(&self) -> f64 {
        (self.position_us.max(0) as f64) / 1_000_000.0
    }
}

/// Filters duplicate MPRIS buses matching `MprisController.qml::isRealPlayer`.
pub fn is_real_player(bus_name: &str, has_plasma_integration: bool) -> bool {
    if has_plasma_integration
        && (bus_name.starts_with("org.mpris.MediaPlayer2.firefox")
            || bus_name.starts_with("org.mpris.MediaPlayer2.chromium"))
    {
        return false;
    }
    if bus_name.starts_with("org.mpris.MediaPlayer2.playerctld") {
        return false;
    }
    if bus_name.ends_with(".mpd") && !bus_name.ends_with("MediaPlayer2.mpd") {
        return false;
    }
    true
}

/// Selects the active player following `MprisController.qml`'s priority order:
/// preferred player name -> first playing player -> first available player.
pub fn select_active_player<'a>(
    players: &'a [MprisPlayerState],
    preferred_name: &str,
) -> Option<&'a MprisPlayerState> {
    let pref = preferred_name.trim().to_lowercase();
    if !pref.is_empty()
        && let Some(p) = players.iter().find(|p| {
            p.identity.to_lowercase().contains(&pref)
                || p.desktop_entry.to_lowercase().contains(&pref)
        })
    {
        return Some(p);
    }
    players
        .iter()
        .find(|p| p.is_playing())
        .or_else(|| players.first())
}

/// Lists all real MPRIS players currently registered on the session bus.
pub fn list_players(filter_duplicates: bool) -> Result<Vec<MprisPlayerState>, String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let dbus = Proxy::new(
        &conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .map_err(|e| format!("DBus proxy error: {e}"))?;

    let names: Vec<String> = dbus
        .call("ListNames", &())
        .map_err(|e| format!("ListNames failed: {e}"))?;

    let mpris_names: Vec<String> = names
        .into_iter()
        .filter(|n| n.starts_with(MPRIS_PREFIX))
        .collect();

    let has_plasma = mpris_names
        .iter()
        .any(|n| n.starts_with("org.mpris.MediaPlayer2.plasma-browser-integration"));

    let mut out = Vec::new();
    for bus_name in mpris_names {
        if filter_duplicates && !is_real_player(&bus_name, has_plasma) {
            continue;
        }
        if let Ok(state) = query_player_with_conn(&conn, &bus_name) {
            out.push(state);
        }
    }
    Ok(out)
}

pub fn query_player(bus_name: &str) -> Result<MprisPlayerState, String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    query_player_with_conn(&conn, bus_name)
}

fn query_player_with_conn(conn: &Connection, bus_name: &str) -> Result<MprisPlayerState, String> {
    let root = Proxy::new(conn, bus_name, MPRIS_PATH, MPRIS_ROOT_IFACE)
        .map_err(|e| format!("mpris root proxy error: {e}"))?;
    let player = Proxy::new(conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;

    let identity: String = root.get_property("Identity").unwrap_or_default();
    let desktop_entry: String = root.get_property("DesktopEntry").unwrap_or_default();
    let status_str: String = player.get_property("PlaybackStatus").unwrap_or_default();
    let position_us: i64 = player.get_property("Position").unwrap_or(0);
    let volume: f64 = player.get_property("Volume").unwrap_or(1.0);
    let loop_str: String = player.get_property("LoopStatus").unwrap_or_default();
    let shuffle: bool = player.get_property("Shuffle").unwrap_or(false);
    let can_control: bool = player.get_property("CanControl").unwrap_or(false);
    let can_play: bool = player.get_property("CanPlay").unwrap_or(false);
    let can_pause: bool = player.get_property("CanPause").unwrap_or(false);
    let can_go_next: bool = player.get_property("CanGoNext").unwrap_or(false);
    let can_go_previous: bool = player.get_property("CanGoPrevious").unwrap_or(false);
    let can_seek: bool = player.get_property("CanSeek").unwrap_or(false);

    let metadata: HashMap<String, OwnedValue> = player.get_property("Metadata").unwrap_or_default();
    let track = parse_metadata(&metadata);

    Ok(MprisPlayerState {
        bus_name: bus_name.to_string(),
        identity,
        desktop_entry,
        playback_status: MprisPlaybackStatus::from_dbus(&status_str),
        track,
        position_us,
        volume,
        loop_status: MprisLoopStatus::from_dbus(&loop_str),
        shuffle,
        can_control,
        can_play,
        can_pause,
        can_go_next,
        can_go_previous,
        can_seek,
    })
}

fn parse_metadata(meta: &HashMap<String, OwnedValue>) -> MprisTrack {
    let track_id = meta
        .get("mpris:trackid")
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
        .to_string();
    let title = meta
        .get("xesam:title")
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
        .to_string();
    let artist = meta
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .map(|list| list.join(", "))
        .or_else(|| {
            meta.get("xesam:artist")
                .and_then(|v| <&str>::try_from(v).ok())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let album = meta
        .get("xesam:album")
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
        .to_string();
    let art_url = meta
        .get("mpris:artUrl")
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
        .to_string();
    let length_us = meta
        .get("mpris:length")
        .and_then(|v| i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|u| u as i64)))
        .unwrap_or(0);

    MprisTrack {
        track_id,
        title,
        artist,
        album,
        art_url,
        length_us,
    }
}

fn call_player_method(bus_name: &str, method: &str) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let player = Proxy::new(&conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;
    player
        .call_noreply(method, &())
        .map_err(|e| format!("{method} failed: {e}"))
}

pub fn play(bus_name: &str) -> Result<(), String> {
    call_player_method(bus_name, "Play")
}

pub fn pause(bus_name: &str) -> Result<(), String> {
    call_player_method(bus_name, "Pause")
}

pub fn play_pause(bus_name: &str) -> Result<(), String> {
    call_player_method(bus_name, "PlayPause")
}

pub fn next(bus_name: &str) -> Result<(), String> {
    call_player_method(bus_name, "Next")
}

pub fn previous(bus_name: &str) -> Result<(), String> {
    call_player_method(bus_name, "Previous")
}

pub fn seek(bus_name: &str, offset_us: i64) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let player = Proxy::new(&conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;
    player
        .call_noreply("Seek", &(offset_us,))
        .map_err(|e| format!("Seek failed: {e}"))
}

pub fn set_position(bus_name: &str, track_id: &str, position_us: i64) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let player = Proxy::new(&conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;
    let path = zvariant::ObjectPath::try_from(track_id)
        .map_err(|e| format!("invalid track_id path: {e}"))?;
    player
        .call_noreply("SetPosition", &(path, position_us.max(0)))
        .map_err(|e| format!("SetPosition failed: {e}"))
}

pub fn set_volume(bus_name: &str, volume: f64) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let player = Proxy::new(&conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;
    player
        .set_property("Volume", volume.clamp(0.0, 1.5))
        .map_err(|e| format!("set Volume failed: {e}"))
}

pub fn set_loop_status(bus_name: &str, status: MprisLoopStatus) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let player = Proxy::new(&conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;
    player
        .set_property("LoopStatus", status.as_dbus())
        .map_err(|e| format!("set LoopStatus failed: {e}"))
}

pub fn set_shuffle(bus_name: &str, shuffle: bool) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let player = Proxy::new(&conn, bus_name, MPRIS_PATH, MPRIS_PLAYER_IFACE)
        .map_err(|e| format!("mpris player proxy error: {e}"))?;
    player
        .set_property("Shuffle", shuffle)
        .map_err(|e| format!("set Shuffle failed: {e}"))
}

pub fn pause_all() -> Result<(), String> {
    for p in list_players(false)? {
        if p.can_pause && p.is_playing() {
            let _ = pause(&p.bus_name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_player_filtering_matches_qml() {
        assert!(!is_real_player("org.mpris.MediaPlayer2.playerctld", false));
        assert!(is_real_player(
            "org.mpris.MediaPlayer2.firefox.instance_1",
            false
        ));
        assert!(!is_real_player(
            "org.mpris.MediaPlayer2.firefox.instance_1",
            true
        ));
        assert!(!is_real_player(
            "org.mpris.MediaPlayer2.chromium.instance_2",
            true
        ));
        assert!(is_real_player("org.mpris.MediaPlayer2.mpd", true));
        assert!(!is_real_player("org.mpris.MediaPlayer2.foo.mpd", true));
    }

    #[test]
    fn select_active_player_priority() {
        let players = vec![
            MprisPlayerState {
                bus_name: "org.mpris.MediaPlayer2.vlc".into(),
                identity: "VLC media player".into(),
                playback_status: MprisPlaybackStatus::Paused,
                ..Default::default()
            },
            MprisPlayerState {
                bus_name: "org.mpris.MediaPlayer2.spotify".into(),
                identity: "Spotify".into(),
                playback_status: MprisPlaybackStatus::Playing,
                ..Default::default()
            },
        ];
        assert_eq!(
            select_active_player(&players, "").map(|p| p.identity.as_str()),
            Some("Spotify")
        );
        assert_eq!(
            select_active_player(&players, "vlc").map(|p| p.identity.as_str()),
            Some("VLC media player")
        );
    }
}
