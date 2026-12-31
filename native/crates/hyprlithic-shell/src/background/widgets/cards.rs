//! Desktop card widgets: `weather`, `userCard`, `resources`, `media`, `calendar`,
//! `worldClock`, and `timers`.

use super::{CARD_HEIGHT_PX, CARD_SPACING_PX, CardSize, SINGLE_WIDTH_PX};

/// Threshold severity level for `ResourcesWidget`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricTone {
    Normal,
    Warning,
    Error,
}

/// Evaluates ratio thresholds (`>0.6` warn, `>0.9` err; reversed for battery `<=0.6`/`<=0.3`).
pub fn ratio_tone(ratio: f32, reverse_low: bool) -> MetricTone {
    if reverse_low {
        if ratio <= 0.3 {
            MetricTone::Error
        } else if ratio <= 0.6 {
            MetricTone::Warning
        } else {
            MetricTone::Normal
        }
    } else if ratio > 0.9 {
        MetricTone::Error
    } else if ratio > 0.6 {
        MetricTone::Warning
    } else {
        MetricTone::Normal
    }
}

/// Evaluates temperature thresholds (`>60°C` warn, `>80°C` err).
pub fn temp_tone(temp_c: f32) -> MetricTone {
    if temp_c > 80.0 {
        MetricTone::Error
    } else if temp_c > 60.0 {
        MetricTone::Warning
    } else {
        MetricTone::Normal
    }
}

/// Formats uptime seconds as `Xd, Xh, Xm`.
pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    format!("{days}d, {hours}h, {mins}m")
}

/// `WeatherWidget` (`1x1`, `1x2`, `1x3` default, `2x2`, `2x3`).
#[derive(Debug, Clone)]
pub struct WeatherWidgetState {
    pub size: CardSize,
    pub temp: String,
    pub feels_like: String,
    pub description: String,
    pub city: String,
    pub w_code: u16,
    pub humidity: String,
    pub wind: String,
    pub visibility: String,
    pub sunrise: String,
    pub sunset: String,
}

impl Default for WeatherWidgetState {
    fn default() -> Self {
        Self {
            size: CardSize::Size1x3,
            temp: String::new(),
            feels_like: String::new(),
            description: String::new(),
            city: String::new(),
            w_code: 0,
            humidity: String::new(),
            wind: String::new(),
            visibility: String::new(),
            sunrise: String::new(),
            sunset: String::new(),
        }
    }
}

/// Action triggered by `UserCardWidget` footer buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserCardAction {
    Lock,
    Settings,
    Power,
}

/// `UserCardWidget` (`1x1`, `1x2`, `2x2`, `2x3`).
#[derive(Debug, Clone)]
pub struct UserCardWidgetState {
    pub size: CardSize,
    pub username: String,
    pub display_name: String,
    pub hostname: String,
    pub avatar_path: String,
    pub banner_path: String,
    pub uptime_secs: u64,
    pub weather_quip: String,
}

impl Default for UserCardWidgetState {
    fn default() -> Self {
        Self {
            size: CardSize::Size2x2,
            username: "user".to_string(),
            display_name: String::new(),
            hostname: "linux".to_string(),
            avatar_path: String::new(),
            banner_path: String::new(),
            uptime_secs: 0,
            weather_quip: String::new(),
        }
    }
}

impl UserCardWidgetState {
    pub fn effective_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.username
        } else {
            &self.display_name
        }
    }

    pub fn uptime_text(&self) -> String {
        format_uptime(self.uptime_secs)
    }
}

/// `ResourcesWidget` (9 metric toggles, horizontal `cols<=4` or vertical `rows<=4`).
#[derive(Debug, Clone)]
pub struct ResourcesWidgetState {
    pub vertical: bool,
    pub show_cpu: bool,
    pub show_cpu_temp: bool,
    pub show_ram: bool,
    pub show_swap: bool,
    pub show_disk: bool,
    pub show_igpu: bool,
    pub show_dgpu: bool,
    pub show_battery: bool,
    pub show_network: bool,
    pub dgpu_suspended: bool,
}

impl Default for ResourcesWidgetState {
    fn default() -> Self {
        Self {
            vertical: false,
            show_cpu: true,
            show_cpu_temp: true,
            show_ram: true,
            show_swap: false,
            show_disk: true,
            show_igpu: true,
            show_dgpu: true,
            show_battery: true,
            show_network: true,
            dgpu_suspended: false,
        }
    }
}

