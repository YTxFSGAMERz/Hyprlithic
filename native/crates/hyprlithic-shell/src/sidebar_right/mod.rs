#![allow(dead_code, unused_imports)]
//! `quickshell:sidebarRight` — right control center state, layout descriptors, and actions.
//!
//! Pure `std` implementation mirroring `modules/ii/sidebarRight/` so it compiles standalone
//! and integrates directly with `hyprlithic-shell` and the native renderer.

pub mod audio_mixer;
pub mod calendar_todo;
pub mod connectivity;
pub mod night_light_icon_picker;
pub mod notifications_center;
pub mod quick_toggles;

#[cfg(test)]
mod tests;

pub use audio_mixer::{
    AudioDevice, AudioMixerAction, AudioMixerMode, AudioMixerState, AudioStream,
};
pub use calendar_todo::{
    BottomGroupTab, CalendarCell, CalendarDate, CalendarState, CalendarTodoAction,
    CalendarTodoState, CountdownTimerState, NotesState, PomodoroPhase, PomodoroState,
    StopwatchState, TimerMode, TodoFilter, TodoItem, TodoPriority, TodoState, WorldClockEntry,
    WorldClockState, WEEKDAY_HEADERS_MONDAY_FIRST,
};
pub use connectivity::{
    BluetoothDevice, BluetoothState, ConnectivityAction, ConnectivityState, VpnProfile,
    VpnProtocol, VpnState, WifiNetwork, WifiPasswordPrompt, WifiSecurity, WifiState,
};
pub use night_light_icon_picker::{
    AutoSchedule, IconEntry, IconPickerAction, IconPickerState, NightLightAction, NightLightState,
};
pub use notifications_center::{
    NotificationActionButton, NotificationGroup, NotificationItem, NotificationUrgency,
    NotificationsCenterAction, NotificationsCenterState,
};
pub use quick_toggles::{
    PowerProfileKind, QuickToggleAction, QuickToggleDescriptor, QuickToggleShape,
    QuickTogglesState, ToggleKind, ToggleSlot, ToggleStyle,
};

pub const NAMESPACE: &str = "quickshell:sidebarRight";
pub const GLASS_NAMESPACE: &str = "hyprlithic-sidebar-right";
pub const LAYER_OVERLAY: u32 = 3;
pub const DEFAULT_WIDTH_PX: f32 = 460.0;
pub const PADDING_PX: f32 = 10.0;
pub const GAP_OUT_PX: f32 = 8.0;
pub const ELEVATION_MARGIN_PX: f32 = 6.0;
pub const HEADER_HEIGHT_PX: f32 = 52.0;
pub const TAB_BAR_HEIGHT_PX: f32 = 40.0;
pub const TOGGLE_TILE_HEIGHT_PX: f32 = 56.0;
pub const TOGGLE_SPACING_PX: f32 = 6.0;
pub const SLIDER_ROW_HEIGHT_PX: f32 = 36.0;
pub const BOTTOM_COLLAPSED_HEIGHT_PX: f32 = 48.0;
pub const BOTTOM_EXPANDED_HEIGHT_PX: f32 = 350.0;
pub const SECTION_FILL_MIN_HEIGHT_PX: f32 = 120.0;

/// Top-level tab selection inside the right sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarRightTab {
    #[default]
    Overview,
    Notifications,
    Connectivity,
    Audio,
    Calendar,
}

impl SidebarRightTab {
    pub const ALL: [Self; 5] = [
        Self::Overview,
        Self::Notifications,
        Self::Connectivity,
        Self::Audio,
        Self::Calendar,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Notifications => "Notifications",
            Self::Connectivity => "Network",
            Self::Audio => "Audio",
            Self::Calendar => "Calendar",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Overview => "dashboard",
            Self::Notifications => "notifications",
            Self::Connectivity => "wifi",
            Self::Audio => "volume_up",
            Self::Calendar => "calendar_month",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Overview => Self::Notifications,
            Self::Notifications => Self::Connectivity,
            Self::Connectivity => Self::Audio,
            Self::Audio => Self::Calendar,
            Self::Calendar => Self::Overview,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Overview => Self::Calendar,
            Self::Notifications => Self::Overview,
            Self::Connectivity => Self::Notifications,
            Self::Audio => Self::Connectivity,
            Self::Calendar => Self::Audio,
        }
    }
}

