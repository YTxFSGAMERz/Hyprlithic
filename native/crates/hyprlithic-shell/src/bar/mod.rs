//! Wave 1 Top Bar + Dynamic Island + All Popups.
//!
//! Pure-state, zero-stub, headless-testable implementation faithfully mirroring all 53 active
//! `modules/ii/bar/` files (`DocktoPanel` omitted by user request) with all `spec-bar.md` parity
//! bugs fixed. Ready to plug directly into `hyprlithic-render` ABI v1, `hyprlithic-ui`,
//! `hyprlithic-config`, `hyprlithic-theme`, `hyprlithic-hypr`, and `hyprlithic-services`.

#![allow(dead_code, unused_imports)]

pub mod config_theme;
pub mod dynamic_island;
pub mod popups;
pub mod shell_layout;
pub mod snapshot;
pub mod tooltip_morph;
pub mod types;
pub mod widgets_core;
pub mod widgets_status;

#[cfg(test)]
mod tests;

pub use config_theme::{
    AppearanceConfig, BarAiUsageConfig, BarAutoHideConfig, BarBatteryConfig, BarConfig,
    BarDividerConfig, BarDynamicIslandConfig, BarFontSizes, BarLayoutsConfig, BarMediaConfig,
    BarResourcesConfig, BarRounding, BarSizes, BarTheme, BarTooltipsConfig, BarUtilButtonsConfig,
    BarWeatherConfig, BarWorkspacesConfig, BatteryStyle, BorderlessMode, CornerStyle,
    DividerStyle, GlassConfig, M3Palette, ResourceStyle, TooltipStyle, VisualizerStyle, WidgetId,
    WidgetStyleOverride, WorkspaceIndicatorStyle, WorkspaceStyle, auto_background_transparency,
    content_transparency,
};
pub use dynamic_island::{
    BatteryAlertKind, DI_BADGE_SIZE, DI_BADGE_SPACING, DI_BATTERY_WIDTH, DI_IDLE_COLLAPSED_WIDTH,
    DI_MEDIA_COLLAPSED_WIDTH, DI_MEDIA_EXPANDED_CAP, DI_NOTIFICATION_WIDTH, DI_OSD_WIDTH,
    DI_PILL_HEIGHT, DI_RECORDING_WIDTH, DI_SESSION_WIDTH, DI_TIMER_WIDTH, DiProviderId,
    DynamicIslandState, is_dynamic_island_enabled,
};
pub use popups::{
    SysTrayMenuState, cpu_sublabel, dgpu_sublabel, format_ai_reset, humanize_widget_name,
    igpu_sublabel, resources_battery_sublabel,
};
pub use shell_layout::{
    BarAutoHideState, BarGroupStyle, BarGroupStyleEditorState, BarLayer, BarSectionLayout,
    BarSurfaceSpec, STYLE_EDITOR_COLORS, TabPlacement, compute_bar_group_style, compute_bar_layout,
    compute_exclusive_zone, expand_rect_for_fillets, filter_layout, group_spacing,
    mirrored_for_index, section_side_margin,
    select_glass_tier,
};
pub use snapshot::{
    AiProviderUsage, AiSessionInfo, AiUsageSnapshot, AudioSnapshot, BarGlobalState, BarSnapshot,
    BatterySnapshot, BluetoothDevice, BluetoothSnapshot, BrightnessSnapshot, CalendarDay,
    DateTimeSnapshot, HyprSnapshot, LiveWallpaperSnapshot, MediaSnapshot, NetworkSnapshot,
    NotificationItem, NotificationSnapshot, OsdIndicatorType, PeripheralBatteryDevice,
    PowerProfile, ProfileSnapshot, ResourcesSnapshot, TimerKind, TimerSnapshot, TodoItem,
    TrayIconRgba, TrayItemSnapshot, TrayMenuNode, TrayToggleType, UpdatesSnapshot,
    WeatherSnapshot,
    WorkspaceEntry,
};
pub use tooltip_morph::{
    BouncyPopupState, MORPH_FILLET_RADIUS, MORPH_SNAP_RANGE, MorphAttachment, POPUP_INNER_MARGIN,
    PopupSurfaceFrame, PopupToolTipState, TooltipMorphController,
};
pub use types::{
    AnimatedScalar, BarAction, BarInputEvent, CornerFilletQuadrant, Corners, DrawNode,
    EasingCurve, Edge, GlassFillets, GlassParams, GlassTier, HitRegion, HitTarget, IconSpec,
    KeySym, MaterialShapeKind, MonitorLayout, MouseButton, PopupKind, Rect, Rgba,
    StyleSliderField, TextAlign, TextStyle, UtilButtonKind, Vec2, format_bytes,
    format_duration_hm, format_duration_hm_comma, format_duration_mmss, format_kb_as_gb,
    format_rate, format_tokens,
};
pub use widgets_core::WorkspacesState;
pub use widgets_status::{
    NetworkSpeedSampler, TRAY_TEXTURE_SOURCE_PREFIX, format_texture_source,
    is_resolved_image_source, is_symbolic_icon_name, measure_resources_width,
    parse_texture_id_source, resource_value_width, should_tint_tray_icon,
};

/// Rendered output for a single monitor's bar + optional active popup + standalone overlays.
#[derive(Debug, Clone, PartialEq)]
pub struct BarFrame {
    pub visible: bool,
    pub surface_spec: BarSurfaceSpec,
    pub bar_nodes: Vec<DrawNode>,
    pub popup_frame: Option<PopupSurfaceFrame>,
    pub overlay_nodes: Vec<DrawNode>,
    pub hits: Vec<HitRegion>,
    pub needs_animation_frame: bool,
}

