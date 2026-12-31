//! `quickshell:notificationPopup` — notification stack, grouping, timeouts, and gestures.
//!
//! Mirrors `modules/ii/notificationPopup/*` and `services/Notifications.qml`:
//! - Width `410px`, margins `4px` on active edges, spacing `3px`.
//! - Positions: `top_left`, `top_center`, `top_right` (`"top"` alias),
//!   `bottom_left`, `bottom_center`, `bottom_right` (`"bottom"` alias, config default).
//! - Grouping by `app_name`, sorted by latest timestamp descending.
//! - Collapsed group max height `min(80, row_height + 20)`, shows top 2 (2nd @ `0.5` opacity if `> 2`).
//! - Timeout: `< 0` -> default (`7000ms`), `0` -> persistent, `> 0` -> sender ms.
//!   Transient notifications discard on timeout; non-transient move to history (`popup = false`).
//! - Hover cancels timeout for all notifications in the group; unhover restarts timeout.
//! - Swipe > `70px` dismisses with parallax (`0.3x` diff 1, `0.1x` diff 2).
//! - Urgency styles (`Low`/`Normal`/`Critical`) + Chromium `<a ...>` block strip + `<img` spacing.
//! - D-Bus `org.freedesktop.Notifications` capabilities constant list.

pub mod adapter;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const NAMESPACE: &str = "quickshell:notificationPopup";
pub const GLASS_NAMESPACE: &str = "hyprlithic-popup";
pub const LAYER_OVERLAY: u32 = 3;
pub const POPUP_WIDTH_PX: i32 = 410;
pub const POPUP_MARGIN_PX: i32 = 4;
pub const GROUP_SPACING_PX: i32 = 3;
pub const GROUP_COLLAPSED_MAX_HEIGHT_PX: i32 = 80;
pub const CARD_RADIUS_PX: f32 = 17.0;
pub const ACTION_BUTTON_HEIGHT_PX: i32 = 34;
pub const ACTION_BUTTON_RADIUS_PX: f32 = 12.0;
pub const APP_ICON_SIZE_PX: i32 = 38;
pub const SWIPE_DISMISS_THRESHOLD_PX: f32 = 70.0;
pub const DEFAULT_TIMEOUT_MS: i64 = 7000;
pub const COPY_FEEDBACK_MS: u64 = 1500;

/// Advertised `org.freedesktop.Notifications` capabilities matching `services/Notifications.qml`.
pub const DBUS_CAPABILITIES: &[&str] = &[
    "actions",
    "body",
    "body-hyperlinks",
    "body-images",
    "body-markup",
    "icon-static",
    "persistence",
];

/// Notification popup anchor position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotificationPosition {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Default for NotificationPosition {
    fn default() -> Self {
        Self::BottomRight
    }
}

impl NotificationPosition {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top_left" => Self::TopLeft,
            "top_center" => Self::TopCenter,
            "top_right" | "top" => Self::TopRight,
            "bottom_left" => Self::BottomLeft,
            "bottom_center" => Self::BottomCenter,
            "bottom_right" | "bottom" => Self::BottomRight,
            _ => Self::BottomRight,
        }
    }

    pub const fn is_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::BottomCenter | Self::BottomRight)
    }

    pub const fn is_bottom_to_top(self) -> bool {
        self.is_bottom()
    }

    pub const fn layer_anchor(self) -> u32 {
        match self {
            Self::TopLeft => 1 | 4,
            Self::TopCenter => 1,
            Self::TopRight => 1 | 8,
            Self::BottomLeft => 2 | 4,
            Self::BottomCenter => 2,
            Self::BottomRight => 2 | 8,
        }
    }
}

/// Freedesktop notification urgency level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Urgency {
    Low = 0,
    Normal = 1,
    Critical = 2,
}

impl Urgency {
    /// App icon badge shape matching `NotificationAppIcon.qml`.
    pub fn icon_shape(self, id: u32) -> &'static str {
        match self {
            Self::Critical => {
                if id.is_multiple_of(2) {
                    "VerySunny"
                } else {
                    "SoftBurst"
                }
            }
            Self::Low | Self::Normal => "Circle",
        }
    }

    pub const fn fallback_symbol(self) -> &'static str {
        match self {
            Self::Critical => "priority_high",
            Self::Low | Self::Normal => "notifications",
        }
    }

    /// M3 color role tokens for icon chip, expanded card bg, and action button.
    pub const fn color_roles(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Critical => ("primaryContainer", "secondaryContainerMix035", "secondaryContainer"),
            Self::Low | Self::Normal => ("secondaryContainer", "layer3", "layer4"),
        }
    }
}

