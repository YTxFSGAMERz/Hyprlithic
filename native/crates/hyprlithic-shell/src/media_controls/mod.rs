//! `quickshell:mediaControls` — Floating glass media controls & synced LRC lyrics.
//!
//! Mirrors `modules/ii/mediaControls/MediaControls.qml`:
//! - Layer-shell namespace `quickshell:mediaControls`.
//! - Duplicate player filtering & preferred-player matching.
//! - Playback controls: play/pause, prev/next, seek, shuffle, loop, volume, player switcher.
//! - Synced LRC lyrics parser & binary-search timestamp lookup.
//! - SongRec audio recognition trigger state machine.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:mediaControls";
pub const GLASS_NAMESPACE: &str = "hyprlithic-media-controls";
pub const DEFAULT_WIDGET_WIDTH: f32 = 440.0;
pub const DEFAULT_WIDGET_HEIGHT: f32 = 160.0;
pub const LYRICS_EXPANDED_HEIGHT: f32 = 290.0;

/// MPRIS loop status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoopStatus {
    None,
    Track,
    Playlist,
}

impl LoopStatus {
    pub const fn cycle(self) -> Self {
        match self {
            Self::None => Self::Playlist,
            Self::Playlist => Self::Track,
            Self::Track => Self::None,
        }
    }

    pub const fn as_mpris(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Track => "Track",
            Self::Playlist => "Playlist",
        }
    }
}

/// Snapshot of an MPRIS player.
#[derive(Debug, Clone, PartialEq)]
pub struct MprisPlayerState {
    pub id: String,
    pub identity: String,
    pub desktop_entry: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub position_secs: f64,
    pub length_secs: f64,
    pub volume: f32,
    pub is_playing: bool,
    pub can_seek: bool,
    pub shuffle: bool,
    pub loop_status: LoopStatus,
}

impl MprisPlayerState {
    pub fn progress(&self) -> f32 {
        if self.length_secs <= 0.0 {
            return 0.0;
        }
        (self.position_secs / self.length_secs).clamp(0.0, 1.0) as f32
    }
}

/// A single timestamped lyric line.
#[derive(Debug, Clone, PartialEq)]
pub struct LrcLine {
    pub timestamp_secs: f64,
    pub text: String,
}

/// Parsed synced LRC lyrics document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LrcLyrics {
    pub lines: Vec<LrcLine>,
}

impl LrcLyrics {
    /// Parse standard LRC text (`[mm:ss.xx]` or `[mm:ss.xxx]`, multi-tag lines supported).
    pub fn parse(input: &str) -> Self {
        let mut lines = Vec::new();
        for raw_line in input.lines() {
            let mut rest = raw_line.trim();
            let mut timestamps = Vec::new();
            while let Some(after_open) = rest.strip_prefix('[') {
                let Some(close_idx) = after_open.find(']') else {
                    break;
                };
                let tag = &after_open[..close_idx];
                if let Some(secs) = parse_lrc_timestamp(tag) {
                    timestamps.push(secs);
                    rest = &after_open[close_idx + 1..];
                } else {
                    // Metadata tag like [ar:Artist] or [ti:Title]
                    timestamps.clear();
                    break;
                }
            }
            if !timestamps.is_empty() {
                let text = rest.trim().to_string();
                for ts in timestamps {
                    lines.push(LrcLine {
                        timestamp_secs: ts,
                        text: text.clone(),
                    });
                }
            }
        }
        lines.sort_by(|a, b| {
            a.timestamp_secs
                .partial_cmp(&b.timestamp_secs)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Self { lines }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Return the index of the active lyric line for `position_secs`.
    pub fn active_index(&self, position_secs: f64) -> Option<usize> {
        if self.lines.is_empty() || position_secs < self.lines[0].timestamp_secs {
            return None;
        }
        let idx = self
            .lines
            .partition_point(|line| line.timestamp_secs <= position_secs);
        idx.checked_sub(1)
    }

    /// Compute vertical scroll offset (px) to center the active lyric line inside `viewport_h`.
    pub fn scroll_offset(&self, position_secs: f64, line_height: f32, viewport_h: f32) -> f32 {
        let Some(idx) = self.active_index(position_secs) else {
            return 0.0;
        };
        let total_h = self.lines.len() as f32 * line_height;
        let max_scroll = (total_h - viewport_h).max(0.0);
        let center_y = idx as f32 * line_height + line_height * 0.5;
        (center_y - viewport_h * 0.5).clamp(0.0, max_scroll)
    }
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (mm_str, ss_str) = tag.split_once(':')?;
    let minutes: f64 = mm_str.trim().parse().ok()?;
    let seconds: f64 = ss_str.trim().parse().ok()?;
    if minutes < 0.0 || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    Some(minutes * 60.0 + seconds)
}

/// SongRec audio identification state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SongRecState {
    Idle,
    Listening,
    Matched { title: String, artist: String },
    NoMatch,
    Error(String),
}

/// Bar edge & media widget placement for popup positioning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarEdge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaSlotPosition {
    Left,
    Center,
    Right,
}

/// Computed layout descriptor for rendering the media controls popup.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaControlsLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub show_lyrics: bool,
    pub active_lyric_index: Option<usize>,
    pub lyrics_scroll_y: f32,
    pub player_count: usize,
    pub active_player_id: Option<String>,
    pub has_placeholder: bool,
}

