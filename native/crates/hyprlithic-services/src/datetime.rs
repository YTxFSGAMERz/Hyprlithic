use chrono::{DateTime, FixedOffset, Local, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Clock snapshot matching `spec-sys.md` `DateTime` contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateTimeSnapshot {
    pub time: String,
    pub short_date: String,
    pub date: String,
    pub long_date: String,
    pub collapsed_calendar_format: String,
    pub use_12_hour_format: bool,
    pub hour24: u32,
    pub hour12: u32,
    pub minute: u32,
    pub second: u32,
    pub hour_str: String,
    pub minute_str: String,
    pub digits: [u8; 4],
    pub uptime: String,
}

impl DateTimeSnapshot {
    /// Captures the current local wall clock and `/proc/uptime`.
    pub fn now(use_12_hour_format: bool) -> Self {
        let uptime_secs = read_uptime_secs(Path::new("/proc/uptime")).unwrap_or(0);
        Self::from_local(Local::now(), use_12_hour_format, uptime_secs)
    }

    /// Formats a snapshot deterministically from a `DateTime<Local>` and uptime seconds.
    pub fn from_local(dt: DateTime<Local>, use_12_hour_format: bool, uptime_secs: u64) -> Self {
        let hour24 = dt.hour();
        let hour12 = match hour24 % 12 {
            0 => 12,
            h => h,
        };
        let display_hour = if use_12_hour_format { hour12 } else { hour24 };
        let minute = dt.minute();
        let second = dt.second();

        let time = if use_12_hour_format {
            dt.format("%-I:%M %p").to_string()
        } else {
            dt.format("%H:%M").to_string()
        };
        let short_date = dt.format("%d/%m").to_string();
        let date = dt.format("%a, %b %-d").to_string();
        let long_date = dt.format("%A, %B %-d, %Y").to_string();
        let collapsed_calendar_format = dt.format("%a, %b %-d").to_string();

        let hour_str = format!("{display_hour:02}");
        let minute_str = format!("{minute:02}");
        let digits = [
            (display_hour / 10) as u8,
            (display_hour % 10) as u8,
            (minute / 10) as u8,
            (minute % 10) as u8,
        ];

        Self {
            time,
            short_date,
            date,
            long_date,
            collapsed_calendar_format,
            use_12_hour_format,
            hour24,
            hour12,
            minute,
            second,
            hour_str,
            minute_str,
            digits,
            uptime: format_uptime(uptime_secs),
        }
    }
}

/// Parses seconds from `/proc/uptime` contents.
pub fn parse_uptime_secs(contents: &str) -> Option<u64> {
    contents
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v as u64)
}

/// Reads uptime seconds from a `/proc/uptime`-style file.
pub fn read_uptime_secs(path: &Path) -> Option<u64> {
    let raw = fs::read_to_string(path).ok()?;
    parse_uptime_secs(&raw)
}

/// Formats uptime as `"Xd, Xh, Xm"` (omitting leading zero days/hours cleanly).
pub fn format_uptime(total_secs: u64) -> String {
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d, {hours}h, {mins}m")
    } else if hours > 0 {
        format!("{hours}h, {mins}m")
    } else {
        format!("{mins}m")
    }
}

/// Static world-clock zone entry (no external tzdb dependency).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldClockZone {
    pub id: String,
    pub label: String,
    pub utc_offset_minutes: i32,
}

/// Resolved time readout for a world-clock entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldClockReading {
    pub id: String,
    pub label: String,
    pub time: String,
    pub offset_label: String,
    pub day_delta: i32,
    pub is_daytime: bool,
}

/// Built-in world clock catalog covering common global cities.
pub fn default_world_clock_zones() -> Vec<WorldClockZone> {
    let rows = [
        ("UTC", "UTC", 0),
        ("America/New_York", "New York", -300),
        ("America/Chicago", "Chicago", -360),
        ("America/Denver", "Denver", -420),
        ("America/Los_Angeles", "Los Angeles", -480),
        ("America/Toronto", "Toronto", -300),
        ("America/Sao_Paulo", "São Paulo", -180),
        ("Europe/London", "London", 0),
        ("Europe/Paris", "Paris", 60),
        ("Europe/Berlin", "Berlin", 60),
        ("Europe/Moscow", "Moscow", 180),
        ("Africa/Cairo", "Cairo", 120),
        ("Asia/Dubai", "Dubai", 240),
        ("Asia/Kolkata", "Kolkata", 330),
        ("Asia/Singapore", "Singapore", 480),
        ("Asia/Shanghai", "Shanghai", 480),
        ("Asia/Tokyo", "Tokyo", 540),
        ("Asia/Seoul", "Seoul", 540),
        ("Australia/Sydney", "Sydney", 600),
        ("Pacific/Auckland", "Auckland", 720),
    ];
    rows.into_iter()
        .map(|(id, label, offset)| WorldClockZone {
            id: id.to_string(),
            label: label.to_string(),
            utc_offset_minutes: offset,
        })
        .collect()
}