/// Glass chrome descriptor passed to the scene/layer renderer for a popup group card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotificationGlassChrome {
    pub radius_px: f32,
    pub shadow_enabled: bool,
    pub glass_enabled: bool,
    pub width_px: i32,
    pub margin_px: i32,
}

impl Default for NotificationGlassChrome {
    fn default() -> Self {
        Self {
            radius_px: CARD_RADIUS_PX,
            shadow_enabled: true,
            glass_enabled: true,
            width_px: POPUP_WIDTH_PX,
            margin_px: POPUP_MARGIN_PX,
        }
    }
}

/// Notification inline action button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationAction {
    pub identifier: String,
    pub label: String,
}

/// Single notification record.
#[derive(Debug, Clone, PartialEq)]
pub struct NotificationItem {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
    pub actions: Vec<NotificationAction>,
    /// `< 0` uses config default, `0` never expires, `> 0` sender ms.
    pub expire_timeout_ms: i64,
    pub transient: bool,
    pub progress: Option<f32>,
    pub timestamp_ms: u64,
    pub popup: bool,
    pub read: bool,
    pub copy_feedback_until: Option<Instant>,
    pub deadline: Option<Instant>,
}

/// Grouped notifications sharing the same `app_name`.
#[derive(Debug, Clone, PartialEq)]
pub struct NotificationGroup {
    pub app_name: String,
    pub latest_timestamp_ms: u64,
    pub expanded: bool,
    pub hovered: bool,
    pub max_urgency: Urgency,
    /// Ordered newest-first for rendering.
    pub items: Vec<NotificationItem>,
}

impl NotificationGroup {
    /// Collapsed height clamped to `GROUP_COLLAPSED_MAX_HEIGHT_PX` (80px).
    pub fn visual_height(&self, row_implicit_height: i32, expanded_height: i32) -> i32 {
        if self.expanded {
            expanded_height.max(row_implicit_height)
        } else {
            (row_implicit_height + 20).min(GROUP_COLLAPSED_MAX_HEIGHT_PX)
        }
    }

    /// Items visible in collapsed mode (top 2, 2nd at `0.5` opacity when `count > 2`).
    pub fn visible_items_with_opacity(&self) -> Vec<(&NotificationItem, f32)> {
        if self.expanded {
            self.items.iter().map(|n| (n, 1.0)).collect()
        } else {
            let total = self.items.len();
            self.items
                .iter()
                .take(2)
                .enumerate()
                .map(|(idx, n)| {
                    let opacity = if idx == 1 && total > 2 { 0.5 } else { 1.0 };
                    (n, opacity)
                })
                .collect()
        }
    }
}

/// Outcomes returned when interacting with notification popups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationEvent {
    None,
    FocusTarget(u32),
    InvokeAction { id: u32, identifier: String },
    CopyBody(String),
    Dismissed(Vec<u32>),
    ToggledGroupExpand { app_name: String, expanded: bool },
}

/// Adjacent-item swipe parallax multiplier matching `NotificationListView.qml`.
pub const fn swipe_parallax_factor(index_distance: usize) -> f32 {
    match index_distance {
        0 => 1.0,
        1 => 0.3,
        2 => 0.1,
        _ => 0.0,
    }
}

/// Formats rich-text notification body matching `NotificationItem.qml`:
/// - Chromium browsers: strip leading `<a ...>...</a>` block before `\n\n`.
/// - Prefix `<img` tags with `\n\n` so inline images sit cleanly on their own block.
pub fn format_notification_body(app_name: &str, body: &str) -> String {
    let lower_app = app_name.to_ascii_lowercase();
    let is_chromium = lower_app.contains("chrom")
        || lower_app.contains("brave")
        || lower_app.contains("edge")
        || lower_app.contains("vivaldi");
    let mut s = body.to_string();
    if is_chromium
        && s.trim_start().starts_with("<a ")
        && let Some(idx) = s.find("\n\n")
    {
        s = s[idx + 2..].to_string();
    }
    if s.contains("<img") {
        s = s.replace("<img", "\n\n<img");
    }
    s
}