/// Top-level retained controller coordinating all bar widgets, Dynamic Island, popups,
/// `SysTrayMenu`, `AvatarPopup`, `BarGroupStylePopup`, auto-hide, and input routing.
#[derive(Debug, Clone)]
pub struct BarController {
    pub config: BarConfig,
    pub theme: BarTheme,
    pub auto_hide: BarAutoHideState,
    pub workspaces: WorkspacesState,
    pub dynamic_island: DynamicIslandState,
    pub net_sampler: NetworkSpeedSampler,
    pub tooltip_morph: TooltipMorphController,
    pub style_editor: BarGroupStyleEditorState,
    pub tray_menu: SysTrayMenuState,
    pub avatar_popup_open: bool,
    pub hovered_tray_item: Option<String>,
    pub hovered_util_button: Option<UtilButtonKind>,
    pub hovered_live_wallpaper: bool,
    pub recording_elapsed_s: u64,
    recording_last_tick_ms: Option<u64>,
    hits: Vec<HitRegion>,
    group_rects: Vec<(String, Rect)>,
    popup_rect_by_id: Vec<(PopupKind, Rect)>,
    avatar_anchor: Rect,
}

impl Default for BarController {
    fn default() -> Self {
        Self::new(BarConfig::default(), BarTheme::default())
    }
}

impl BarController {
    pub fn new(config: BarConfig, theme: BarTheme) -> Self {
        Self {
            config,
            theme,
            auto_hide: BarAutoHideState::default(),
            workspaces: WorkspacesState::default(),
            dynamic_island: DynamicIslandState::default(),
            net_sampler: NetworkSpeedSampler::default(),
            tooltip_morph: TooltipMorphController::default(),
            style_editor: BarGroupStyleEditorState::default(),
            tray_menu: SysTrayMenuState::default(),
            avatar_popup_open: false,
            hovered_tray_item: None,
            hovered_util_button: None,
            hovered_live_wallpaper: false,
            recording_elapsed_s: 0,
            recording_last_tick_ms: None,
            hits: Vec::new(),
            group_rects: Vec::new(),
            popup_rect_by_id: Vec::new(),
            avatar_anchor: Rect::default(),
        }
    }

    /// Re-derives `BarTheme` tokens from a fresh M3 palette and wallpaper vibrancy.
    pub fn update_palette(&mut self, m3: M3Palette, wallpaper_vibrancy: f32) {
        self.theme = BarTheme::derive(
            m3,
            &self.config.appearance,
            &self.config.glass,
            wallpaper_vibrancy,
        );
    }

    pub fn should_show_bar(&self, snap: &BarSnapshot, monitor_name: &str) -> bool {
        if !snap.globals.bar_open || snap.globals.screen_locked || snap.globals.startup_lock_pending {
            return false;
        }
        if self.config.screen_list.is_empty() {
            true
        } else {
            self.config.screen_list.iter().any(|s| s == monitor_name)
        }
    }

    pub fn popup_kind_from_id(id: &str) -> Option<PopupKind> {
        match id {
            "clock" => Some(PopupKind::Clock),
            "resources" => Some(PopupKind::Resources),
            "networkSpeed" => Some(PopupKind::NetworkSpeed),
            "battery" => Some(PopupKind::Battery),
            "bluetooth" => Some(PopupKind::Bluetooth),
            "aiUsage" => Some(PopupKind::AiUsage),
            "weather" => Some(PopupKind::Weather),
            "sysTrayOverflow" => Some(PopupKind::SysTrayOverflow),
            _ => None,
        }
    }