/// Evaluates a world clock zone against `utc_now` and a reference local offset.
pub fn format_world_clock(
    zone: &WorldClockZone,
    utc_now: DateTime<Utc>,
    local_offset_minutes: i32,
    use_12_hour: bool,
) -> WorldClockReading {
    let offset = FixedOffset::east_opt(zone.utc_offset_minutes * 60)
        .unwrap_or_else(|| FixedOffset::east_opt(0).expect("UTC offset valid"));
    let target = utc_now.with_timezone(&offset);
    let local_offset = FixedOffset::east_opt(local_offset_minutes * 60)
        .unwrap_or_else(|| FixedOffset::east_opt(0).expect("UTC offset valid"));
    let local_date = utc_now.with_timezone(&local_offset).date_naive();
    let day_delta = (target.date_naive() - local_date).num_days() as i32;

    let time = if use_12_hour {
        target.format("%-I:%M %p").to_string()
    } else {
        target.format("%H:%M").to_string()
    };
    let sign = if zone.utc_offset_minutes >= 0 { "+" } else { "-" };
    let abs = zone.utc_offset_minutes.unsigned_abs();
    let offset_label = if abs % 60 == 0 {
        format!("UTC{sign}{}", abs / 60)
    } else {
        format!("UTC{sign}{}:{:02}", abs / 60, abs % 60)
    };
    let hour = target.hour();
    let is_daytime = (6..19).contains(&hour);

    WorldClockReading {
        id: zone.id.clone(),
        label: zone.label.clone(),
        time,
        offset_label,
        day_delta,
        is_daytime,
    }
}

/// Pomodoro phase enum matching `TimerService`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PomodoroPhase {
    Work,
    ShortBreak,
    LongBreak,
}

/// Active timer kind exposed to Dynamic Island (`DiTimers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerKind {
    Pomodoro,
    Countdown,
    Stopwatch,
}

impl TimerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TimerKind::Pomodoro => "pomodoro",
            TimerKind::Countdown => "countdown",
            TimerKind::Stopwatch => "stopwatch",
        }
    }
}

/// Events emitted by `TimerService::tick`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerEvent {
    PomodoroPhaseChanged(PomodoroPhase),
    CountdownFinished,
}

/// Combined Pomodoro + Countdown + Stopwatch state machine.
#[derive(Debug, Clone)]
pub struct TimerService {
    pub pomodoro_phase: PomodoroPhase,
    pub pomodoro_work_ms: u64,
    pub pomodoro_short_break_ms: u64,
    pub pomodoro_long_break_ms: u64,
    pub pomodoro_cycles_before_long: u32,
    pub pomodoro_completed_work: u32,
    pub pomodoro_remaining_ms: u64,
    pub pomodoro_running: bool,

    pub countdown_duration_ms: u64,
    pub countdown_remaining_ms: u64,
    pub countdown_running: bool,

    pub stopwatch_elapsed_ms: u64,
    pub stopwatch_running: bool,

    engaged_kind: Option<TimerKind>,
}

impl Default for TimerService {
    fn default() -> Self {
        let work = 25 * 60 * 1000;
        Self {
            pomodoro_phase: PomodoroPhase::Work,
            pomodoro_work_ms: work,
            pomodoro_short_break_ms: 5 * 60 * 1000,
            pomodoro_long_break_ms: 15 * 60 * 1000,
            pomodoro_cycles_before_long: 4,
            pomodoro_completed_work: 0,
            pomodoro_remaining_ms: work,
            pomodoro_running: false,
            countdown_duration_ms: 5 * 60 * 1000,
            countdown_remaining_ms: 5 * 60 * 1000,
            countdown_running: false,
            stopwatch_elapsed_ms: 0,
            stopwatch_running: false,
            engaged_kind: None,
        }
    }
}