/// Keyword-based fallback Material Symbol name matching `NotificationUtils.findSuitableMaterialSymbol`.
pub fn guess_material_symbol(summary: &str, body: &str) -> &'static str {
    let text = format!("{summary} {body}").to_ascii_lowercase();
    if text.contains("battery") || text.contains("charge") {
        "battery_charging_full"
    } else if text.contains("download") {
        "download"
    } else if text.contains("update") || text.contains("upgrade") {
        "system_update"
    } else if text.contains("screenshot") || text.contains("record") {
        "photo_camera"
    } else if text.contains("mail") || text.contains("message") || text.contains("chat") {
        "chat"
    } else if text.contains("error") || text.contains("fail") {
        "error"
    } else if text.contains("music") || text.contains("playing") {
        "music_note"
    } else {
        "notifications"
    }
}

/// Full popup + history notification manager state.
#[derive(Debug, Clone)]
pub struct NotificationPopupState {
    pub default_timeout_ms: i64,
    pub position: NotificationPosition,
    pub silent: bool,
    pub popup_inhibited: bool,
    pub screen_locked: bool,
    pub dynamic_island_enabled: bool,
    items: Vec<NotificationItem>,
    expanded_apps: BTreeMap<String, bool>,
    hovered_apps: BTreeMap<String, bool>,
}

impl Default for NotificationPopupState {
    fn default() -> Self {
        Self::new(DEFAULT_TIMEOUT_MS, NotificationPosition::BottomRight)
    }
}

impl NotificationPopupState {
    pub fn new(default_timeout_ms: i64, position: NotificationPosition) -> Self {
        Self {
            default_timeout_ms,
            position,
            silent: false,
            popup_inhibited: false,
            screen_locked: false,
            dynamic_island_enabled: false,
            items: Vec::new(),
            expanded_apps: BTreeMap::new(),
            hovered_apps: BTreeMap::new(),
        }
    }

    fn effective_timeout_ms(&self, expire_timeout_ms: i64) -> Option<u64> {
        if expire_timeout_ms == 0 {
            None
        } else if expire_timeout_ms < 0 {
            if self.default_timeout_ms <= 0 {
                None
            } else {
                Some(self.default_timeout_ms as u64)
            }
        } else {
            Some(expire_timeout_ms as u64)
        }
    }

    pub fn is_window_visible(&self) -> bool {
        !self.screen_locked
            && !self.dynamic_island_enabled
            && self.items.iter().any(|n| n.popup)
    }

    pub fn unread_count(&self) -> usize {
        self.items.iter().filter(|n| !n.read).count()
    }

    pub fn push(&mut self, mut item: NotificationItem, replaces_id: u32, now: Instant) {
        if replaces_id != 0 {
            self.items.retain(|n| n.id != replaces_id);
        }
        let show_popup = !self.silent && !self.popup_inhibited;
        item.popup = show_popup;
        item.read = false;
        item.progress = item.progress.map(|p| p.clamp(0.0, 1.0));
        let hovered = self.hovered_apps.get(&item.app_name).copied().unwrap_or(false);
        item.deadline = if show_popup && !hovered {
            self.effective_timeout_ms(item.expire_timeout_ms)
                .map(|ms| now + Duration::from_millis(ms))
        } else {
            None
        };
        self.items.push(item);
    }

    pub fn popup_groups(&self) -> Vec<NotificationGroup> {
        self.build_groups(true)
    }

    pub fn history_groups(&self) -> Vec<NotificationGroup> {
        self.build_groups(false)
    }

