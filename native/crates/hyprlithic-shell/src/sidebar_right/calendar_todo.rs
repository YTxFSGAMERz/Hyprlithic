//! Calendar, World Clock, Timer/Pomodoro/Stopwatch, Todo list, and Notes scratchpad.
//!
//! Mirrors `BottomWidgetGroup.qml`, `calendar/calendar_layout.js`, `todo/TodoWidget.qml`,
//! `pomodoro/PomodoroTimer.qml`, and `pomodoro/Stopwatch.qml`.

/// Tabs inside the bottom widget group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BottomGroupTab {
    #[default]
    Calendar,
    Todo,
    Timer,
    WorldClock,
    Notes,
}

impl BottomGroupTab {
    pub const ALL: [Self; 5] = [
        Self::Calendar,
        Self::Todo,
        Self::Timer,
        Self::WorldClock,
        Self::Notes,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Calendar => "Calendar",
            Self::Todo => "To Do",
            Self::Timer => "Timer",
            Self::WorldClock => "World Clock",
            Self::Notes => "Notes",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Calendar => "calendar_month",
            Self::Todo => "done_outline",
            Self::Timer => "schedule",
            Self::WorldClock => "public",
            Self::Notes => "edit_note",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Calendar => Self::Todo,
            Self::Todo => Self::Timer,
            Self::Timer => Self::WorldClock,
            Self::WorldClock => Self::Notes,
            Self::Notes => Self::Calendar,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Calendar => Self::Notes,
            Self::Todo => Self::Calendar,
            Self::Timer => Self::Todo,
            Self::WorldClock => Self::Timer,
            Self::Notes => Self::WorldClock,
        }
    }
}

/// Calendar date (year, month `1..=12`, day `1..=31`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl CalendarDate {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }

    pub const fn is_leap_year(year: i32) -> bool {
        year % 400 == 0 || (year % 4 == 0 && year % 100 != 0)
    }

    pub const fn days_in_month(year: i32, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if Self::is_leap_year(year) {
                    29
                } else {
                    28
                }
            }
            _ => 30,
        }
    }

    /// Returns Monday-first weekday index (`0` = Mon .. `6` = Sun) using Sakamoto's algorithm.
    pub fn weekday_monday_first(self) -> u8 {
        const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let mut y = self.year;
        let m = self.month as usize;
        if m < 3 {
            y -= 1;
        }
        let sunday_first = (y + y / 4 - y / 100 + y / 400 + T[m - 1] + self.day as i32) % 7;
        let sunday_first = (sunday_first + 7) % 7;
        ((sunday_first + 6) % 7) as u8
    }

    pub const fn prev_month(year: i32, month: u8) -> (i32, u8) {
        if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        }
    }

    pub const fn next_month(year: i32, month: u8) -> (i32, u8) {
        if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        }
    }

    pub const fn month_name(month: u8) -> &'static str {
        match month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            12 => "December",
            _ => "Unknown",
        }
    }
}

pub const WEEKDAY_HEADERS_MONDAY_FIRST: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

/// One cell in the 6x7 Monday-first calendar grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarCell {
    pub date: CalendarDate,
    pub in_current_month: bool,
    pub is_today: bool,
    pub is_selected: bool,
}

/// Monthly Monday-first calendar widget state.
#[derive(Debug, Clone)]
pub struct CalendarState {
    pub today: CalendarDate,
    pub view_year: i32,
    pub view_month: u8,
    pub selected: CalendarDate,
}

impl Default for CalendarState {
    fn default() -> Self {
        let today = CalendarDate::new(2026, 12, 31);
        Self {
            today,
            view_year: today.year,
            view_month: today.month,
            selected: today,
        }
    }
}

impl CalendarState {
    pub fn new(today: CalendarDate) -> Self {
        Self {
            today,
            view_year: today.year,
            view_month: today.month,
            selected: today,
        }
    }

    pub fn month_title(&self) -> String {
        format!(
            "{} {}",
            CalendarDate::month_name(self.view_month),
            self.view_year
        )
    }

    pub fn prev_month(&mut self) {
        let (y, m) = CalendarDate::prev_month(self.view_year, self.view_month);
        self.view_year = y;
        self.view_month = m;
    }