impl TimerService {
    pub fn engaged_timer_kind(&self) -> Option<TimerKind> {
        self.engaged_kind
    }

    pub fn is_any_running(&self) -> bool {
        self.pomodoro_running || self.countdown_running || self.stopwatch_running
    }

    pub fn toggle_pomodoro(&mut self) {
        self.pomodoro_running = !self.pomodoro_running;
        if self.pomodoro_running {
            self.engaged_kind = Some(TimerKind::Pomodoro);
        }
    }

    pub fn reset_pomodoro(&mut self) {
        self.pomodoro_running = false;
        self.pomodoro_phase = PomodoroPhase::Work;
        self.pomodoro_completed_work = 0;
        self.pomodoro_remaining_ms = self.pomodoro_work_ms;
        if self.engaged_kind == Some(TimerKind::Pomodoro) {
            self.engaged_kind = self.fallback_running_kind();
        }
    }

    pub fn add_countdown_seconds(&mut self, secs: u64) {
        let delta = secs.saturating_mul(1000);
        self.countdown_duration_ms = self.countdown_duration_ms.saturating_add(delta);
        self.countdown_remaining_ms = self.countdown_remaining_ms.saturating_add(delta);
    }

    pub fn set_countdown_seconds(&mut self, secs: u64) {
        let ms = secs.saturating_mul(1000);
        self.countdown_duration_ms = ms;
        self.countdown_remaining_ms = ms;
        self.countdown_running = false;
    }

    pub fn toggle_countdown(&mut self) {
        if !self.countdown_running && self.countdown_remaining_ms == 0 {
            self.countdown_remaining_ms = self.countdown_duration_ms;
        }
        if self.countdown_remaining_ms > 0 {
            self.countdown_running = !self.countdown_running;
            if self.countdown_running {
                self.engaged_kind = Some(TimerKind::Countdown);
            }
        }
    }

    pub fn reset_countdown(&mut self) {
        self.countdown_running = false;
        self.countdown_remaining_ms = self.countdown_duration_ms;
        if self.engaged_kind == Some(TimerKind::Countdown) {
            self.engaged_kind = self.fallback_running_kind();
        }
    }

    pub fn toggle_stopwatch(&mut self) {
        self.stopwatch_running = !self.stopwatch_running;
        if self.stopwatch_running {
            self.engaged_kind = Some(TimerKind::Stopwatch);
        }
    }

    pub fn reset_stopwatch(&mut self) {
        self.stopwatch_running = false;
        self.stopwatch_elapsed_ms = 0;
        if self.engaged_kind == Some(TimerKind::Stopwatch) {
            self.engaged_kind = self.fallback_running_kind();
        }
    }

    /// Stops and clears the currently engaged timer (used by Dynamic Island stop button).
    pub fn stop_engaged(&mut self) {
        match self.engaged_kind {
            Some(TimerKind::Pomodoro) => self.reset_pomodoro(),
            Some(TimerKind::Countdown) => self.reset_countdown(),
            Some(TimerKind::Stopwatch) => self.reset_stopwatch(),
            None => {}
        }
    }

    /// Advances all running timers by `dt_ms` milliseconds.
    pub fn tick(&mut self, dt_ms: u64) -> Vec<TimerEvent> {
        let mut events = Vec::new();

        if self.pomodoro_running {
            if dt_ms >= self.pomodoro_remaining_ms {
                let next_phase = match self.pomodoro_phase {
                    PomodoroPhase::Work => {
                        self.pomodoro_completed_work += 1;
                        if self.pomodoro_completed_work % self.pomodoro_cycles_before_long.max(1) == 0 {
                            PomodoroPhase::LongBreak
                        } else {
                            PomodoroPhase::ShortBreak
                        }
                    }
                    PomodoroPhase::ShortBreak | PomodoroPhase::LongBreak => PomodoroPhase::Work,
                };
                self.pomodoro_phase = next_phase;
                self.pomodoro_remaining_ms = match next_phase {
                    PomodoroPhase::Work => self.pomodoro_work_ms,
                    PomodoroPhase::ShortBreak => self.pomodoro_short_break_ms,
                    PomodoroPhase::LongBreak => self.pomodoro_long_break_ms,
                };
                events.push(TimerEvent::PomodoroPhaseChanged(next_phase));
            } else {
                self.pomodoro_remaining_ms -= dt_ms;
            }
        }

        if self.countdown_running {
            if dt_ms >= self.countdown_remaining_ms {
                self.countdown_remaining_ms = 0;
                self.countdown_running = false;
                events.push(TimerEvent::CountdownFinished);
            } else {
                self.countdown_remaining_ms -= dt_ms;
            }
        }

        if self.stopwatch_running {
            self.stopwatch_elapsed_ms = self.stopwatch_elapsed_ms.saturating_add(dt_ms);
        }

        events
    }