    fn build_groups(&self, popup_only: bool) -> Vec<NotificationGroup> {
        let mut by_app: BTreeMap<String, Vec<NotificationItem>> = BTreeMap::new();
        for item in &self.items {
            if popup_only && !item.popup {
                continue;
            }
            by_app
                .entry(item.app_name.clone())
                .or_default()
                .push(item.clone());
        }
        let mut groups: Vec<NotificationGroup> = by_app
            .into_iter()
            .map(|(app_name, mut items)| {
                items.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms).then(b.id.cmp(&a.id)));
                let latest = items.first().map(|n| n.timestamp_ms).unwrap_or(0);
                let max_urgency = items.iter().map(|n| n.urgency).max().unwrap_or(Urgency::Normal);
                let expanded = self.expanded_apps.get(&app_name).copied().unwrap_or(false);
                let hovered = self.hovered_apps.get(&app_name).copied().unwrap_or(false);
                NotificationGroup {
                    app_name,
                    latest_timestamp_ms: latest,
                    expanded,
                    hovered,
                    max_urgency,
                    items,
                }
            })
            .collect();
        groups.sort_by(|a, b| {
            b.latest_timestamp_ms
                .cmp(&a.latest_timestamp_ms)
                .then(a.app_name.cmp(&b.app_name))
        });
        groups
    }

    /// Hover cancels timeout for every popup notification in `app_name`; unhover restarts it.
    pub fn set_group_hover(&mut self, app_name: &str, hovered: bool, now: Instant) {
        self.hovered_apps.insert(app_name.to_string(), hovered);
        let default_ms = self.default_timeout_ms;
        for item in &mut self.items {
            if item.app_name != app_name || !item.popup {
                continue;
            }
            if hovered {
                item.deadline = None;
            } else {
                item.deadline = if item.expire_timeout_ms == 0 {
                    None
                } else if item.expire_timeout_ms < 0 {
                    (default_ms > 0).then(|| now + Duration::from_millis(default_ms as u64))
                } else {
                    Some(now + Duration::from_millis(item.expire_timeout_ms as u64))
                };
            }
        }
    }

    pub fn toggle_group_expand(&mut self, app_name: &str) -> bool {
        let entry = self.expanded_apps.entry(app_name.to_string()).or_insert(false);
        *entry = !*entry;
        *entry
    }

    pub fn left_click_group(&mut self, app_name: &str) -> NotificationEvent {
        let popup_ids: Vec<u32> = self
            .items
            .iter()
            .filter(|n| n.popup && n.app_name == app_name)
            .map(|n| n.id)
            .collect();
        match popup_ids.as_slice() {
            [only_id] => NotificationEvent::FocusTarget(*only_id),
            [] => NotificationEvent::None,
            _ => {
                let expanded = self.toggle_group_expand(app_name);
                NotificationEvent::ToggledGroupExpand {
                    app_name: app_name.to_string(),
                    expanded,
                }
            }
        }
    }

    pub fn swipe_release(&mut self, ids: &[u32], delta_x: f32) -> NotificationEvent {
        if delta_x.abs() > SWIPE_DISMISS_THRESHOLD_PX {
            self.discard_ids(ids);
            NotificationEvent::Dismissed(ids.to_vec())
        } else {
            NotificationEvent::None
        }
    }

    pub fn invoke_action(&mut self, id: u32, identifier: &str) -> NotificationEvent {
        self.discard_ids(&[id]);
        NotificationEvent::InvokeAction {
            id,
            identifier: identifier.to_string(),
        }
    }

    pub fn copy_body(&mut self, id: u32, now: Instant) -> NotificationEvent {
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id) {
            n.copy_feedback_until = Some(now + Duration::from_millis(COPY_FEEDBACK_MS));
            return NotificationEvent::CopyBody(n.body.clone());
        }
        NotificationEvent::None
    }

    pub fn discard_ids(&mut self, ids: &[u32]) {
        self.items.retain(|n| !ids.contains(&n.id));
    }

    pub fn discard_all(&mut self) {
        self.items.clear();
        self.expanded_apps.clear();
        self.hovered_apps.clear();
    }

    pub fn timeout_all(&mut self) {
        self.items.retain(|n| !(n.popup && n.transient));
        for n in &mut self.items {
            n.popup = false;
            n.deadline = None;
        }
    }

    pub fn mark_all_read(&mut self) {
        for n in &mut self.items {
            n.read = true;
        }
    }

    /// Processes expired popup deadlines & copy-icon feedback timers.
    /// Returns IDs that timed out (transient discarded, non-transient moved to history).
    pub fn tick(&mut self, now: Instant) -> Vec<u32> {
        let mut timed_out = Vec::new();
        let mut discard_transient = Vec::new();
        for n in &mut self.items {
            if let Some(until) = n.copy_feedback_until
                && now >= until
            {
                n.copy_feedback_until = None;
            }
            if n.popup
                && let Some(deadline) = n.deadline
                && now >= deadline
            {
                n.popup = false;
                n.deadline = None;
                timed_out.push(n.id);
                if n.transient {
                    discard_transient.push(n.id);
                }
            }
        }
        if !discard_transient.is_empty() {
            self.items.retain(|n| !discard_transient.contains(&n.id));
        }
        timed_out
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.items
            .iter()
            .filter_map(|n| {
                let d = n.popup.then_some(n.deadline).flatten();
                let c = n.copy_feedback_until;
                match (d, c) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                }
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: u32, app: &str, ts: u64, timeout: i64, transient: bool) -> NotificationItem {
        NotificationItem {
            id,
            app_name: app.to_string(),
            app_icon: String::new(),
            summary: format!("Summary {id}"),
            body: format!("Body {id}"),
            urgency: Urgency::Normal,
            actions: vec![NotificationAction {
                identifier: "open".to_string(),
                label: "Open".to_string(),
            }],
            expire_timeout_ms: timeout,
            transient,
            progress: Some(0.5),
            timestamp_ms: ts,
            popup: true,
            read: false,
            copy_feedback_until: None,
            deadline: None,
        }
    }

    #[test]
    fn groups_by_app_sorts_latest_and_handles_collapse() {
        let now = Instant::now();
        let mut st = NotificationPopupState::default();
        st.push(mk(1, "Slack", 100, -1, false), 0, now);
        st.push(mk(2, "Firefox", 200, -1, false), 0, now);
        st.push(mk(3, "Slack", 300, -1, false), 0, now);
        st.push(mk(4, "Slack", 400, -1, false), 0, now);

        let groups = st.popup_groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].app_name, "Slack");
        assert_eq!(groups[0].items.len(), 3);
        let vis = groups[0].visible_items_with_opacity();
        assert_eq!(vis.len(), 2);
        assert_eq!(vis[0].1, 1.0);
        assert_eq!(vis[1].1, 0.5);
        assert_eq!(groups[0].visual_height(100, 300), 80);

        assert!(matches!(
            st.left_click_group("Slack"),
            NotificationEvent::ToggledGroupExpand { expanded: true, .. }
        ));
        assert_eq!(st.left_click_group("Firefox"), NotificationEvent::FocusTarget(2));
    }

    #[test]
    fn hover_cancels_timeout_and_transient_discards() {
        let t0 = Instant::now();
        let mut st = NotificationPopupState::new(5000, NotificationPosition::BottomRight);
        st.push(mk(1, "AppA", 10, -1, false), 0, t0);
        st.push(mk(2, "AppB", 20, 2000, true), 0, t0);
        st.push(mk(3, "AppC", 30, 0, false), 0, t0);

        st.set_group_hover("AppA", true, t0 + Duration::from_secs(1));
        assert_eq!(st.tick(t0 + Duration::from_secs(6)), vec![2]);
        assert!(st.popup_groups().iter().any(|g| g.app_name == "AppA"));
        assert!(st.popup_groups().iter().any(|g| g.app_name == "AppC"));
        assert!(st.history_groups().iter().all(|g| g.app_name != "AppB"));

        st.set_group_hover("AppA", false, t0 + Duration::from_secs(6));
        assert_eq!(st.tick(t0 + Duration::from_secs(12)), vec![1]);
        assert!(st.history_groups().iter().any(|g| g.app_name == "AppA"));
    }

    #[test]
    fn swipe_parallax_and_chromium_body_formatting() {
        assert_eq!(swipe_parallax_factor(0), 1.0);
        assert_eq!(swipe_parallax_factor(1), 0.3);
        assert_eq!(swipe_parallax_factor(2), 0.1);
        assert_eq!(swipe_parallax_factor(3), 0.0);

        let formatted = format_notification_body("Brave", "<a href=\"x\">site</a>\n\nHello<img src=\"a\">");
        assert_eq!(formatted, "Hello\n\n<img src=\"a\">");
        assert_eq!(NotificationPosition::parse("top"), NotificationPosition::TopRight);
        assert_eq!(NotificationPosition::parse("bottom"), NotificationPosition::BottomRight);
    }
}