    pub fn next_month(&mut self) {
        let (y, m) = CalendarDate::next_month(self.view_year, self.view_month);
        self.view_year = y;
        self.view_month = m;
    }

    pub fn jump_today(&mut self) {
        self.view_year = self.today.year;
        self.view_month = self.today.month;
        self.selected = self.today;
    }

    pub fn select_date(&mut self, date: CalendarDate) {
        self.selected = date;
        self.view_year = date.year;
        self.view_month = date.month;
    }

    pub fn move_selected_days(&mut self, delta: i32) {
        let mut y = self.selected.year;
        let mut m = self.selected.month;
        let mut d = self.selected.day as i32 + delta;

        while d > CalendarDate::days_in_month(y, m) as i32 {
            d -= CalendarDate::days_in_month(y, m) as i32;
            let (ny, nm) = CalendarDate::next_month(y, m);
            y = ny;
            m = nm;
        }
        while d < 1 {
            let (py, pm) = CalendarDate::prev_month(y, m);
            y = py;
            m = pm;
            d += CalendarDate::days_in_month(y, m) as i32;
        }
        self.select_date(CalendarDate::new(y, m, d as u8));
    }

    /// Generates the 6 rows × 7 columns Monday-first calendar grid.
    pub fn grid(&self) -> [[CalendarCell; 7]; 6] {
        let first_of_month = CalendarDate::new(self.view_year, self.view_month, 1);
        let leading_days = first_of_month.weekday_monday_first() as i32;
        let days_in_curr = CalendarDate::days_in_month(self.view_year, self.view_month);
        let (prev_y, prev_m) = CalendarDate::prev_month(self.view_year, self.view_month);
        let days_in_prev = CalendarDate::days_in_month(prev_y, prev_m);
        let (next_y, next_m) = CalendarDate::next_month(self.view_year, self.view_month);

        let mut cells = [[CalendarCell {
            date: first_of_month,
            in_current_month: false,
            is_today: false,
            is_selected: false,
        }; 7]; 6];

        for idx in 0..42 {
            let offset = idx as i32 - leading_days;
            let (date, in_current) = if offset < 0 {
                let day = (days_in_prev as i32 + offset + 1) as u8;
                (CalendarDate::new(prev_y, prev_m, day), false)
            } else if offset < days_in_curr as i32 {
                (
                    CalendarDate::new(self.view_year, self.view_month, (offset + 1) as u8),
                    true,
                )
            } else {
                let day = (offset - days_in_curr as i32 + 1) as u8;
                (CalendarDate::new(next_y, next_m, day), false)
            };

            cells[idx / 7][idx % 7] = CalendarCell {
                date,
                in_current_month: in_current,
                is_today: date == self.today,
                is_selected: date == self.selected,
            };
        }
        cells
    }
}

/// A world clock entry stored as fixed UTC offset minutes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldClockEntry {
    pub id: u32,
    pub city: String,
    pub tz_label: String,
    pub utc_offset_minutes: i32,
}

impl WorldClockEntry {
    /// Formats local `HH:MM` given current UTC minutes since midnight (`0..1440`).
    pub fn format_time(&self, utc_minutes_of_day: i32) -> (String, i32) {
        let total = utc_minutes_of_day + self.utc_offset_minutes;
        let day_shift = total.div_euclid(1440);
        let mod_min = total.rem_euclid(1440);
        let h = mod_min / 60;
        let m = mod_min % 60;
        (format!("{h:02}:{m:02}"), day_shift)
    }
}

/// World clock list state.
#[derive(Debug, Clone)]
pub struct WorldClockState {
    pub entries: Vec<WorldClockEntry>,
    next_id: u32,
}

impl Default for WorldClockState {
    fn default() -> Self {
        Self {
            entries: vec![
                WorldClockEntry {
                    id: 1,
                    city: "UTC".to_string(),
                    tz_label: "UTC+0".to_string(),
                    utc_offset_minutes: 0,
                },
                WorldClockEntry {
                    id: 2,
                    city: "New York".to_string(),
                    tz_label: "EST".to_string(),
                    utc_offset_minutes: -5 * 60,
                },
                WorldClockEntry {
                    id: 3,
                    city: "Tokyo".to_string(),
                    tz_label: "JST".to_string(),
                    utc_offset_minutes: 9 * 60,
                },
            ],
            next_id: 4,
        }
    }
}

