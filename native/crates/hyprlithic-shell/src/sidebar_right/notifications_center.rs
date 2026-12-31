//! Grouped Notification Center inside the right sidebar.
//!
//! Mirrors `notifications/NotificationList.qml` and `NotificationStatusButton.qml`.

use std::collections::{BTreeMap, BTreeSet};

/// Notification urgency level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotificationUrgency {
    Low,
    #[default]
    Normal,
    Critical,
}

/// Action button attached to a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationActionButton {
    pub id: String,
    pub label: String,
}

/// A single notification entry in the Notification Center history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: u64,
    pub app_name: String,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    pub urgency: NotificationUrgency,
    pub timestamp_ms: u64,
    pub read: bool,
    pub actions: Vec<NotificationActionButton>,
    pub supports_inline_reply: bool,
    pub reply_placeholder: Option<String>,
}

/// Notifications grouped by `app_name`, ordered newest-first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationGroup<'a> {
    pub app_name: String,
    pub items: Vec<&'a NotificationItem>,
    pub expanded: bool,
    pub unread_count: usize,
    pub latest_timestamp_ms: u64,
}

/// Actions emitted by the Notification Center.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationsCenterAction {
    SetDnd(bool),
    InvokeAction {
        notification_id: u64,
        action_id: String,
    },
    SendInlineReply {
        notification_id: u64,
        text: String,
    },
    DismissNotification(u64),
    DismissGroup(String),
    ClearAll,
}

/// State of the Notification Center subpanel.
#[derive(Debug, Clone, Default)]
pub struct NotificationsCenterState {
    pub items: Vec<NotificationItem>,
    pub dnd: bool,
    pub expanded_groups: BTreeSet<String>,
    pub selected_group_index: usize,
    pub inline_reply_target: Option<u64>,
    pub inline_reply_draft: String,
}

impl NotificationsCenterState {
    pub fn push(&mut self, item: NotificationItem) {
        self.items.push(item);
    }

    pub fn unread_total(&self) -> usize {
        self.items.iter().filter(|i| !i.read).count()
    }

    pub fn total_count(&self) -> usize {
        self.items.len()
    }

    pub fn status_text(&self) -> String {
        format!("{} notifications", self.items.len())
    }

    pub fn groups(&self) -> Vec<NotificationGroup<'_>> {
        let mut by_app: BTreeMap<String, Vec<&NotificationItem>> = BTreeMap::new();
        for item in &self.items {
            by_app.entry(item.app_name.clone()).or_default().push(item);
        }