    pub const fn popup_id(kind: PopupKind) -> &'static str {
        match kind {
            PopupKind::Clock => "clock",
            PopupKind::Resources => "resources",
            PopupKind::NetworkSpeed => "networkSpeed",
            PopupKind::Battery => "battery",
            PopupKind::Bluetooth => "bluetooth",
            PopupKind::AiUsage => "aiUsage",
            PopupKind::Weather => "weather",
            PopupKind::SysTrayOverflow => "sysTrayOverflow",
        }
    }

    pub fn popup_content_size(&self, kind: PopupKind, snap: &BarSnapshot) -> (f32, f32) {
        match kind {
            PopupKind::Clock => (340.0, 236.0),
            PopupKind::Resources => (305.0, 437.0),
            PopupKind::NetworkSpeed => {
                let rows = [
                    !snap.network.interface_name.is_empty(),
                    !snap.network.ip_address.is_empty(),
                    !snap.network.public_ip_address.is_empty(),
                    !snap.network.gateway.is_empty(),
                    !snap.network.mac_address.is_empty(),
                ]
                .into_iter()
                .filter(|&b| b)
                .count();
                let list_h = if rows > 0 { rows as f32 * 24.0 + 14.0 } else { 0.0 };
                (300.0, 120.0 + list_h)
            }
            PopupKind::Battery => (326.0, 146.0),
            PopupKind::Bluetooth => {
                let n = snap.bluetooth.connected_devices.len();
                (280.0, if n == 0 { 44.0 } else { n as f32 * 120.0 - 8.0 })
            }
            PopupKind::AiUsage => {
                let mut h = 0.0;
                for p in &snap.ai_usage.providers {
                    h += 60.0;
                    if !p.is_codex {
                        h += 24.0 + p.sessions.len().max(1) as f32 * 24.0;
                    } else if p.weekly_resets_at_epoch_s > 0 {
                        h += 24.0;
                    }
                    h += 10.0;
                }
                (276.0, h.max(60.0))
            }
            PopupKind::Weather => (340.0, 370.0),
            PopupKind::SysTrayOverflow => {
                let n = snap.tray_items.iter().filter(|it| !it.pinned).count().max(1);
                let cols = (n as f32).sqrt().ceil() as usize;
                let rows = (n + cols - 1) / cols;
                (cols as f32 * 34.0, rows as f32 * 34.0)
            }
        }
    }

    pub fn group_rect_for(&self, widget_name: &str) -> Option<Rect> {
        self.group_rects
            .iter()
            .find(|(w, _)| w == widget_name)
            .map(|(_, r)| *r)
    }

    pub fn popup_anchor_for(&self, kind: PopupKind) -> Option<Rect> {
        self.popup_rect_by_id
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, r)| *r)
    }

    /// Advances all bar animations and timers. Returns `true` only while an animation or
    /// timer is active so the compositor loop sleeps at 0% idle CPU when settled.
    pub fn tick(&mut self, snap: &BarSnapshot, _monitor: &MonitorLayout, now_ms: u64) -> bool {
        let bar_h = self.theme.sizes.bar_height(self.config.corner_style);
        let mut anim = false;
        anim |= self.auto_hide.tick(&self.config, bar_h, _monitor.frame_hovered, now_ms);
        anim |= self.workspaces.sync(&self.config, snap, now_ms);
        if is_dynamic_island_enabled(&self.config) {
            anim |= self.dynamic_island.tick(&self.config, &self.theme, snap, now_ms);
        }
        anim |= self.tooltip_morph.tick(now_ms);
        anim |= self.style_editor.tick(now_ms);

        if snap.globals.is_recording {
            match self.recording_last_tick_ms {
                None => self.recording_last_tick_ms = Some(now_ms),
                Some(prev) => {
                    let ds = now_ms.saturating_sub(prev) / 1000;
                    if ds > 0 {
                        self.recording_elapsed_s += ds;
                        self.recording_last_tick_ms = Some(prev + ds * 1000);
                    }
                }
            }
            anim = true;
        } else {
            self.recording_elapsed_s = 0;
            self.recording_last_tick_ms = None;
        }
        anim
    }

    /// Routes pointer, scroll, keyboard, workspace-change, and Super events to typed `BarAction`s.
    pub fn handle_event(
        &mut self,
        event: BarInputEvent,
        snap: &BarSnapshot,
        now_ms: u64,
    ) -> Vec<BarAction> {
        let mut actions = Vec::new();
        match event {
            BarInputEvent::SuperDownChanged(down) => {
                self.auto_hide.on_super_changed(
                    down,
                    self.config.auto_hide.show_when_pressing_super_enable,
                    now_ms,
                );
            }
            BarInputEvent::ActiveWorkspaceChanged(_) => {
                self.tooltip_morph.dismiss(&self.config, now_ms);
                self.avatar_popup_open = false;
                self.tray_menu.close();
            }
            BarInputEvent::BackdropDismissClick => {
                self.tooltip_morph.dismiss(&self.config, now_ms);
                self.avatar_popup_open = false;
                self.tray_menu.close();
                self.style_editor.close(now_ms);
            }
            BarInputEvent::PointerEnter { x, y } => {
                self.auto_hide.pointer_inside = true;
                self.update_hover(x, y, snap, now_ms);
            }
            BarInputEvent::PointerLeave => {
                self.auto_hide.pointer_inside = false;
                self.workspaces.hover_index = None;
                self.hovered_tray_item = None;
                self.hovered_util_button = None;
                self.hovered_live_wallpaper = false;
                self.dynamic_island.media_hovered = false;
                self.tooltip_morph
                    .on_hover(&self.config, self.style_editor.open, None, Rect::default(), None, now_ms);
            }
            BarInputEvent::PointerMotion { x, y } => {
                self.update_hover(x, y, snap, now_ms);
            }
            BarInputEvent::PointerScroll { x, y, delta_y, .. } => {
                let step = if delta_y > 0.0 { -1 } else { 1 };
                if let Some(hit) = self.hit_test(x, y) {
                    match &hit.target {
                        HitTarget::DynamicIslandPill => {
                            self.dynamic_island.on_wheel_toggle_idle(now_ms);
                        }
                        HitTarget::SystemIconsVolume => {
                            actions.push(BarAction::AdjustVolumeSteps(step));
                        }
                        HitTarget::WorkspacesArea | HitTarget::WorkspaceSlot { .. } => {
                            actions.push(BarAction::SwitchWorkspaceRelative(-step));
                        }
                        _ => {}
                    }
                }
            }
            BarInputEvent::PointerLongPress { x, y, button: MouseButton::Right } => {
                if let Some(hit) = self.hit_test_style_area(x, y)
                    && let HitTarget::BarGroupStyleArea { widget_name, .. } = &hit.target
                {
                    self.open_style_editor(widget_name.clone(), hit.rect, now_ms);
                }
            }
            BarInputEvent::PointerButton { x, y, button, pressed: true } => {
                if let Some(hit) = self.hit_test(x, y).cloned() {
                    self.handle_press(hit, button, snap, now_ms, &mut actions);
                }
            }
            BarInputEvent::KeyDown { key } => {
                if key == KeySym::Escape {
                    if self.style_editor.open {
                        self.style_editor.close(now_ms);
                        return actions;
                    }
                    if self.tray_menu.item_id.is_some() {
                        if !self.tray_menu.pop_submenu() {
                            self.tray_menu.close();
                        }
                        return actions;
                    }
                    if self.avatar_popup_open {
                        self.avatar_popup_open = false;
                        return actions;
                    }
                    if self.tooltip_morph.is_visible() {
                        self.tooltip_morph.dismiss(&self.config, now_ms);
                        return actions;
                    }
                }
                if let Some((di_actions, close_session)) = self.dynamic_island.on_session_key(key, snap) {
                    actions.extend(di_actions);
                    if close_session {
                        actions.push(BarAction::ToggleSessionScreen);
                    }
                }
            }
            _ => {}
        }
        actions
    }

    fn update_hover(&mut self, x: f32, y: f32, snap: &BarSnapshot, now_ms: u64) {
        self.workspaces.hover_index = None;
        self.hovered_tray_item = None;
        self.hovered_util_button = None;
        self.hovered_live_wallpaper = false;
        self.dynamic_island.media_hovered = false;
        let mut hover_popup: Option<(PopupKind, Rect, Option<Rect>)> = None;

        if let Some(hit) = self.hit_test(x, y).cloned() {
            match hit.target {
                HitTarget::WorkspaceSlot { index, .. } => self.workspaces.hover_index = Some(index),
                HitTarget::SysTrayItem { id } => self.hovered_tray_item = Some(id),
                HitTarget::UtilButton(k) => self.hovered_util_button = Some(k),
                HitTarget::LiveWallpaperWidget => self.hovered_live_wallpaper = true,
                HitTarget::DynamicIslandPill => {
                    if self.dynamic_island.displayed_provider(snap) == Some(DiProviderId::Media) {
                        self.dynamic_island.media_hovered = true;
                    }
                }
                HitTarget::DynamicIslandSessionAction { index } => {
                    self.dynamic_island.session_focused_index = index;
                }
                HitTarget::ClockWidget => {
                    hover_popup = Some((PopupKind::Clock, hit.rect, self.group_rect_for("clockWidget")));
                }
                HitTarget::ResourcesWidget => {
                    hover_popup = Some((PopupKind::Resources, hit.rect, self.group_rect_for("resources")));
                }
                HitTarget::NetworkSpeedWidget => {
                    hover_popup = Some((PopupKind::NetworkSpeed, hit.rect, self.group_rect_for("networkSpeed")));
                }
                HitTarget::BatteryWidget => {
                    hover_popup = Some((PopupKind::Battery, hit.rect, self.group_rect_for("batteryIndicator")));
                }
                HitTarget::BluetoothWidget => {
                    hover_popup = Some((PopupKind::Bluetooth, hit.rect, self.group_rect_for("bluetooth")));
                }
                HitTarget::AiUsageWidget => {
                    hover_popup = Some((PopupKind::AiUsage, hit.rect, self.group_rect_for("aiUsage")));
                }
                HitTarget::WeatherWidget => {
                    hover_popup = Some((PopupKind::Weather, hit.rect, self.group_rect_for("weatherBar")));
                }
                _ => {}
            }
        }

        if let Some((kind, anchor, group)) = hover_popup {
            self.tooltip_morph.on_hover(
                &self.config,
                self.style_editor.open,
                Some(Self::popup_id(kind)),
                anchor,
                group,
                now_ms,
            );
        } else {
            self.tooltip_morph
                .on_hover(&self.config, self.style_editor.open, None, Rect::default(), None, now_ms);
        }
    }

    fn open_style_editor(&mut self, widget_name: String, rect: Rect, now_ms: u64) {
        if self.config.corner_style.is_material() || widget_name.is_empty() || widget_name == "dynamicIsland" {
            return;
        }
        self.tooltip_morph.dismiss(&self.config, now_ms);
        self.avatar_popup_open = false;
        self.tray_menu.close();
        self.style_editor
            .open_for(self.config.borderless, widget_name, rect, now_ms);
    }

    fn handle_press(
        &mut self,
        hit: HitRegion,
        button: MouseButton,
        snap: &BarSnapshot,
        now_ms: u64,
        actions: &mut Vec<BarAction>,
    ) {
        // Right-click on any `right_click_free` bar group opens the style editor.
        if button == MouseButton::Right {
            if let HitTarget::BarGroupStyleArea { ref widget_name, right_click_free: true } = hit.target {
                self.open_style_editor(widget_name.clone(), hit.rect, now_ms);
                return;
            }
            if let Some(style_hit) = self.hit_test_style_area(hit.rect.center_x(), hit.rect.center_y())
                && let HitTarget::BarGroupStyleArea { widget_name, right_click_free: true } = &style_hit.target
            {
                let wn = widget_name.clone();
                let sr = style_hit.rect;
                self.open_style_editor(wn, sr, now_ms);
                return;
            }
        }

        match hit.target {
            HitTarget::LauncherButton => actions.push(BarAction::ToggleOverview),
            HitTarget::LeftSidebarButton => actions.push(BarAction::ToggleSidebarLeft),
            HitTarget::PowerButton => actions.push(BarAction::ToggleSessionScreen),
            HitTarget::SystemIconsArea | HitTarget::SystemIconsVolume => {
                actions.push(BarAction::ToggleSidebarRight);
            }
            HitTarget::WorkspaceSlot { workspace_id, .. } => {
                match button {
                    MouseButton::Left => actions.push(BarAction::SwitchWorkspace(workspace_id)),
                    MouseButton::Right => actions.push(BarAction::ToggleOverview),
                    _ => {}
                }
            }
            HitTarget::ClockWidget => self.toggle_popup(PopupKind::Clock, "clockWidget", hit.rect, now_ms),
            HitTarget::ResourcesWidget => self.toggle_popup(PopupKind::Resources, "resources", hit.rect, now_ms),
            HitTarget::NetworkSpeedWidget => self.toggle_popup(PopupKind::NetworkSpeed, "networkSpeed", hit.rect, now_ms),
            HitTarget::BatteryWidget => self.toggle_popup(PopupKind::Battery, "batteryIndicator", hit.rect, now_ms),
            HitTarget::AiUsageWidget => self.toggle_popup(PopupKind::AiUsage, "aiUsage", hit.rect, now_ms),
            HitTarget::BluetoothWidget => {
                if button == MouseButton::Right {
                    actions.push(BarAction::OpenBluetoothDialog);
                } else {
                    self.toggle_popup(PopupKind::Bluetooth, "bluetooth", hit.rect, now_ms);
                }
            }
            HitTarget::WeatherWidget => {
                if button == MouseButton::Right {
                    actions.push(BarAction::RefreshWeather);
                    actions.push(BarAction::Notify {
                        title: "Weather".into(),
                        body: "Refreshing weather data".into(),
                    });
                } else {
                    self.toggle_popup(PopupKind::Weather, "weatherBar", hit.rect, now_ms);
                }
            }
            HitTarget::UpdatesWidget => {
                if button == MouseButton::Right {
                    actions.push(BarAction::RefreshUpdates);
                    actions.push(BarAction::Notify {
                        title: "Updates".into(),
                        body: "Checking for updates".into(),
                    });
                } else {
                    actions.push(BarAction::RunSystemUpdate);
                }
            }
            HitTarget::LiveWallpaperWidget => {
                if snap.live_wallpaper.active {
                    actions.push(BarAction::ToggleLiveWallpaper);
                } else {
                    actions.push(BarAction::OpenWallpaperPicker);
                }
            }
            HitTarget::MediaPlayPause | HitTarget::DynamicIslandMediaPlayPause => {
                actions.push(BarAction::MediaPlayPause);
            }
            HitTarget::MediaPrevious | HitTarget::DynamicIslandMediaPrev => {
                actions.push(BarAction::MediaPrevious);
            }
            HitTarget::MediaNext | HitTarget::DynamicIslandMediaNext => {
                actions.push(BarAction::MediaNext);
            }
            HitTarget::MediaWidget => match button {
                MouseButton::Middle => actions.push(BarAction::MediaPlayPause),
                MouseButton::Right | MouseButton::Forward => actions.push(BarAction::MediaNext),
                MouseButton::Back => actions.push(BarAction::MediaPrevious),
                MouseButton::Left => actions.push(BarAction::ToggleMediaControls),
            },
            HitTarget::UtilButton(kind) => match kind {
                UtilButtonKind::ScreenSnip => actions.push(BarAction::StartScreenSnip),
                UtilButtonKind::ColorPicker => actions.push(BarAction::StartColorPicker),
                UtilButtonKind::ScreenRecord => actions.push(BarAction::ToggleScreenRecord),
                UtilButtonKind::KeyboardToggle => actions.push(BarAction::ToggleOsk),
                UtilButtonKind::WallpaperToggle => actions.push(BarAction::ToggleWallpaperSelector),
                UtilButtonKind::MicToggle => actions.push(BarAction::ToggleMicMute),
                UtilButtonKind::DarkModeToggle => actions.push(BarAction::SetDarkMode(!self.theme.m3.darkmode)),
                UtilButtonKind::PerformanceProfileToggle => actions.push(BarAction::CyclePowerProfile),
            },
            HitTarget::AvatarWidget => {
                self.tooltip_morph.dismiss(&self.config, now_ms);
                self.tray_menu.close();
                self.avatar_popup_open = !self.avatar_popup_open;
            }
            HitTarget::AvatarOpenFolder => actions.push(BarAction::OpenAvatarFolder),
            HitTarget::AvatarPreset { path } => {
                actions.push(BarAction::SetAvatarPicture(path));
                self.avatar_popup_open = false;
            }
            HitTarget::ResourcesReclaimButton => {
                actions.push(BarAction::RunMemReclaim { force: true, target: "2G".into() });
            }
            HitTarget::SysTrayOverflowButton => {
                self.toggle_popup(PopupKind::SysTrayOverflow, "sysTray", hit.rect, now_ms);
            }
            HitTarget::SysTrayItem { id } => {
                if button == MouseButton::Right {
                    self.tooltip_morph.dismiss(&self.config, now_ms);
                    self.tray_menu.open(id, hit.rect);
                } else if button == MouseButton::Middle {
                    actions.push(BarAction::TraySecondaryActivate { id });
                } else {
                    actions.push(BarAction::TrayActivate { id });
                }
            }
            HitTarget::SysTrayMenuBack => {
                if !self.tray_menu.pop_submenu() {
                    self.tray_menu.close();
                }
            }
            HitTarget::SysTrayMenuPinToggle { id } => {
                actions.push(BarAction::TrayTogglePin { id });
                self.tray_menu.close();
            }
            HitTarget::SysTrayMenuEntry { entry_id, has_submenu } => {
                if has_submenu {
                    self.tray_menu.push_submenu(entry_id);
                } else if let Some(id) = self.tray_menu.item_id.clone() {
                    actions.push(BarAction::TrayMenuSelect { id, entry_id });
                    self.tray_menu.close();
                }
            }
            HitTarget::DynamicIslandNotifUnread => actions.push(BarAction::ToggleSidebarRight),
            HitTarget::DynamicIslandNotifBody => {
                if let Some(n) = snap.notifications.popups.last() {
                    actions.push(BarAction::FocusNotification(n.id));
                }
            }
            HitTarget::DynamicIslandBadge { provider_id } => {
                self.dynamic_island.manual_focus = DiProviderId::from_str(&provider_id);
            }
            HitTarget::DynamicIslandRecordingStop => actions.push(BarAction::ToggleScreenRecord),
            HitTarget::DynamicIslandTimerToggle => {
                actions.push(BarAction::TimerToggle(self.dynamic_island.engaged_timer.as_str().into()));
            }
            HitTarget::DynamicIslandTimerStop => {
                let kind = self.dynamic_island.engaged_timer.as_str().to_string();
                self.dynamic_island.engaged_timer = TimerKind::None;
                actions.push(BarAction::TimerReset(kind));
            }
            HitTarget::DynamicIslandSessionAction { index } => {
                self.dynamic_island.session_focused_index = index;
                actions.push(self.dynamic_island.session_action_for(index));
                actions.push(BarAction::ToggleSessionScreen);
            }
            HitTarget::StyleEditorColorSwatch { is_border, role } => {
                let key = if is_border { "borderColor" } else { "color" };
                let value = if role.is_empty() { None } else { Some(role.clone()) };
                self.style_editor.preview_color(is_border, role);
                actions.push(BarAction::SetWidgetStyle {
                    mode: self.style_editor.mode.as_str().into(),
                    widget: self.style_editor.widget_name.clone(),
                    key: key.into(),
                    value,
                });
            }
            HitTarget::StyleEditorReset => {
                actions.push(BarAction::ResetWidgetStyle {
                    mode: self.style_editor.mode.as_str().into(),
                    widget: self.style_editor.widget_name.clone(),
                });
                self.style_editor.close(now_ms);
            }
            _ => {}
        }
    }

    fn toggle_popup(&mut self, kind: PopupKind, widget_name: &str, anchor: Rect, now_ms: u64) {
        self.avatar_popup_open = false;
        self.tray_menu.close();
        let group = self.group_rect_for(widget_name);
        self.tooltip_morph.on_press(
            &self.config,
            self.style_editor.open,
            Self::popup_id(kind),
            anchor,
            group,
            now_ms,
        );
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<&HitRegion> {
        self.hits
            .iter()
            .filter(|h| h.rect.contains(x, y))
            .max_by_key(|h| h.z)
    }

    fn hit_test_style_area(&self, x: f32, y: f32) -> Option<&HitRegion> {
        self.hits
            .iter()
            .filter(|h| {
                h.rect.contains(x, y) && matches!(h.target, HitTarget::BarGroupStyleArea { .. })
            })
            .max_by_key(|h| h.z)
    }

    fn measure_widget(
        &self,
        name: &str,
        snap: &BarSnapshot,
        di_enabled: bool,
        now_ms: u64,
    ) -> f32 {
        match WidgetId::parse(name) {
            Some(WidgetId::LauncherButton) => 22.0,
            Some(WidgetId::LeftSidebarButton) => 32.0,
            Some(WidgetId::Workspaces) => self.workspaces.measure_width(&self.config),
            Some(WidgetId::ActiveWindow) => widgets_core::measure_active_window_width(&self.theme, snap),
            Some(WidgetId::ClockWidget) => widgets_core::measure_clock_width(&self.config, &self.theme, snap),
            Some(WidgetId::Resources) => widgets_status::measure_resources_width(&self.config, &self.theme, snap),
            Some(WidgetId::NetworkSpeed) => widgets_status::measure_network_speed_width(&self.theme),
            Some(WidgetId::BatteryIndicator) => {
                widgets_status::battery_glyph_size(self.config.battery.style, self.config.battery.show_percentage)
            }
            Some(WidgetId::Bluetooth) => 27.0,
            Some(WidgetId::SystemIcons) => widgets_status::measure_system_icons_width(&self.config, snap),
            Some(WidgetId::SysTray) => widgets_status::measure_systray_width(snap),
            Some(WidgetId::Media) => widgets_status::measure_media_width(&self.config, &self.theme, snap),
            Some(WidgetId::AiUsage) => widgets_status::measure_ai_usage_width(&self.theme, snap),
            Some(WidgetId::WeatherBar) => widgets_status::measure_weather_bar_width(&self.config, &self.theme, snap),
            Some(WidgetId::UpdatesCount) => if self.config.corner_style.is_material() { 30.0 } else { 42.0 },
            Some(WidgetId::UtilButtons) => {
                widgets_status::measure_util_buttons_width(&self.config, self.hovered_util_button, snap, di_enabled)
            }
            Some(WidgetId::LiveWallpaper) => 26.0,
            Some(WidgetId::Visualizer) => widgets_core::measure_visualizer_width(&self.config),
            Some(WidgetId::HyprlandXkbIndicator) => 40.0,
            Some(WidgetId::NotificationUnreadCount) => 26.0,
            Some(WidgetId::Avatar) => if self.config.corner_style.is_material() { 40.0 } else { 32.0 },
            Some(WidgetId::PowerButton) => if self.config.corner_style.is_material() { 32.0 } else { 22.0 },
            Some(WidgetId::Divisor) => widgets_core::measure_divisor_width(&self.config),
            Some(WidgetId::DynamicIsland) => self.dynamic_island.target_total_width(&self.config, &self.theme, snap, now_ms),
            None => 0.0,
        }
    }

    /// Computes full frame draw list, hit regions, surface spec, and optional active popup.
    pub fn build_frame(
        &mut self,
        snap: &BarSnapshot,
        monitor: &MonitorLayout,
        now_ms: u64,
    ) -> BarFrame {
        let needs_anim = self.tick(snap, monitor, now_ms);
        let di_enabled = is_dynamic_island_enabled(&self.config);
        let tray_has_items = !snap.tray_items.is_empty();
        let left_names = filter_layout(&self.config.layouts.left_layout, tray_has_items);
        let mid_names = filter_layout(&self.config.layouts.middle_layout, tray_has_items);
        let right_names = filter_layout(&self.config.layouts.right_layout, tray_has_items);

        let pad_for = |name: &str| -> f32 {
            let is_material = self.config.corner_style.is_material();
            let paint_pill = WidgetId::parse(name)
                .map(|id| id.paints_material_pill(is_material))
                .unwrap_or(false);
            if is_material && !paint_pill { 0.0 } else { 10.0 }
        };
        let measure_list = |names: &[String]| -> Vec<f32> {
            names
                .iter()
                .map(|n| self.measure_widget(n, snap, di_enabled, now_ms) + pad_for(n))
                .collect()
        };
        let left_w = measure_list(&left_names);
        let mid_w = measure_list(&mid_names);
        let right_w = measure_list(&right_names);
        let di_left_w = if di_enabled && self.config.dynamic_island.left_widget != "none" {
            self.measure_widget(&self.config.dynamic_island.left_widget, snap, di_enabled, now_ms)
        } else {
            0.0
        };
        let di_right_w = if di_enabled && self.config.dynamic_island.right_widget != "none" {
            self.measure_widget(&self.config.dynamic_island.right_widget, snap, di_enabled, now_ms)
        } else {
            0.0
        };

        let active_preview = self.style_editor.open.then_some(&self.style_editor.preview);
        let morph_target_storage = self.tooltip_morph.active_id.as_deref().and_then(|id| {
            if self.config.tooltips.style != TooltipStyle::Morph {
                return None;
            }
            let wname = match Self::popup_kind_from_id(id)? {
                PopupKind::Clock => "clockWidget",
                PopupKind::Resources => "resources",
                PopupKind::NetworkSpeed => "networkSpeed",
                PopupKind::Battery => "batteryIndicator",
                PopupKind::Bluetooth => "bluetooth",
                PopupKind::AiUsage => "aiUsage",
                PopupKind::Weather => "weatherBar",
                PopupKind::SysTrayOverflow => "sysTray",
            };
            let edge = if self.config.bottom { Edge::Bottom } else { Edge::Top };
            Some((wname, edge, true, true))
        });

        let layout = compute_bar_layout(
            &self.config,
            &self.theme,
            monitor,
            tray_has_items,
            di_enabled,
            snap.globals.wallpaper_is_light,
            &self.auto_hide,
            snap.globals.compositor_supports_bg_effect,
            snap.globals.compositor_supports_screencopy,
            &left_w,
            &mid_w,
            &right_w,
            di_left_w,
            di_right_w,
            active_preview,
            morph_target_storage,
        );

        let visible = self.should_show_bar(snap, &monitor.name);
        let mut bar_nodes = Vec::new();
        let mut overlay_nodes = Vec::new();
        let mut hits = Vec::new();
        self.group_rects.clear();
        self.popup_rect_by_id.clear();

        if !visible {
            self.hits.clear();
            return BarFrame {
                visible: false,
                surface_spec: layout.surface_spec,
                bar_nodes,
                popup_frame: None,
                overlay_nodes,
                hits,
                needs_animation_frame: false,
            };
        }

        shell_layout::emit_bar_chrome(&layout, &self.config, &self.theme, &mut bar_nodes, &mut hits);

        for g in layout
            .left_groups
            .iter()
            .chain(layout.middle_groups.iter())
            .chain(layout.right_groups.iter())
        {
            shell_layout::emit_bar_group_background(
                g,
                &self.config,
                &self.theme,
                layout.surface_spec.glass_tier,
                &mut bar_nodes,
                &mut hits,
            );
            self.group_rects.push((g.widget_name.clone(), g.bg_rect));
            let inner = g.rect.inset(g.padding, 0.0, g.padding, 0.0);
            self.emit_widget(
                &g.widget_name,
                inner,
                snap,
                layout.surface_spec.center_only,
                di_enabled,
                g.mirrored,
                g.content_color,
                g.content_color_overridden,
                now_ms,
                &mut bar_nodes,
                &mut hits,
            );
        }

        if let Some(r) = layout.di_left_anchor {
            let di_left_name = self.config.dynamic_island.left_widget.clone();
            self.emit_widget(
                &di_left_name,
                r,
                snap,
                layout.surface_spec.center_only,
                di_enabled,
                false,
                self.theme.col_on_layer1,
                false,
                now_ms,
                &mut bar_nodes,
                &mut hits,
            );
        }
        if let Some(r) = layout.di_right_anchor {
            let di_right_name = self.config.dynamic_island.right_widget.clone();
            self.emit_widget(
                &di_right_name,
                r,
                snap,
                layout.surface_spec.center_only,
                di_enabled,
                false,
                self.theme.col_on_layer1,
                false,
                now_ms,
                &mut bar_nodes,
                &mut hits,
            );
        }

        let popup_frame = self.build_active_popup(snap, monitor, layout.surface_spec.glass_tier, &mut hits);

        if self.avatar_popup_open {
            popups::emit_avatar_popup(
                self.avatar_anchor,
                monitor.width,
                &self.theme,
                snap,
                &mut overlay_nodes,
                &mut hits,
            );
        }
        if let Some(item_id) = self.tray_menu.item_id.as_deref()
            && let Some(item) = snap.tray_items.iter().find(|it| it.id == item_id)
        {
            self.tray_menu.emit(&self.theme, item, &mut overlay_nodes, &mut hits);
        }
        if self.style_editor.open {
            popups::emit_style_editor_popup(
                &self.style_editor,
                &self.config,
                &self.theme,
                monitor.width,
                &mut overlay_nodes,
                &mut hits,
            );
        }

        self.hits = hits.clone();
        BarFrame {
            visible: true,
            surface_spec: layout.surface_spec,
            bar_nodes,
            popup_frame,
            overlay_nodes,
            hits,
            needs_animation_frame: needs_anim,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_widget(
        &mut self,
        name: &str,
        rect: Rect,
        snap: &BarSnapshot,
        center_only: bool,
        di_enabled: bool,
        mirrored: bool,
        fg: Rgba,
        fg_overridden: bool,
        now_ms: u64,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        match WidgetId::parse(name) {
            Some(WidgetId::LauncherButton) => widgets_core::emit_launcher_button(rect, &self.theme, fg, nodes, hits),
            Some(WidgetId::LeftSidebarButton) => widgets_core::emit_left_sidebar_button(rect, &self.config, &self.theme, snap, fg, nodes, hits),
            Some(WidgetId::Workspaces) => self.workspaces.emit(rect, &self.config, &self.theme, snap, fg, fg_overridden, nodes, hits),
            Some(WidgetId::ActiveWindow) => widgets_core::emit_active_window(rect, &self.theme, snap, fg, nodes),
            Some(WidgetId::ClockWidget) => {
                self.popup_rect_by_id.push((PopupKind::Clock, rect));
                widgets_core::emit_clock_widget(rect, &self.config, &self.theme, snap, fg, nodes, hits);
            }
            Some(WidgetId::Resources) => {
                self.popup_rect_by_id.push((PopupKind::Resources, rect));
                widgets_status::emit_resources(rect, &self.config, &self.theme, snap, fg, fg_overridden, nodes, hits);
            }
            Some(WidgetId::NetworkSpeed) => {
                self.popup_rect_by_id.push((PopupKind::NetworkSpeed, rect));
                widgets_status::emit_network_speed(rect, &self.theme, &self.net_sampler, fg, nodes, hits);
            }
            Some(WidgetId::BatteryIndicator) => {
                self.popup_rect_by_id.push((PopupKind::Battery, rect));
                widgets_status::emit_battery_indicator(rect, &self.config, &self.theme, snap, fg, nodes, hits);
            }
            Some(WidgetId::Bluetooth) => {
                self.popup_rect_by_id.push((PopupKind::Bluetooth, rect));
                widgets_status::emit_bluetooth(rect, &self.theme, snap, fg, nodes, hits);
            }
            Some(WidgetId::SystemIcons) => widgets_status::emit_system_icons(rect, &self.config, &self.theme, snap, fg, nodes, hits),
            Some(WidgetId::SysTray) => {
                self.popup_rect_by_id.push((PopupKind::SysTrayOverflow, rect));
                widgets_status::emit_systray(rect, &self.config, &self.theme, snap, self.hovered_tray_item.as_deref(), fg, nodes, hits);
            }
            Some(WidgetId::Media) => widgets_status::emit_media(rect, &self.config, &self.theme, snap, fg, nodes, hits),
            Some(WidgetId::AiUsage) => {
                self.popup_rect_by_id.push((PopupKind::AiUsage, rect));
                widgets_status::emit_ai_usage(rect, &self.theme, snap, fg, nodes, hits);
            }
            Some(WidgetId::WeatherBar) => {
                self.popup_rect_by_id.push((PopupKind::Weather, rect));
                widgets_status::emit_weather_bar(rect, &self.theme, snap, fg, nodes, hits);
            }
            Some(WidgetId::UpdatesCount) => widgets_status::emit_updates_count(rect, &self.config, &self.theme, snap, fg, nodes, hits),
            Some(WidgetId::UtilButtons) => {
                widgets_status::emit_util_buttons(rect, &self.config, &self.theme, snap, self.hovered_util_button, self.recording_elapsed_s, di_enabled, fg, nodes, hits);
            }
            Some(WidgetId::LiveWallpaper) => widgets_core::emit_live_wallpaper(rect, &self.theme, snap, self.hovered_live_wallpaper, fg, nodes, hits),
            Some(WidgetId::Visualizer) => widgets_core::emit_visualizer(rect, &self.theme, snap, mirrored, fg, nodes),
            Some(WidgetId::HyprlandXkbIndicator) => widgets_core::emit_xkb_indicator(rect, &self.theme, snap, fg, nodes),
            Some(WidgetId::NotificationUnreadCount) => widgets_core::emit_notification_unread_count(rect, &self.config, &self.theme, snap, fg, nodes),
            Some(WidgetId::Avatar) => {
                self.avatar_anchor = rect;
                widgets_core::emit_avatar(rect, &self.config, &self.theme, snap, nodes, hits);
            }
            Some(WidgetId::PowerButton) => widgets_core::emit_power_button(rect, &self.config, &self.theme, fg, nodes, hits),
            Some(WidgetId::Divisor) => widgets_core::emit_divisor(rect, &self.config, &self.theme, fg, nodes),
            Some(WidgetId::DynamicIsland) => {
                self.dynamic_island.emit(rect, &self.config, &self.theme, snap, center_only, now_ms, nodes, hits);
            }
            None => {}
        }
    }

    fn build_active_popup(
        &self,
        snap: &BarSnapshot,
        monitor: &MonitorLayout,
        glass_tier: GlassTier,
        hits: &mut Vec<HitRegion>,
    ) -> Option<PopupSurfaceFrame> {
        let active_id = self.tooltip_morph.active_id.as_deref()?;
        let kind = Self::popup_kind_from_id(active_id)?;
        let (cw, ch) = self.popup_content_size(kind, snap);
        let mut frame = self.tooltip_morph.compute_surface_geometry(
            &self.config,
            &self.theme,
            monitor.width,
            monitor.height,
            cw,
            ch,
            snap.globals.has_captured_window,
            glass_tier,
        )?;
        let origin = frame.card_rect.inset(
            POPUP_INNER_MARGIN,
            POPUP_INNER_MARGIN,
            POPUP_INNER_MARGIN,
            POPUP_INNER_MARGIN,
        );
        match kind {
            PopupKind::Clock => popups::emit_clock_popup(origin, &self.theme, snap, frame.fg_color, frame.fg_variant_color, &mut frame.nodes),
            PopupKind::Resources => popups::emit_resources_popup(origin, &self.theme, snap, frame.fg_color, &mut frame.nodes, hits),
            PopupKind::NetworkSpeed => popups::emit_network_speed_popup(
                origin, &self.theme, snap, self.net_sampler.download_bps, self.net_sampler.upload_bps,
                self.net_sampler.downloaded_bytes, self.net_sampler.uploaded_bytes, &mut frame.nodes,
            ),
            PopupKind::Battery => popups::emit_battery_popup(origin, &self.theme, snap, &mut frame.nodes),
            PopupKind::Bluetooth => popups::emit_bluetooth_popup(origin, &self.theme, snap, &mut frame.nodes),
            PopupKind::AiUsage => popups::emit_ai_usage_popup(origin, &self.theme, snap, &mut frame.nodes),
            PopupKind::Weather => popups::emit_weather_popup(origin, &self.theme, snap, &mut frame.nodes),
            PopupKind::SysTrayOverflow => popups::emit_systray_overflow_popup(origin, &self.config, &self.theme, snap, frame.fg_color, &mut frame.nodes, hits),
        }
        Some(frame)
    }
}
