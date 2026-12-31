//! Adapter bridging `NotificationPopupState` to `hyprlithic_services::notifications`.

use super::{
    NotificationAction, NotificationEvent, NotificationItem, NotificationPopupState,
    NotificationPosition, Urgency,
};
use hyprlithic_services::notifications::{
    NotificationCloseReason, NotificationEvent as ServiceEvent, NotificationRecord,
    NotificationServerHandle, NotificationUrgency,
};
use std::time::Instant;

/// Maps `hyprlithic_services::notifications::NotificationUrgency` -> popup `Urgency`.
pub const fn map_urgency(u: NotificationUrgency) -> Urgency {
    match u {
        NotificationUrgency::Low => Urgency::Low,
        NotificationUrgency::Normal => Urgency::Normal,
        NotificationUrgency::Critical => Urgency::Critical,
    }
}

/// Converts a `NotificationRecord` from D-Bus/JSON store into a popup `NotificationItem`.
pub fn record_to_item(rec: &NotificationRecord) -> NotificationItem {
    NotificationItem {
        id: rec.id,
        app_name: rec.app_name.clone(),
        app_icon: rec.app_icon.clone(),
        summary: rec.summary.clone(),
        body: rec.body.clone(),
        urgency: map_urgency(rec.urgency),
        actions: rec
            .actions
            .iter()
            .map(|a| NotificationAction {
                identifier: a.identifier.clone(),
                label: a.text.clone(),
            })
            .collect(),
        expire_timeout_ms: rec.expire_timeout_ms as i64,
        transient: rec.is_transient,
        progress: None,
        timestamp_ms: rec.time.max(0) as u64,
        popup: rec.popup,
        read: rec.read,
        copy_feedback_until: None,
        deadline: None,
    }
}

/// Applies `NotificationsConfig` from `hyprlithic_config` onto popup state.
pub fn apply_config(state: &mut NotificationPopupState, cfg: &hyprlithic_config::NotificationsConfig) {
    state.default_timeout_ms = cfg.timeout as i64;
    state.position = NotificationPosition::parse(&cfg.position);
}

/// Applies a single `hyprlithic_services::notifications::NotificationEvent`.
pub fn apply_service_event(state: &mut NotificationPopupState, ev: ServiceEvent, now: Instant) {
    match ev {
        ServiceEvent::Added(rec) => {
            let id = rec.id;
            state.push(record_to_item(&rec), id, now);
        }
        ServiceEvent::Closed { id, .. } => {
            state.discard_ids(&[id]);
        }
        ServiceEvent::Updated => {}
    }
}

/// Forwards a UI `NotificationEvent` back to the `org.freedesktop.Notifications` D-Bus server.
pub fn forward_ui_event(handle: &NotificationServerHandle, ev: &NotificationEvent) {
    match ev {
        NotificationEvent::InvokeAction { id, identifier } => {
            handle.invoke_action(*id, identifier.clone());
        }
        NotificationEvent::Dismissed(ids) => {
            for &id in ids {
                handle.close_and_emit(id, NotificationCloseReason::DismissedByUser);
            }
        }
        NotificationEvent::None
        | NotificationEvent::FocusTarget(_)
        | NotificationEvent::CopyBody(_)
        | NotificationEvent::ToggledGroupExpand { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_service_notification_record_and_urgency() {
        let now = Instant::now();
        let mut st = NotificationPopupState::default();
        let rec = NotificationRecord {
            id: 42,
            actions: vec![],
            app_icon: "dialog-warning".into(),
            app_name: "Updater".into(),
            desktop_entry: String::new(),
            body: "Update ready".into(),
            image: String::new(),
            summary: "System Update".into(),
            time: 1000,
            urgency: NotificationUrgency::Critical,
            popup: true,
            is_transient: false,
            expire_timeout_ms: -1,
            deadline_ms: None,
            read: false,
        };
        apply_service_event(&mut st, ServiceEvent::Added(rec), now);
        let groups = st.popup_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].max_urgency, Urgency::Critical);
    }
}