impl ResourcesWidgetState {
    pub fn enabled_count(&self) -> usize {
        [
            self.show_cpu,
            self.show_cpu_temp,
            self.show_ram,
            self.show_swap,
            self.show_disk,
            self.show_igpu,
            self.show_dgpu,
            self.show_battery,
            self.show_network,
        ]
        .into_iter()
        .filter(|&v| v)
        .count()
    }

    pub fn grid_dimensions(&self) -> (usize, usize, f32, f32) {
        let count = self.enabled_count().max(1);
        let (cols, rows) = if self.vertical {
            let r = count.min(4);
            let c = count.div_ceil(4);
            (c, r)
        } else {
            let c = count.min(4);
            let r = count.div_ceil(4);
            (c, r)
        };
        let w = cols as f32 * SINGLE_WIDTH_PX + (cols - 1) as f32 * CARD_SPACING_PX;
        let h = rows as f32 * CARD_HEIGHT_PX + (rows - 1) as f32 * CARD_SPACING_PX;
        (cols, rows, w, h)
    }

    pub fn dgpu_display_label(&self, usage_pct: u32) -> String {
        if self.dgpu_suspended {
            "zzz".to_string()
        } else {
            format!("{usage_pct}%")
        }
    }
}

/// `MediaWidget` (`1x1`, `1x2`, `1x3` default with expandable `+264px` lyrics drawer, `2x2`, `2x3`).
pub const MEDIA_LYRICS_DRAWER_PX: f32 = 264.0;

#[derive(Debug, Clone)]
pub struct MediaWidgetState {
    pub size: CardSize,
    pub lyrics_expanded: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub art_url: String,
    pub position_ratio: f32,
}

impl Default for MediaWidgetState {
    fn default() -> Self {
        Self {
            size: CardSize::Size1x3,
            lyrics_expanded: false,
            playing: false,
            title: String::new(),
            artist: String::new(),
            art_url: String::new(),
            position_ratio: 0.0,
        }
    }
}

impl MediaWidgetState {
    pub fn dimensions(&self) -> (f32, f32) {
        let (w, mut h) = self.size.dimensions();
        if self.size == CardSize::Size1x3 && self.lyrics_expanded {
            h += MEDIA_LYRICS_DRAWER_PX;
        }
        (w, h)
    }
}

/// Single day cell inside the 42-cell Monday-first calendar grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarCell {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub in_current_month: bool,
}

/// `CalendarWidget` (`1x1`, `1x2`, `2x2`, `2x3`).
#[derive(Debug, Clone)]
pub struct CalendarWidgetState {
    pub size: CardSize,
    pub year: i32,
    pub month: u32,
}

impl Default for CalendarWidgetState {
    fn default() -> Self {
        Self {
            size: CardSize::Size2x2,
            year: 2026,
            month: 12,
        }
    }
}

impl CalendarWidgetState {
    pub fn prev_month(&mut self) {
        if self.month <= 1 {
            self.month = 12;
            self.year -= 1;
        } else {
            self.month -= 1;
        }
    }

    pub fn next_month(&mut self) {
        if self.month >= 12 {
            self.month = 1;
            self.year += 1;
        } else {
            self.month += 1;
        }
    }

    /// Generates exact Monday-first 42-cell matrix (6 weeks × 7 days).
    pub fn month_grid(&self) -> [CalendarCell; 42] {
        let (py, pm) = if self.month <= 1 {
            (self.year - 1, 12)
        } else {
            (self.year, self.month - 1)
        };
        let (ny, nm) = if self.month >= 12 {
            (self.year + 1, 1)
        } else {
            (self.year, self.month + 1)
        };
        let first_wd = weekday_monday_zero(self.year, self.month, 1) as i32;
        let dim = days_in_month(self.year, self.month) as i32;
        let prev_dim = days_in_month(py, pm) as i32;

        std::array::from_fn(|i| {
            let offset = i as i32 - first_wd;
            if offset < 0 {
                CalendarCell {
                    year: py,
                    month: pm,
                    day: (prev_dim + offset + 1) as u32,
                    in_current_month: false,
                }
            } else if offset >= dim {
                CalendarCell {
                    year: ny,
                    month: nm,
                    day: (offset - dim + 1) as u32,
                    in_current_month: false,
                }
            } else {
                CalendarCell {
                    year: self.year,
                    month: self.month,
                    day: (offset + 1) as u32,
                    in_current_month: true,
                }
            }
        })
    }
}

pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub const fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(year) { 29 } else { 28 },
        _ => 30,
    }
}

/// Sakamoto's algorithm converted to Monday = 0 .. Sunday = 6.
pub fn weekday_monday_zero(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sun0 = (y + y / 4 - y / 100 + y / 400 + T[(month - 1).clamp(0, 11) as usize] + day as i32)
        .rem_euclid(7) as u32;
    (sun0 + 6) % 7
}

/// `WorldClockWidget` (`2x2` w/ flip settings back-face, or `4x1` row/column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldClockEntry {
    pub city: String,
    pub tz_id: String,
    pub utc_offset_mins: i32,
}

#[derive(Debug, Clone)]
pub struct WorldClockWidgetState {
    pub compact_strip: bool,
    pub vertical: bool,
    pub clock_count: usize,
    pub showing_settings: bool,
    pub search_query: String,
    pub entries: Vec<WorldClockEntry>,
}

impl Default for WorldClockWidgetState {
    fn default() -> Self {
        Self {
            compact_strip: false,
            vertical: false,
            clock_count: 4,
            showing_settings: false,
            search_query: String::new(),
            entries: Vec::new(),
        }
    }
}

impl WorldClockWidgetState {
    pub fn set_clock_count(&mut self, count: usize) {
        self.clock_count = count.clamp(1, 4);
    }

    pub fn visible_entries(&self) -> &[WorldClockEntry] {
        let cap = self.clock_count.clamp(1, 4).min(self.entries.len());
        &self.entries[..cap]
    }
}

/// `TimerWidget` — 3 cards (`Pomodoro`, `Stopwatch`, `Countdown`), `3x1` or `1x3`.
#[derive(Debug, Clone, Default)]
pub struct TimerWidgetState {
    pub vertical: bool,
    pub pomodoro_running: bool,
    pub pomodoro_remaining_secs: u64,
    pub stopwatch_running: bool,
    pub stopwatch_centisecs: u64,
    pub countdown_running: bool,
    pub countdown_remaining_secs: u64,
}

impl TimerWidgetState {
    pub fn countdown_add_minutes(&mut self, minutes: u64) {
        self.countdown_remaining_secs = self
            .countdown_remaining_secs
            .saturating_add(minutes.saturating_mul(60));
    }

    pub fn stopwatch_seconds(&self) -> f64 {
        self.stopwatch_centisecs as f64 / 100.0
    }

    pub fn dimensions(&self) -> (f32, f32) {
        if self.vertical {
            (SINGLE_WIDTH_PX, CARD_HEIGHT_PX * 3.0 + CARD_SPACING_PX * 2.0)
        } else {
            (SINGLE_WIDTH_PX * 3.0 + CARD_SPACING_PX * 2.0, CARD_HEIGHT_PX)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_grid_is_monday_first_42_cells() {
        let cal = CalendarWidgetState {
            size: CardSize::Size2x2,
            year: 2026,
            month: 12,
        };
        let grid = cal.month_grid();
        assert_eq!(grid.len(), 42);
        // 2026-12-01 is Tuesday (monday-zero index 1)
        assert_eq!(grid[0].month, 11);
        assert_eq!(grid[0].day, 30);
        assert!(!grid[0].in_current_month);
        assert_eq!(grid[1].month, 12);
        assert_eq!(grid[1].day, 1);
        assert!(grid[1].in_current_month);
    }

    #[test]
    fn resources_thresholds_and_media_drawer() {
        assert_eq!(ratio_tone(0.95, false), MetricTone::Error);
        assert_eq!(ratio_tone(0.25, true), MetricTone::Error);
        assert_eq!(temp_tone(65.0), MetricTone::Warning);
        let res = ResourcesWidgetState {
            dgpu_suspended: true,
            ..ResourcesWidgetState::default()
        };
        assert_eq!(res.dgpu_display_label(40), "zzz");
        assert_eq!(res.grid_dimensions().0, 4);
        assert_eq!(format_uptime(90_061), "1d, 1h, 1m");

        let mut media = MediaWidgetState::default();
        assert_eq!(media.dimensions(), (420.0, 120.0));
        media.lyrics_expanded = true;
        assert_eq!(media.dimensions(), (420.0, 384.0));
    }
}