/// Modal dialog currently displayed on top of the right sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveDialog {
    #[default]
    None,
    AudioOutput,
    AudioInput,
    Wifi,
    Bluetooth,
    Vpn,
    NightLight,
    IconPicker,
}

/// Reorderable vertical sections matching `SidebarRightContent.defaultSectionOrder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidebarSectionKey {
    Banner,
    QuickToggles,
    Sliders,
    Media,
    Notifications,
    Bottom,
}

impl SidebarSectionKey {
    pub const DEFAULT_ORDER: [Self; 6] = [
        Self::Banner,
        Self::QuickToggles,
        Self::Sliders,
        Self::Media,
        Self::Notifications,
        Self::Bottom,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Banner => "banner",
            Self::QuickToggles => "quickToggles",
            Self::Sliders => "sliders",
            Self::Media => "media",
            Self::Notifications => "notifications",
            Self::Bottom => "bottom",
        }
    }
}

/// Quick header data (uptime, battery, distro icon, user/host, quick action buttons).
#[derive(Debug, Clone)]
pub struct QuickHeaderState {
    pub username: String,
    pub hostname: String,
    pub distro_icon: String,
    pub uptime_text: String,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
    pub edit_mode: bool,
    pub settings_open: bool,
    pub banner_enabled: bool,
}

impl Default for QuickHeaderState {
    fn default() -> Self {
        Self {
            username: String::new(),
            hostname: String::new(),
            distro_icon: "linux".to_string(),
            uptime_text: "0m".to_string(),
            battery_percent: None,
            battery_charging: false,
            edit_mode: false,
            settings_open: false,
            banner_enabled: false,
        }
    }
}

impl QuickHeaderState {
    pub fn uptime_badge(&self) -> String {
        format!("Up • {}", self.uptime_text)
    }

    pub fn battery_badge(&self) -> Option<String> {
        let pct = self.battery_percent?;
        if self.battery_charging {
            Some(format!("{pct}% ⚡"))
        } else {
            Some(format!("{pct}%"))
        }
    }
}

/// Inline quick sliders section state (volume, mic, brightness).
#[derive(Debug, Clone)]
pub struct QuickSlidersState {
    pub enabled: bool,
    pub show_volume: bool,
    pub show_mic: bool,
    pub show_brightness: bool,
    pub volume: f32,
    pub volume_muted: bool,
    pub mic: f32,
    pub mic_muted: bool,
    pub brightness: f32,
}

impl Default for QuickSlidersState {
    fn default() -> Self {
        Self {
            enabled: true,
            show_volume: true,
            show_mic: true,
            show_brightness: true,
            volume: 0.65,
            volume_muted: false,
            mic: 0.8,
            mic_muted: false,
            brightness: 0.75,
        }
    }
}

impl QuickSlidersState {
    pub fn is_visible(&self) -> bool {
        self.enabled && (self.show_volume || self.show_mic || self.show_brightness)
    }

    pub fn visible_count(&self) -> usize {
        if !self.enabled {
            return 0;
        }
        usize::from(self.show_volume)
            + usize::from(self.show_mic)
            + usize::from(self.show_brightness)
    }
}

/// Simple rectangle descriptor for renderer layout handoff.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A renderable section slot produced by `SidebarRightState::build_layout`.
#[derive(Debug, Clone, PartialEq)]
pub struct SidebarDrawItem {
    pub section: SidebarSectionKey,
    pub rect: RectF,
    pub corner_radius: f32,
}

/// Full layout snapshot for rendering the right sidebar.
#[derive(Debug, Clone, PartialEq)]
pub struct SidebarRightLayout {
    pub visible: bool,
    pub panel_rect: RectF,
    pub header_rect: RectF,
    pub tab_bar_rect: RectF,
    pub items: Vec<SidebarDrawItem>,
    pub active_dialog: ActiveDialog,
    pub toggle_rows: Vec<Vec<QuickToggleDescriptor>>,
}

/// Keyboard events handled by `SidebarRightState::handle_key`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarKey {
    Escape,
    Tab,
    BackTab,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Enter,
}