    /// Formats the engaged timer's readout string (`MM:SS`, `HH:MM:SS`, or centiseconds).
    pub fn format_engaged(&self) -> String {
        match self.engaged_kind {
            Some(TimerKind::Pomodoro) => format_mm_ss(self.pomodoro_remaining_ms),
            Some(TimerKind::Countdown) => format_mm_ss(self.countdown_remaining_ms),
            Some(TimerKind::Stopwatch) => format_stopwatch_centis(self.stopwatch_elapsed_ms),
            None => "00:00".to_string(),
        }
    }

    fn fallback_running_kind(&self) -> Option<TimerKind> {
        if self.pomodoro_running {
            Some(TimerKind::Pomodoro)
        } else if self.countdown_running {
            Some(TimerKind::Countdown)
        } else if self.stopwatch_running {
            Some(TimerKind::Stopwatch)
        } else {
            None
        }
    }
}

/// Formats milliseconds as `MM:SS` or `H:MM:SS`.
pub fn format_mm_ss(ms: u64) -> String {
    let total_secs = ms.div_ceil(1000);
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

/// Formats elapsed milliseconds as `MM:SS.CC` (centiseconds).
pub fn format_stopwatch_centis(ms: u64) -> String {
    let centis = (ms / 10) % 100;
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}.{centis:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn uptime_and_snapshot_formatting() {
        assert_eq!(parse_uptime_secs("93784.55 1234.0"), Some(93784));
        assert_eq!(format_uptime(93784), "1d, 2h, 3m");
        assert_eq!(format_uptime(3720), "1h, 2m");
        assert_eq!(format_uptime(120), "2m");

        let dt = Local.with_ymd_and_hms(2026, 12, 30, 9, 5, 42).unwrap();
        let snap = DateTimeSnapshot::from_local(dt, true, 3720);
        assert_eq!(snap.digits, [0, 9, 0, 5]);
        assert_eq!(snap.hour_str, "09");
        assert_eq!(snap.minute_str, "05");
        assert_eq!(snap.uptime, "1h, 2m");
    }

    #[test]
    fn world_clock_handles_half_hour_offset_and_day_delta() {
        let utc = Utc.with_ymd_and_hms(2026, 12, 30, 22, 0, 0).unwrap();
        let ist = WorldClockZone {
            id: "Asia/Kolkata".into(),
            label: "Kolkata".into(),
            utc_offset_minutes: 330,
        };
        let reading = format_world_clock(&ist, utc, 0, false);
        assert_eq!(reading.time, "03:30");
        assert_eq!(reading.offset_label, "UTC+5:30");
        assert_eq!(reading.day_delta, 1);
        assert!(!reading.is_daytime);
    }

    #[test]
    fn timer_service_pomodoro_countdown_stopwatch() {
        let mut timers = TimerService::default();
        timers.pomodoro_work_ms = 1000;
        timers.pomodoro_remaining_ms = 1000;
        timers.toggle_pomodoro();
        assert_eq!(timers.engaged_timer_kind(), Some(TimerKind::Pomodoro));
        let ev = timers.tick(1000);
        assert_eq!(ev, vec![TimerEvent::PomodoroPhaseChanged(PomodoroPhase::ShortBreak)]);

        timers.set_countdown_seconds(2);
        timers.toggle_countdown();
        assert_eq!(timers.engaged_timer_kind(), Some(TimerKind::Countdown));
        let ev2 = timers.tick(2500);
        assert_eq!(ev2, vec![TimerEvent::CountdownFinished]);
        assert!(!timers.countdown_running);

        timers.toggle_stopwatch();
        timers.tick(12_340);
        assert_eq!(timers.format_engaged(), "00:12.34");
        timers.stop_engaged();
        assert_eq!(timers.stopwatch_elapsed_ms, 0);
    }
}