        let mut groups: Vec<NotificationGroup<'_>> = by_app
            .into_iter()
            .map(|(app_name, mut items)| {
                items.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms).then_with(|| b.id.cmp(&a.id)));
                let latest_timestamp_ms = items.first().map(|i| i.timestamp_ms).unwrap_or(0);
                let unread_count = items.iter().filter(|i| !i.read).count();
                let expanded = self.expanded_groups.contains(&app_name);
                NotificationGroup {
                    app_name,
                    items,
                    expanded,
                    unread_count,
                    latest_timestamp_ms,
                }
            })
            .collect();

        groups.sort_by(|a, b| {
            b.latest_timestamp_ms
                .cmp(&a.latest_timestamp_ms)
                .then_with(|| a.app_name.cmp(&b.app_name))
        });
        groups
    }

    pub fn toggle_group_expand(&mut self, app_name: &str) -> bool {
        if self.expanded_groups.contains(app_name) {
            self.expanded_groups.remove(app_name);
            false
        } else {
            self.expanded_groups.insert(app_name.to_string());
            true
        }
    }

    pub fn mark_read(&mut self, notification_id: u64) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == notification_id) {
            item.read = true;
            true
        } else {
            false
        }
    }

    pub fn mark_group_read(&mut self, app_name: &str) -> usize {
        let mut count = 0;
        for item in &mut self.items {
            if item.app_name == app_name && !item.read {
                item.read = true;
                count += 1;
            }
        }
        count
    }

    pub fn mark_all_read(&mut self) -> usize {
        let mut count = 0;
        for item in &mut self.items {
            if !item.read {
                item.read = true;
                count += 1;
            }
        }
        count
    }

    pub fn toggle_dnd(&mut self) -> NotificationsCenterAction {
        self.dnd = !self.dnd;
        NotificationsCenterAction::SetDnd(self.dnd)
    }

    pub fn trigger_action(
        &mut self,
        notification_id: u64,
        action_id: &str,
    ) -> Option<NotificationsCenterAction> {
        let item = self.items.iter().find(|i| i.id == notification_id)?;
        if !item.actions.iter().any(|a| a.id == action_id) {
            return None;
        }
        self.mark_read(notification_id);
        Some(NotificationsCenterAction::InvokeAction {
            notification_id,
            action_id: action_id.to_string(),
        })
    }

    pub fn dismiss(&mut self, notification_id: u64) -> Option<NotificationsCenterAction> {
        let before = self.items.len();
        self.items.retain(|i| i.id != notification_id);
        if self.items.len() == before {
            return None;
        }
        if self.inline_reply_target == Some(notification_id) {
            self.cancel_inline_reply();
        }
        self.clamp_selection();
        Some(NotificationsCenterAction::DismissNotification(
            notification_id,
        ))
    }

    pub fn dismiss_group(&mut self, app_name: &str) -> Option<NotificationsCenterAction> {
        let before = self.items.len();
        self.items.retain(|i| i.app_name != app_name);
        if self.items.len() == before {
            return None;
        }
        self.expanded_groups.remove(app_name);
        if let Some(target) = self.inline_reply_target
            && !self.items.iter().any(|i| i.id == target)
        {
            self.cancel_inline_reply();
        }
        self.clamp_selection();
        Some(NotificationsCenterAction::DismissGroup(
            app_name.to_string(),
        ))
    }

    pub fn clear_all(&mut self) -> NotificationsCenterAction {
        self.items.clear();
        self.expanded_groups.clear();
        self.selected_group_index = 0;
        self.cancel_inline_reply();
        NotificationsCenterAction::ClearAll
    }

    pub fn open_inline_reply(&mut self, notification_id: u64) -> bool {
        let supported = self
            .items
            .iter()
            .any(|i| i.id == notification_id && i.supports_inline_reply);
        if supported {
            self.inline_reply_target = Some(notification_id);
            self.inline_reply_draft.clear();
            true
        } else {
            false
        }
    }

    pub fn update_inline_reply_draft(&mut self, text: impl Into<String>) {
        if self.inline_reply_target.is_some() {
            self.inline_reply_draft = text.into();
        }
    }

    pub fn submit_inline_reply(&mut self) -> Option<NotificationsCenterAction> {
        let target = self.inline_reply_target?;
        let text = self.inline_reply_draft.trim().to_string();
        if text.is_empty() {
            return None;
        }
        self.inline_reply_target = None;
        self.inline_reply_draft.clear();
        self.mark_read(target);
        Some(NotificationsCenterAction::SendInlineReply {
            notification_id: target,
            text,
        })
    }

    pub fn cancel_inline_reply(&mut self) {
        self.inline_reply_target = None;
        self.inline_reply_draft.clear();
    }

    pub fn select_next_group(&mut self) {
        let len = self.groups().len();
        if len > 0 {
            self.selected_group_index = (self.selected_group_index + 1) % len;
        }
    }

    pub fn select_prev_group(&mut self) {
        let len = self.groups().len();
        if len > 0 {
            self.selected_group_index = if self.selected_group_index == 0 {
                len - 1
            } else {
                self.selected_group_index - 1
            };
        }
    }

    fn clamp_selection(&mut self) {
        let len = self.groups().len();
        if len == 0 {
            self.selected_group_index = 0;
        } else if self.selected_group_index >= len {
            self.selected_group_index = len - 1;
        }
    }
}