impl WorldClockState {
    pub fn add(
        &mut self,
        city: impl Into<String>,
        tz_label: impl Into<String>,
        utc_offset_minutes: i32,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.entries.push(WorldClockEntry {
            id,
            city: city.into(),
            tz_label: tz_label.into(),
            utc_offset_minutes: utc_offset_minutes.clamp(-12 * 60, 14 * 60),
        });
        id
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }
}

/// Active phase of the Pomodoro timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PomodoroPhase {
    #[default]
    Focus,
    ShortBreak,
    LongBreak,
}

impl PomodoroPhase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::ShortBreak => "Short Break",
            Self::LongBreak => "Long Break",
        }
    }
}

/// Pomodoro timer state matching `pomodoro/PomodoroTimer.qml`.
#[derive(Debug, Clone)]
pub struct PomodoroState {
    pub focus_secs: u32,
    pub short_break_secs: u32,
    pub long_break_secs: u32,
    pub cycles_before_long: u32,
    pub phase: PomodoroPhase,
    pub remaining_secs: u32,
    pub running: bool,
    pub completed_cycles: u32,
}

impl Default for PomodoroState {
    fn default() -> Self {
        Self {
            focus_secs: 25 * 60,
            short_break_secs: 5 * 60,
            long_break_secs: 15 * 60,
            cycles_before_long: 4,
            phase: PomodoroPhase::Focus,
            remaining_secs: 25 * 60,
            running: false,
            completed_cycles: 0,
        }
    }
}

impl PomodoroState {
    pub fn set_focus_minutes(&mut self, minutes: u32) {
        let mins = minutes.clamp(1, 120);
        self.focus_secs = mins * 60;
        if !self.running && self.phase == PomodoroPhase::Focus {
            self.remaining_secs = self.focus_secs;
        }
    }

    pub fn toggle(&mut self) {
        self.running = !self.running;
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.phase = PomodoroPhase::Focus;
        self.remaining_secs = self.focus_secs;
        self.completed_cycles = 0;
    }

    /// Advances to the next phase immediately.
    pub fn skip_phase(&mut self) -> PomodoroPhase {
        self.running = false;
        match self.phase {
            PomodoroPhase::Focus => {
                self.completed_cycles += 1;
                if self.cycles_before_long > 0
                    && self.completed_cycles.is_multiple_of(self.cycles_before_long)
                {
                    self.phase = PomodoroPhase::LongBreak;
                    self.remaining_secs = self.long_break_secs;
                } else {
                    self.phase = PomodoroPhase::ShortBreak;
                    self.remaining_secs = self.short_break_secs;
                }
            }
            PomodoroPhase::ShortBreak | PomodoroPhase::LongBreak => {
                self.phase = PomodoroPhase::Focus;
                self.remaining_secs = self.focus_secs;
            }
        }
        self.phase
    }

    /// Ticks by `elapsed_secs`. Returns `Some(completed_phase)` if a phase finished.
    pub fn tick(&mut self, elapsed_secs: u32) -> Option<PomodoroPhase> {
        if !self.running || elapsed_secs == 0 {
            return None;
        }
        if elapsed_secs >= self.remaining_secs {
            let finished = self.phase;
            self.skip_phase();
            Some(finished)
        } else {
            self.remaining_secs -= elapsed_secs;
            None
        }
    }

    pub fn format_remaining(&self) -> String {
        let m = self.remaining_secs / 60;
        let s = self.remaining_secs % 60;
        format!("{m:02}:{s:02}")
    }
}

/// Simple countdown timer alongside Pomodoro & Stopwatch.
#[derive(Debug, Clone)]
pub struct CountdownTimerState {
    pub label: String,
    pub duration_secs: u32,
    pub remaining_secs: u32,
    pub running: bool,
}

impl Default for CountdownTimerState {
    fn default() -> Self {
        Self {
            label: "Timer".to_string(),
            duration_secs: 5 * 60,
            remaining_secs: 5 * 60,
            running: false,
        }
    }
}

impl CountdownTimerState {
    pub fn set_duration_secs(&mut self, secs: u32) {
        self.duration_secs = secs.max(1);
        if !self.running {
            self.remaining_secs = self.duration_secs;
        }
    }