/// Unified typed actions emitted by the right sidebar to the host shell/services.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarRightAction {
    VisibilityChanged(bool),
    TabChanged(SidebarRightTab),
    DialogChanged(ActiveDialog),
    OpenSettings,
    OpenPowerSession,
    ReloadShell,
    ToggleEditMode(bool),
    SectionOrderChanged(Vec<SidebarSectionKey>),
    QuickToggle(QuickToggleAction),
    Connectivity(ConnectivityAction),
    AudioMixer(AudioMixerAction),
    CalendarTodo(CalendarTodoAction),
    Notifications(NotificationsCenterAction),
    NightLight(NightLightAction),
    IconPicker(IconPickerAction),
    SetQuickVolume(f32),
    SetQuickMic(f32),
    SetQuickBrightness(f32),
}

/// Root state for the right sidebar (`quickshell:sidebarRight`).
#[derive(Debug, Clone)]
pub struct SidebarRightState {
    pub open: bool,
    pub width_px: f32,
    pub active_tab: SidebarRightTab,
    pub active_dialog: ActiveDialog,
    pub section_order: Vec<SidebarSectionKey>,
    pub media_active: bool,
    pub header: QuickHeaderState,
    pub sliders: QuickSlidersState,
    pub quick_toggles: QuickTogglesState,
    pub connectivity: ConnectivityState,
    pub audio_mixer: AudioMixerState,
    pub calendar_todo: CalendarTodoState,
    pub notifications_center: NotificationsCenterState,
    pub night_light: NightLightState,
    pub icon_picker: IconPickerState,
    pending_actions: Vec<SidebarRightAction>,
}

impl Default for SidebarRightState {
    fn default() -> Self {
        Self {
            open: false,
            width_px: DEFAULT_WIDTH_PX,
            active_tab: SidebarRightTab::Overview,
            active_dialog: ActiveDialog::None,
            section_order: SidebarSectionKey::DEFAULT_ORDER.to_vec(),
            media_active: false,
            header: QuickHeaderState::default(),
            sliders: QuickSlidersState::default(),
            quick_toggles: QuickTogglesState::default(),
            connectivity: ConnectivityState::default(),
            audio_mixer: AudioMixerState::default(),
            calendar_todo: CalendarTodoState::default(),
            notifications_center: NotificationsCenterState::default(),
            night_light: NightLightState::default(),
            icon_picker: IconPickerState::default(),
            pending_actions: Vec::new(),
        }
    }
}

