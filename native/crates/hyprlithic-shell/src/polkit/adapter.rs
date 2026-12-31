//! Adapter wiring `PolkitState` directly to `hyprlithic_services::polkit::PolkitServiceHandle`.

use super::{PolkitCommand, PolkitRequest, PolkitState};
use hyprlithic_services::polkit::{PolkitEvent, PolkitServiceHandle};
use hyprlithic_services::util::ZeroizingString;

/// Converts a D-Bus `PolkitEvent` into updates on `PolkitState`, tracking active cookie.
pub fn apply_polkit_event(
    state: &mut PolkitState,
    active_cookie: &mut Option<String>,
    ev: PolkitEvent,
) {
    match ev {
        PolkitEvent::Begin(prompt) => {
            *active_cookie = Some(prompt.cookie);
            state.start_request(PolkitRequest {
                action_id: prompt.action_id,
                message: prompt.message,
                prompt: prompt.input_prompt,
                response_visible: prompt.response_visible,
            });
        }
        PolkitEvent::Cancel { cookie } => {
            if active_cookie.as_deref() == Some(cookie.as_str()) {
                *active_cookie = None;
                state.close();
            }
        }
        PolkitEvent::Failed { cookie, .. } => {
            if active_cookie.as_deref() == Some(cookie.as_str()) {
                state.on_auth_failed();
            }
        }
    }
}

/// Dispatches a `PolkitCommand` from UI to `PolkitServiceHandle`, wrapping secret in
/// `ZeroizingString` immediately so no lingering plaintext remains.
pub fn send_polkit_command(
    handle: &PolkitServiceHandle,
    active_cookie: &mut Option<String>,
    cmd: PolkitCommand,
) {
    match cmd {
        PolkitCommand::None => {}
        PolkitCommand::Submit(secret) => {
            if let Some(cookie) = active_cookie.clone() {
                handle.submit(cookie, ZeroizingString::from(secret));
            } else {
                let mut z = ZeroizingString::from(secret);
                z.zeroize();
            }
        }
        PolkitCommand::Cancel => {
            if let Some(cookie) = active_cookie.take() {
                handle.cancel(cookie);
            }
        }
    }
}

/// Drains all queued D-Bus events from `PolkitServiceHandle` without blocking.
pub fn drain_polkit_events(
    handle: &PolkitServiceHandle,
    state: &mut PolkitState,
    active_cookie: &mut Option<String>,
) -> usize {
    let mut count = 0usize;
    while let Ok(ev) = handle.events.try_recv() {
        apply_polkit_event(state, active_cookie, ev);
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn round_trips_polkit_mock_channel_and_zeroizes() {
        let (handle, cmd_rx, event_tx) = PolkitServiceHandle::mock_pair();
        let mut st = PolkitState::new();
        let mut cookie = None;
        event_tx
            .try_send(PolkitEvent::Begin(hyprlithic_services::polkit::PolkitPrompt {
                cookie: "ck-1".into(),
                action_id: "org.freedesktop.policykit.exec".into(),
                message: "Auth required.".into(),
                clean_message: "Auth required".into(),
                icon_name: "security".into(),
                details: HashMap::new(),
                identities: vec![],
                input_prompt: "Password:".into(),
                clean_prompt: "Password".into(),
                response_visible: false,
                awaiting_auth: false,
            }))
            .unwrap();
        assert_eq!(drain_polkit_events(&handle, &mut st, &mut cookie), 1);
        assert!(st.active);
        for ch in "pw123".chars() {
            st.push_char(ch);
        }
        let cmd = st.submit();
        send_polkit_command(&handle, &mut cookie, cmd);
        match cmd_rx.try_recv().unwrap() {
            hyprlithic_services::polkit::PolkitCommand::Submit { cookie, mut response } => {
                assert_eq!(cookie, "ck-1");
                assert_eq!(response.as_str(), "pw123");
                response.zeroize();
                assert!(response.is_empty());
            }
            _ => panic!("expected Submit"),
        }
    }
}