    pub fn add_seconds(&mut self, delta: u32) {
        self.remaining_secs = self.remaining_secs.saturating_add(delta);
        if self.remaining_secs > self.duration_secs {
            self.duration_secs = self.remaining_secs;
        }
    }

    pub fn toggle(&mut self) {
        if self.remaining_secs > 0 {
            self.running = !self.running;
        }
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.remaining_secs = self.duration_secs;
    }

    /// Returns `true` when the countdown hits zero on this tick.
    pub fn tick(&mut self, elapsed_secs: u32) -> bool {
        if !self.running || elapsed_secs == 0 {
            return false;
        }
        if elapsed_secs >= self.remaining_secs {
            self.remaining_secs = 0;
            self.running = false;
            true
        } else {
            self.remaining_secs -= elapsed_secs;
            false
        }
    }
}

/// Stopwatch state matching `pomodoro/Stopwatch.qml` (centisecond resolution).
#[derive(Debug, Clone, Default)]
pub struct StopwatchState {
    pub elapsed_cs: u64,
    pub running: bool,
    pub laps: Vec<u64>,
}

impl StopwatchState {
    pub fn toggle(&mut self) {
        self.running = !self.running;
    }

    pub fn tick_cs(&mut self, delta_cs: u64) {
        if self.running {
            self.elapsed_cs = self.elapsed_cs.saturating_add(delta_cs);
        }
    }

    pub fn record_lap(&mut self) -> Option<u64> {
        if !self.running && self.elapsed_cs == 0 {
            return None;
        }
        self.laps.push(self.elapsed_cs);
        Some(self.elapsed_cs)
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.elapsed_cs = 0;
        self.laps.clear();
    }

    pub fn format_elapsed(cs: u64) -> String {
        let total_secs = cs / 100;
        let minutes = total_secs / 60;
        let seconds = total_secs % 60;
        let centis = cs % 100;
        format!("{minutes:02}:{seconds:02}.{centis:02}")
    }

    /// Returns `(lap_number_1_based, cumulative_cs, delta_cs)` newest-first.
    pub fn formatted_laps(&self) -> Vec<(usize, u64, u64)> {
        let mut out = Vec::with_capacity(self.laps.len());
        for (i, &lap_time) in self.laps.iter().enumerate().rev() {
            let prev = if i > 0 { self.laps[i - 1] } else { 0 };
            out.push((i + 1, lap_time, lap_time.saturating_sub(prev)));
        }
        out
    }
}

/// Sub-tab inside the Timer panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimerMode {
    #[default]
    Pomodoro,
    Countdown,
    Stopwatch,
}

/// Todo priority level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum TodoPriority {
    Low,
    #[default]
    Medium,
    High,
}

impl TodoPriority {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::Low,
        }
    }
}

/// Todo visibility filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TodoFilter {
    #[default]
    Unfinished,
    Done,
    All,
}

/// A single todo item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub priority: TodoPriority,
    pub created_seq: u64,
}

/// Todo list state matching `todo/TodoWidget.qml` with priority & filtering.
#[derive(Debug, Clone, Default)]
pub struct TodoState {
    pub items: Vec<TodoItem>,
    pub filter: TodoFilter,
    pub add_dialog_open: bool,
    pub draft_text: String,
    pub draft_priority: TodoPriority,
    pub selected_index: usize,
    next_id: u64,
}