impl SidebarRightState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggles sidebar open state (matches IPC / shortcut `sidebarRightToggle`).
    pub fn sidebar_right_toggle(&mut self) -> bool {
        if self.open {
            self.close();
        } else {
            self.open_panel();
        }
        self.open
    }

    pub fn open_panel(&mut self) {
        if !self.open {
            self.open = true;
            self.pending_actions
                .push(SidebarRightAction::VisibilityChanged(true));
        }
    }

    pub fn close(&mut self) {
        let was_open = self.open;
        self.open = false;
        self.header.edit_mode = false;
        self.quick_toggles.edit_mode = false;
        self.active_dialog = ActiveDialog::None;
        self.connectivity.bluetooth.discovering = false;
        self.connectivity.wifi.cancel_password_prompt();
        if was_open {
            self.pending_actions
                .push(SidebarRightAction::VisibilityChanged(false));
        }
    }

    pub fn set_tab(&mut self, tab: SidebarRightTab) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.pending_actions
                .push(SidebarRightAction::TabChanged(tab));
        }
    }

    pub fn open_dialog(&mut self, dialog: ActiveDialog) {
        self.active_dialog = dialog;
        match dialog {
            ActiveDialog::AudioOutput => self.audio_mixer.set_mode(AudioMixerMode::Output),
            ActiveDialog::AudioInput => self.audio_mixer.set_mode(AudioMixerMode::Input),
            ActiveDialog::Wifi => {
                self.connectivity.wifi.enabled = true;
                let act = self.connectivity.wifi.start_scan();
                self.pending_actions
                    .push(SidebarRightAction::Connectivity(act));
            }
            ActiveDialog::Bluetooth => {
                self.connectivity.bluetooth.powered = true;
                self.connectivity.bluetooth.discovering = true;
                self.pending_actions.push(SidebarRightAction::Connectivity(
                    ConnectivityAction::BluetoothSetDiscovery(true),
                ));
            }
            ActiveDialog::Vpn => {
                let act = self.connectivity.vpn.refresh();
                self.pending_actions
                    .push(SidebarRightAction::Connectivity(act));
            }
            ActiveDialog::None | ActiveDialog::NightLight | ActiveDialog::IconPicker => {}
        }
        self.pending_actions
            .push(SidebarRightAction::DialogChanged(dialog));
    }

    pub fn close_dialog(&mut self) {
        if self.active_dialog == ActiveDialog::Bluetooth {
            self.connectivity.bluetooth.discovering = false;
            self.pending_actions.push(SidebarRightAction::Connectivity(
                ConnectivityAction::BluetoothSetDiscovery(false),
            ));
        }
        if self.active_dialog == ActiveDialog::Wifi {
            self.connectivity.wifi.cancel_password_prompt();
        }
        if self.active_dialog != ActiveDialog::None {
            self.active_dialog = ActiveDialog::None;
            self.pending_actions
                .push(SidebarRightAction::DialogChanged(ActiveDialog::None));
        }
    }

    pub fn toggle_edit_mode(&mut self) {
        self.header.edit_mode = !self.header.edit_mode;
        self.quick_toggles.edit_mode = self.header.edit_mode;
        self.pending_actions
            .push(SidebarRightAction::ToggleEditMode(self.header.edit_mode));
    }

    pub fn press_settings(&mut self) {
        self.header.settings_open = !self.header.settings_open;
        self.close();
        self.pending_actions.push(SidebarRightAction::OpenSettings);
    }

    pub fn press_power(&mut self) {
        self.pending_actions
            .push(SidebarRightAction::OpenPowerSession);
    }

    pub fn press_reload(&mut self) {
        self.pending_actions.push(SidebarRightAction::ReloadShell);
    }

    pub fn click_toggle(&mut self, kind: ToggleKind) {
        for act in self.quick_toggles.click(kind) {
            match &act {
                QuickToggleAction::SetDndEnabled(v) => self.notifications_center.dnd = *v,
                QuickToggleAction::SetNightLightEnabled(v) => self.night_light.enabled = *v,
                QuickToggleAction::SetWifiEnabled(v) => self.connectivity.wifi.enabled = *v,
                QuickToggleAction::SetBluetoothEnabled(v) => {
                    self.connectivity.bluetooth.powered = *v
                }
                _ => {}
            }
            self.pending_actions
                .push(SidebarRightAction::QuickToggle(act));
        }
    }

    pub fn secondary_click_toggle(&mut self, kind: ToggleKind) {
        if let Some(act) = self.quick_toggles.secondary_click(kind) {
            match act {
                QuickToggleAction::OpenWifiDialog => self.open_dialog(ActiveDialog::Wifi),
                QuickToggleAction::OpenBluetoothDialog => self.open_dialog(ActiveDialog::Bluetooth),
                QuickToggleAction::OpenNightLightDialog => {
                    self.open_dialog(ActiveDialog::NightLight)
                }
                QuickToggleAction::OpenVpnDialog => self.open_dialog(ActiveDialog::Vpn),
                _ => {}
            }
            self.pending_actions
                .push(SidebarRightAction::QuickToggle(act));
        }
    }

    pub fn is_section_active(&self, key: SidebarSectionKey) -> bool {
        match key {
            SidebarSectionKey::Sliders => self.sliders.is_visible(),
            SidebarSectionKey::Media => self.media_active,
            _ => true,
        }
    }

    pub fn reorder_section(&mut self, from: usize, to: usize) -> bool {
        if from >= self.section_order.len() || to >= self.section_order.len() || from == to {
            return false;
        }
        let moved = self.section_order.remove(from);
        self.section_order.insert(to, moved);
        self.pending_actions
            .push(SidebarRightAction::SectionOrderChanged(
                self.section_order.clone(),
            ));
        true
    }

    pub fn set_quick_volume(&mut self, volume: f32) {
        self.sliders.volume = volume.clamp(0.0, 1.5);
        self.pending_actions
            .push(SidebarRightAction::SetQuickVolume(self.sliders.volume));
    }

    pub fn set_quick_mic(&mut self, mic: f32) {
        self.sliders.mic = mic.clamp(0.0, 1.5);
        self.pending_actions
            .push(SidebarRightAction::SetQuickMic(self.sliders.mic));
    }

    pub fn set_quick_brightness(&mut self, brightness: f32) {
        self.sliders.brightness = brightness.clamp(0.05, 1.0);
        self.pending_actions
            .push(SidebarRightAction::SetQuickBrightness(
                self.sliders.brightness,
            ));
    }

    /// Processes a keyboard event with dialog-first Escape handling and list/grid navigation.
    pub fn handle_key(&mut self, key: SidebarKey) {
        if !self.open {
            return;
        }
        match key {
            SidebarKey::Escape => {
                if self.active_dialog == ActiveDialog::Wifi
                    && self.connectivity.wifi.password_prompt.is_some()
                {
                    self.connectivity.wifi.cancel_password_prompt();
                } else if self.active_dialog != ActiveDialog::None {
                    self.close_dialog();
                } else if self.header.edit_mode {
                    self.toggle_edit_mode();
                } else {
                    self.close();
                }
            }
            SidebarKey::Tab | SidebarKey::PageDown => {
                self.set_tab(self.active_tab.next());
            }
            SidebarKey::BackTab | SidebarKey::PageUp => {
                self.set_tab(self.active_tab.prev());
            }
            SidebarKey::ArrowDown => match self.active_dialog {
                ActiveDialog::Wifi => self.connectivity.wifi.select_next(),
                ActiveDialog::Bluetooth => self.connectivity.bluetooth.select_next(),
                ActiveDialog::Vpn => self.connectivity.vpn.select_next(),
                ActiveDialog::AudioOutput | ActiveDialog::AudioInput => {
                    self.audio_mixer.select_next_stream()
                }
                ActiveDialog::IconPicker => self.icon_picker.move_focus_vertical(1),
                ActiveDialog::None if self.active_tab == SidebarRightTab::Notifications => {
                    self.notifications_center.select_next_group();
                }
                ActiveDialog::None if self.active_tab == SidebarRightTab::Calendar => {
                    match self.calendar_todo.active_tab {
                        BottomGroupTab::Calendar => self.calendar_todo.calendar.move_selected_days(7),
                        BottomGroupTab::Todo => self.calendar_todo.todo.select_next(),
                        _ => {}
                    }
                }
                _ => {}
            },
            SidebarKey::ArrowUp => match self.active_dialog {
                ActiveDialog::Wifi => self.connectivity.wifi.select_prev(),
                ActiveDialog::Bluetooth => self.connectivity.bluetooth.select_prev(),
                ActiveDialog::Vpn => self.connectivity.vpn.select_prev(),
                ActiveDialog::AudioOutput | ActiveDialog::AudioInput => {
                    self.audio_mixer.select_prev_stream()
                }
                ActiveDialog::IconPicker => self.icon_picker.move_focus_vertical(-1),
                ActiveDialog::None if self.active_tab == SidebarRightTab::Notifications => {
                    self.notifications_center.select_prev_group();
                }
                ActiveDialog::None if self.active_tab == SidebarRightTab::Calendar => {
                    match self.calendar_todo.active_tab {
                        BottomGroupTab::Calendar => self.calendar_todo.calendar.move_selected_days(-7),
                        BottomGroupTab::Todo => self.calendar_todo.todo.select_prev(),
                        _ => {}
                    }
                }
                _ => {}
            },
            SidebarKey::ArrowRight => match self.active_dialog {
                ActiveDialog::IconPicker => self.icon_picker.move_focus_horizontal(1),
                ActiveDialog::None if self.active_tab == SidebarRightTab::Calendar => {
                    self.calendar_todo.calendar.move_selected_days(1);
                }
                ActiveDialog::None => {
                    self.quick_toggles.focus_next();
                }
                _ => {}
            },
            SidebarKey::ArrowLeft => match self.active_dialog {
                ActiveDialog::IconPicker => self.icon_picker.move_focus_horizontal(-1),
                ActiveDialog::None if self.active_tab == SidebarRightTab::Calendar => {
                    self.calendar_todo.calendar.move_selected_days(-1);
                }
                ActiveDialog::None => {
                    self.quick_toggles.focus_prev();
                }
                _ => {}
            },
            SidebarKey::Enter => {
                if self.active_dialog == ActiveDialog::IconPicker
                    && let Some(act) = self.icon_picker.confirm_focused()
                {
                    if let IconPickerAction::SelectIcon(ref name) = act {
                        self.header.distro_icon = name.clone();
                    }
                    self.pending_actions
                        .push(SidebarRightAction::IconPicker(act));
                    self.close_dialog();
                }
            }
        }
    }

    pub fn drain_actions(&mut self) -> Vec<SidebarRightAction> {
        std::mem::take(&mut self.pending_actions)
    }

    /// Computes a deterministic layout snapshot for a viewport of `(screen_w, screen_h)`.
    pub fn build_layout(&self, screen_w: f32, screen_h: f32) -> SidebarRightLayout {
        let panel_w = (self.width_px - GAP_OUT_PX - ELEVATION_MARGIN_PX).max(200.0);
        let panel_h = (screen_h - GAP_OUT_PX * 2.0).max(200.0);
        let panel_x = screen_w - panel_w - GAP_OUT_PX;
        let panel_y = GAP_OUT_PX;
        let inner_w = (panel_w - PADDING_PX * 2.0).max(100.0);
        let inner_x = panel_x + PADDING_PX;
        let mut cursor_y = panel_y + PADDING_PX;

        let header_rect = RectF {
            x: inner_x,
            y: cursor_y,
            width: inner_w,
            height: HEADER_HEIGHT_PX,
        };
        cursor_y += HEADER_HEIGHT_PX + PADDING_PX;

        let tab_bar_rect = RectF {
            x: inner_x,
            y: cursor_y,
            width: inner_w,
            height: TAB_BAR_HEIGHT_PX,
        };
        cursor_y += TAB_BAR_HEIGHT_PX + PADDING_PX;

        let toggle_rows = self.quick_toggles.layout_rows(TOGGLE_TILE_HEIGHT_PX);
        let toggles_h = if toggle_rows.is_empty() {
            0.0
        } else {
            let n = toggle_rows.len() as f32;
            n * TOGGLE_TILE_HEIGHT_PX + (n - 1.0) * TOGGLE_SPACING_PX
        };
        let sliders_h = self.sliders.visible_count() as f32 * SLIDER_ROW_HEIGHT_PX;
        let bottom_h = if self.calendar_todo.collapsed {
            BOTTOM_COLLAPSED_HEIGHT_PX
        } else {
            BOTTOM_EXPANDED_HEIGHT_PX
        };

        let mut items = Vec::new();
        let active_sections: Vec<SidebarSectionKey> = self
            .section_order
            .iter()
            .copied()
            .filter(|k| self.is_section_active(*k))
            .collect();

        let fixed_sum: f32 = active_sections
            .iter()
            .filter(|k| **k != SidebarSectionKey::Notifications)
            .map(|k| match k {
                SidebarSectionKey::Banner => {
                    if self.header.banner_enabled {
                        180.0
                    } else {
                        0.0
                    }
                }
                SidebarSectionKey::QuickToggles => toggles_h,
                SidebarSectionKey::Sliders => sliders_h,
                SidebarSectionKey::Media => 148.0,
                SidebarSectionKey::Bottom => bottom_h,
                SidebarSectionKey::Notifications => 0.0,
            })
            .sum();

        let gaps = if active_sections.len() > 1 {
            (active_sections.len() - 1) as f32 * PADDING_PX
        } else {
            0.0
        };
        let remaining_h =
            (panel_y + panel_h - PADDING_PX - cursor_y - fixed_sum - gaps).max(SECTION_FILL_MIN_HEIGHT_PX);

        for section in active_sections {
            let height = match section {
                SidebarSectionKey::Banner => {
                    if self.header.banner_enabled {
                        180.0
                    } else {
                        0.0
                    }
                }
                SidebarSectionKey::QuickToggles => toggles_h,
                SidebarSectionKey::Sliders => sliders_h,
                SidebarSectionKey::Media => 148.0,
                SidebarSectionKey::Notifications => remaining_h,
                SidebarSectionKey::Bottom => bottom_h,
            };
            if height <= 0.0 {
                continue;
            }
            items.push(SidebarDrawItem {
                section,
                rect: RectF {
                    x: inner_x,
                    y: cursor_y,
                    width: inner_w,
                    height,
                },
                corner_radius: 16.0,
            });
            cursor_y += height + PADDING_PX;
        }

        SidebarRightLayout {
            visible: self.open,
            panel_rect: RectF {
                x: panel_x,
                y: panel_y,
                width: panel_w,
                height: panel_h,
            },
            header_rect,
            tab_bar_rect,
            items,
            active_dialog: self.active_dialog,
            toggle_rows,
        }
    }
}