/// Typed actions emitted by media controls.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaControlsAction {
    Close,
    PlayPause { player_id: String },
    Previous { player_id: String },
    Next { player_id: String },
    SeekTo { player_id: String, position_secs: f64 },
    SetShuffle { player_id: String, shuffle: bool },
    SetLoopStatus { player_id: String, loop_status: LoopStatus },
    SetVolume { player_id: String, volume: f32 },
    SelectPlayer { player_id: String },
    IdentifyTrackSongRec,
    OpenEqualizer,
}

/// Media controls popup state machine.
#[derive(Debug, Clone)]
pub struct MediaControlsState {
    pub open: bool,
    pub always_visible: bool,
    pub show_lyrics: bool,
    pub preferred_player: String,
    pub players: Vec<MprisPlayerState>,
    pub active_player_id: Option<String>,
    pub lyrics: LrcLyrics,
    pub songrec: SongRecState,
    pub widget_width: f32,
    pub bar_edge: BarEdge,
    pub media_position: MediaSlotPosition,
    pub bar_thickness: f32,
    pub gaps_out: f32,
    pub elevation_margin: f32,
}

impl Default for MediaControlsState {
    fn default() -> Self {
        Self {
            open: false,
            always_visible: false,
            show_lyrics: false,
            preferred_player: String::new(),
            players: Vec::new(),
            active_player_id: None,
            lyrics: LrcLyrics::default(),
            songrec: SongRecState::Idle,
            widget_width: DEFAULT_WIDGET_WIDTH,
            bar_edge: BarEdge::Top,
            media_position: MediaSlotPosition::Center,
            bar_thickness: 44.0,
            gaps_out: 10.0,
            elevation_margin: 10.0,
        }
    }
}

impl MediaControlsState {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn close(&mut self) -> Option<MediaControlsAction> {
        if self.always_visible {
            return None;
        }
        self.open = false;
        Some(MediaControlsAction::Close)
    }

    pub fn toggle_lyrics(&mut self) {
        self.show_lyrics = !self.show_lyrics;
    }

    /// Filter players by preferred player and deduplicate overlapping sessions.
    /// Mirrors `MediaControls.qml::meaningfulPlayers` / `filterDuplicatePlayers`.
    pub fn meaningful_players(&self) -> Vec<&MprisPlayerState> {
        let pref = self.preferred_player.trim().to_lowercase();
        let candidates: Vec<&MprisPlayerState> = if pref.is_empty() {
            self.players.iter().collect()
        } else {
            let filtered: Vec<&MprisPlayerState> = self
                .players
                .iter()
                .filter(|p| {
                    p.identity.to_lowercase().contains(&pref)
                        || p.desktop_entry.to_lowercase().contains(&pref)
                })
                .collect();
            if filtered.is_empty() {
                self.players.iter().collect()
            } else {
                filtered
            }
        };

        let mut out = Vec::new();
        let mut used = vec![false; candidates.len()];
        for i in 0..candidates.len() {
            if used[i] {
                continue;
            }
            let p1 = candidates[i];
            let mut group = vec![i];
            for j in (i + 1)..candidates.len() {
                if used[j] {
                    continue;
                }
                let p2 = candidates[j];
                let title_match = !p1.title.is_empty()
                    && !p2.title.is_empty()
                    && (p1.title.contains(&p2.title) || p2.title.contains(&p1.title));
                let pos_match = (p1.position_secs - p2.position_secs).abs() <= 2.0
                    && (p1.length_secs - p2.length_secs).abs() <= 2.0
                    && p1.length_secs > 0.0;
                if title_match || pos_match {
                    group.push(j);
                }
            }
            let chosen = group
                .iter()
                .copied()
                .find(|&idx| !candidates[idx].art_url.is_empty())
                .unwrap_or(group[0]);
            out.push(candidates[chosen]);
            for idx in group {
                used[idx] = true;
            }
        }
        out
    }

    pub fn active_player(&self) -> Option<&MprisPlayerState> {
        let list = self.meaningful_players();
        if let Some(ref id) = self.active_player_id
            && let Some(p) = list.iter().find(|p| &p.id == id)
        {
            return Some(*p);
        }
        list.into_iter().next()
    }

    pub fn select_player(&mut self, player_id: &str) -> Option<MediaControlsAction> {
        if self.players.iter().any(|p| p.id == player_id) {
            self.active_player_id = Some(player_id.to_string());
            Some(MediaControlsAction::SelectPlayer {
                player_id: player_id.to_string(),
            })
        } else {
            None
        }
    }