impl TodoState {
    pub fn add_task(&mut self, text: impl Into<String>, priority: TodoPriority) -> Option<u64> {
        let trimmed = text.into().trim().to_string();
        if trimmed.is_empty() {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(TodoItem {
            id,
            text: trimmed,
            done: false,
            priority,
            created_seq: id,
        });
        Some(id)
    }

    pub fn submit_draft(&mut self) -> Option<u64> {
        let text = std::mem::take(&mut self.draft_text);
        let priority = self.draft_priority;
        let id = self.add_task(text, priority)?;
        self.draft_priority = TodoPriority::Medium;
        self.add_dialog_open = false;
        self.filter = TodoFilter::Unfinished;
        Some(id)
    }

    pub fn toggle_done(&mut self, id: u64) -> Option<bool> {
        let item = self.items.iter_mut().find(|i| i.id == id)?;
        item.done = !item.done;
        Some(item.done)
    }

    pub fn set_priority(&mut self, id: u64, priority: TodoPriority) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.priority = priority;
            true
        } else {
            false
        }
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        let changed = self.items.len() != before;
        if changed {
            let len = self.visible_items().len();
            if len == 0 {
                self.selected_index = 0;
            } else if self.selected_index >= len {
                self.selected_index = len - 1;
            }
        }
        changed
    }

    pub fn clear_completed(&mut self) -> usize {
        let before = self.items.len();
        self.items.retain(|i| !i.done);
        before - self.items.len()
    }

    pub fn remaining_count(&self) -> usize {
        self.items.iter().filter(|i| !i.done).count()
    }

    pub fn done_count(&self) -> usize {
        self.items.iter().filter(|i| i.done).count()
    }

    pub fn visible_items(&self) -> Vec<&TodoItem> {
        let mut list: Vec<&TodoItem> = self
            .items
            .iter()
            .filter(|i| match self.filter {
                TodoFilter::Unfinished => !i.done,
                TodoFilter::Done => i.done,
                TodoFilter::All => true,
            })
            .collect();
        list.sort_by(|a, b| {
            a.done
                .cmp(&b.done)
                .then_with(|| b.priority.cmp(&a.priority))
                .then_with(|| a.created_seq.cmp(&b.created_seq))
        });
        list
    }

    pub fn set_filter(&mut self, filter: TodoFilter) {
        self.filter = filter;
        self.selected_index = 0;
    }

    pub fn select_next(&mut self) {
        let len = self.visible_items().len();
        if len > 0 {
            self.selected_index = (self.selected_index + 1) % len;
        }
    }

    pub fn select_prev(&mut self) {
        let len = self.visible_items().len();
        if len > 0 {
            self.selected_index = if self.selected_index == 0 {
                len - 1
            } else {
                self.selected_index - 1
            };
        }
    }
}

/// Scratchpad notes state.
#[derive(Debug, Clone, Default)]
pub struct NotesState {
    pub title: String,
    pub body: String,
    pub dirty: bool,
    undo_clear_snapshot: Option<(String, String)>,
}

impl NotesState {
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
        self.dirty = true;
    }

    pub fn set_body(&mut self, body: impl Into<String>) {
        self.body = body.into();
        self.dirty = true;
    }

    pub fn append_line(&mut self, line: &str) {
        if !self.body.is_empty() && !self.body.ends_with('\n') {
            self.body.push('\n');
        }
        self.body.push_str(line);
        self.dirty = true;
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    pub fn clear(&mut self) {
        if !self.title.is_empty() || !self.body.is_empty() {
            self.undo_clear_snapshot = Some((
                std::mem::take(&mut self.title),
                std::mem::take(&mut self.body),
            ));
            self.dirty = true;
        }
    }

    pub fn undo_clear(&mut self) -> bool {
        if let Some((title, body)) = self.undo_clear_snapshot.take() {
            self.title = title;
            self.body = body;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn word_count(&self) -> usize {
        self.body.split_whitespace().count()
    }

    pub fn char_count(&self) -> usize {
        self.body.chars().count()
    }
}

/// Actions emitted by the calendar / todo / timer / world clock / notes panels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarTodoAction {
    TodoAdded(u64),
    TodoToggled { id: u64, done: bool },
    TodoDeleted(u64),
    PomodoroPhaseCompleted(PomodoroPhase),
    CountdownFinished,
    NotesSaved { title: String, body: String },
}

/// Combined state for the bottom widget group.
#[derive(Debug, Clone, Default)]
pub struct CalendarTodoState {
    pub active_tab: BottomGroupTab,
    pub collapsed: bool,
    pub calendar: CalendarState,
    pub world_clock: WorldClockState,
    pub timer_mode: TimerMode,
    pub pomodoro: PomodoroState,
    pub countdown: CountdownTimerState,
    pub stopwatch: StopwatchState,
    pub todo: TodoState,
    pub notes: NotesState,
}

impl CalendarTodoState {
    pub fn collapsed_summary(&self, formatted_date: &str) -> String {
        let remaining = self.todo.remaining_count();
        format!("{formatted_date}   •   {remaining} tasks")
    }
}