    pub fn play_pause(&mut self) -> Option<MediaControlsAction> {
        let id = self.active_player()?.id.clone();
        if let Some(p) = self.players.iter_mut().find(|p| p.id == id) {
            p.is_playing = !p.is_playing;
        }
        Some(MediaControlsAction::PlayPause { player_id: id })
    }

    pub fn previous(&self) -> Option<MediaControlsAction> {
        Some(MediaControlsAction::Previous {
            player_id: self.active_player()?.id.clone(),
        })
    }

    pub fn next(&self) -> Option<MediaControlsAction> {
        Some(MediaControlsAction::Next {
            player_id: self.active_player()?.id.clone(),
        })
    }

    pub fn seek_to(&mut self, position_secs: f64) -> Option<MediaControlsAction> {
        let p = self.active_player()?;
        if !p.can_seek {
            return None;
        }
        let id = p.id.clone();
        let clamped = position_secs.clamp(0.0, p.length_secs.max(0.0));
        if let Some(mut_p) = self.players.iter_mut().find(|x| x.id == id) {
            mut_p.position_secs = clamped;
        }
        Some(MediaControlsAction::SeekTo {
            player_id: id,
            position_secs: clamped,
        })
    }

    pub fn toggle_shuffle(&mut self) -> Option<MediaControlsAction> {
        let id = self.active_player()?.id.clone();
        let p = self.players.iter_mut().find(|p| p.id == id)?;
        p.shuffle = !p.shuffle;
        Some(MediaControlsAction::SetShuffle {
            player_id: id,
            shuffle: p.shuffle,
        })
    }

    pub fn cycle_loop(&mut self) -> Option<MediaControlsAction> {
        let id = self.active_player()?.id.clone();
        let p = self.players.iter_mut().find(|p| p.id == id)?;
        p.loop_status = p.loop_status.cycle();
        Some(MediaControlsAction::SetLoopStatus {
            player_id: id,
            loop_status: p.loop_status,
        })
    }

    pub fn set_volume(&mut self, volume: f32) -> Option<MediaControlsAction> {
        let id = self.active_player()?.id.clone();
        let clamped = volume.clamp(0.0, 1.5);
        if let Some(p) = self.players.iter_mut().find(|p| p.id == id) {
            p.volume = clamped;
        }
        Some(MediaControlsAction::SetVolume {
            player_id: id,
            volume: clamped,
        })
    }

    pub fn trigger_songrec(&mut self) -> MediaControlsAction {
        self.songrec = SongRecState::Listening;
        MediaControlsAction::IdentifyTrackSongRec
    }

    /// Compute popup position and lyric scroll descriptor within `screen_w x screen_h`.
    pub fn build_layout(&self, screen_w: f32, screen_h: f32) -> MediaControlsLayout {
        let meaningful = self.meaningful_players();
        let single_or_lyrics = meaningful.len() == 1 || self.show_lyrics;
        let height = if meaningful.is_empty() {
            110.0
        } else if single_or_lyrics {
            LYRICS_EXPANDED_HEIGHT
        } else {
            DEFAULT_WIDGET_HEIGHT
        };

        let reserved = [
            if self.bar_edge == BarEdge::Left { self.bar_thickness } else { 0.0 },
            if self.bar_edge == BarEdge::Top { self.bar_thickness } else { 0.0 },
            if self.bar_edge == BarEdge::Right { self.bar_thickness } else { 0.0 },
            if self.bar_edge == BarEdge::Bottom { self.bar_thickness } else { 0.0 },
        ];
        let min_x = reserved[0] + self.gaps_out - self.elevation_margin;
        let max_x = screen_w - reserved[2] - self.gaps_out - self.widget_width + self.elevation_margin;
        let min_y = reserved[1] + self.gaps_out - self.elevation_margin;
        let max_y = screen_h - reserved[3] - self.gaps_out - height + self.elevation_margin;

        let x = match self.bar_edge {
            BarEdge::Left => min_x,
            BarEdge::Right => max_x,
            _ => match self.media_position {
                MediaSlotPosition::Left => min_x,
                MediaSlotPosition::Right => max_x,
                MediaSlotPosition::Center => (min_x + max_x) * 0.5,
            },
        };
        let y = match self.bar_edge {
            BarEdge::Top => min_y,
            BarEdge::Bottom => max_y,
            _ => match self.media_position {
                MediaSlotPosition::Left => min_y,
                MediaSlotPosition::Right => max_y,
                MediaSlotPosition::Center => (min_y + max_y) * 0.5,
            },
        };

        let active = self.active_player();
        let pos = active.map_or(0.0, |p| p.position_secs);
        MediaControlsLayout {
            x,
            y,
            width: self.widget_width,
            height,
            show_lyrics: self.show_lyrics,
            active_lyric_index: self.lyrics.active_index(pos),
            lyrics_scroll_y: self.lyrics.scroll_offset(pos, 24.0, 120.0),
            player_count: meaningful.len(),
            active_player_id: active.map(|p| p.id.clone()),
            has_placeholder: meaningful.is_empty(),
        }
    }
}
