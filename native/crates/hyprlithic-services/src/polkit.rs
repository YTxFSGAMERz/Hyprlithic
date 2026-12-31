use crate::util::ZeroizingString;
use async_channel::{Receiver, Sender};
use futures_lite::future::block_on;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use zbus::{Connection, interface};
use zvariant::OwnedValue;

pub const POLKIT_AGENT_OBJECT_PATH: &str = "/org/hyprlithic/PolicyKit1/AuthenticationAgent";

/// Identity entry passed to `BeginAuthentication`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolkitIdentity {
    pub kind: String,
    pub details: HashMap<String, String>,
}

/// Active Polkit authentication prompt surfaced to UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolkitPrompt {
    pub cookie: String,
    pub action_id: String,
    pub message: String,
    pub clean_message: String,
    pub icon_name: String,
    pub details: HashMap<String, String>,
    pub identities: Vec<PolkitIdentity>,
    pub input_prompt: String,
    pub clean_prompt: String,
    pub response_visible: bool,
    pub awaiting_auth: bool,
}

/// Events emitted by the PolicyKit authentication agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolkitEvent {
    Begin(PolkitPrompt),
    Cancel { cookie: String },
    Failed { cookie: String, message: String },
}

/// UI reply sent back to the waiting PolicyKit D-Bus call.
pub enum PolkitCommand {
    Submit {
        cookie: String,
        response: ZeroizingString,
    },
    Cancel {
        cookie: String,
    },
}

/// Strips trailing `.` matching `PolkitService.cleanMessage`.
pub fn clean_polkit_message(message: &str) -> String {
    message.trim().strip_suffix('.').unwrap_or(message.trim()).to_string()
}

/// Strips trailing `:` matching `PolkitService.cleanPrompt`.
pub fn clean_polkit_prompt(prompt: &str) -> String {
    prompt.trim().strip_suffix(':').unwrap_or(prompt.trim()).to_string()
}

/// Pure Polkit UI state machine mirroring `PolkitService.qml` in `spec-sys.md`.
#[derive(Debug, Clone, Default)]
pub struct PolkitAgentState {
    pub active: bool,
    pub interaction_available: bool,
    pub current: Option<PolkitPrompt>,
    pub last_error: Option<String>,
}

impl PolkitAgentState {
    pub fn begin(&mut self, prompt: PolkitPrompt) {
        self.active = true;
        self.interaction_available = true;
        self.last_error = None;
        self.current = Some(prompt);
    }

    pub fn cancel(&mut self, cookie: &str) {
        if self.current.as_ref().is_some_and(|p| p.cookie == cookie) {
            self.active = false;
            self.interaction_available = false;
            self.current = None;
        }
    }

    pub fn mark_submitting(&mut self) {
        self.interaction_available = false;
        if let Some(ref mut p) = self.current {
            p.awaiting_auth = true;
        }
    }

    pub fn mark_failed(&mut self, message: String) {
        self.interaction_available = true;
        self.last_error = Some(message);
        if let Some(ref mut p) = self.current {
            p.awaiting_auth = false;
        }
    }

    pub fn finish(&mut self) {
        self.active = false;
        self.interaction_available = false;
        self.current = None;
        self.last_error = None;
    }
}

type PendingResponder = Sender<Option<ZeroizingString>>;

struct PolkitDbusAgent {
    event_tx: Sender<PolkitEvent>,
    pending: Arc<Mutex<HashMap<String, PendingResponder>>>,
}

#[interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl PolkitDbusAgent {
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> zbus::fdo::Result<()> {
        let parsed_ids: Vec<PolkitIdentity> = identities
            .into_iter()
            .map(|(kind, map)| {
                let d = map
                    .into_iter()
                    .map(|(k, v)| (k, format!("{v:?}")))
                    .collect();
                PolkitIdentity { kind, details: d }
            })
            .collect();

        let (resp_tx, resp_rx) = async_channel::bounded::<Option<ZeroizingString>>(1);
        {
            let mut guard = self.pending.lock().expect("polkit pending poisoned");
            guard.insert(cookie.clone(), resp_tx);
        }

        let prompt = PolkitPrompt {
            cookie: cookie.clone(),
            action_id,
            clean_message: clean_polkit_message(&message),
            message,
            icon_name,
            details,
            identities: parsed_ids,
            input_prompt: "Password:".to_string(),
            clean_prompt: "Password".to_string(),
            response_visible: false,
            awaiting_auth: false,
        };
        let _ = self.event_tx.send(PolkitEvent::Begin(prompt)).await;

        let answer = resp_rx.recv().await.unwrap_or(None);
        {
            let mut guard = self.pending.lock().expect("polkit pending poisoned");
            guard.remove(&cookie);
        }

        match answer {
            Some(mut secret) => {
                // Zeroize received secret buffer immediately after handling.
                secret.zeroize();
                Ok(())
            }
            None => Err(zbus::fdo::Error::AuthFailed(
                "Authentication cancelled by user".to_string(),
            )),
        }
    }

    async fn cancel_authentication(&self, cookie: String) -> zbus::fdo::Result<()> {
        let responder = {
            let mut guard = self.pending.lock().expect("polkit pending poisoned");
            guard.remove(&cookie)
        };
        if let Some(tx) = responder {
            let _ = tx.try_send(None);
        }
        let _ = self.event_tx.try_send(PolkitEvent::Cancel { cookie });
        Ok(())
    }
}

/// Handle returned by `start_polkit_agent` bridging UI prompt/response channels.
pub struct PolkitServiceHandle {
    pub events: Receiver<PolkitEvent>,
    cmd_tx: Sender<PolkitCommand>,
    _thread: Option<JoinHandle<()>>,
}

impl PolkitServiceHandle {
    /// Creates an in-memory paired handle for UI integration tests without a system bus.
    pub fn mock_pair() -> (Self, Receiver<PolkitCommand>, Sender<PolkitEvent>) {
        let (event_tx, event_rx) = async_channel::bounded(32);
        let (cmd_tx, cmd_rx) = async_channel::bounded(32);
        (
            Self {
                events: event_rx,
                cmd_tx,
                _thread: None,
            },
            cmd_rx,
            event_tx,
        )
    }

    pub fn submit(&self, cookie: String, response: ZeroizingString) {
        let _ = self
            .cmd_tx
            .try_send(PolkitCommand::Submit { cookie, response });
    }

    pub fn cancel(&self, cookie: String) {
        let _ = self.cmd_tx.try_send(PolkitCommand::Cancel { cookie });
    }
}

/// Starts the `org.freedesktop.PolicyKit1.AuthenticationAgent` D-Bus object on the system bus
/// and registers it for `session_id` (requires appropriate polkit session context).
pub fn start_polkit_agent(session_id: String, locale: String) -> Result<PolkitServiceHandle, String> {
    let (event_tx, event_rx) = async_channel::bounded(32);
    let (cmd_tx, cmd_rx) = async_channel::bounded(32);
    let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let pending: Arc<Mutex<HashMap<String, PendingResponder>>> =
        Arc::new(Mutex::new(HashMap::new()));

    let pending_cmd = Arc::clone(&pending);
    let handle = thread::Builder::new()
        .name("hl-polkit-agent".into())
        .spawn(move || {
            let res = block_on(async move {
                let conn = Connection::system()
                    .await
                    .map_err(|e| format!("system bus failed: {e}"))?;
                let agent = PolkitDbusAgent {
                    event_tx,
                    pending: pending_cmd.clone(),
                };
                conn.object_server()
                    .at(POLKIT_AGENT_OBJECT_PATH, agent)
                    .await
                    .map_err(|e| format!("failed to export Polkit agent: {e}"))?;

                let mut subject_details: HashMap<&str, OwnedValue> = HashMap::new();
                subject_details.insert(
                    "session-id",
                    OwnedValue::from(zvariant::Str::from(session_id.as_str())),
                );
                let subject = ("unix-session", subject_details);
                conn.call_method(
                    Some("org.freedesktop.PolicyKit1"),
                    "/org/freedesktop/PolicyKit1/Authority",
                    Some("org.freedesktop.PolicyKit1.Authority"),
                    "RegisterAuthenticationAgent",
                    &(subject, locale.as_str(), POLKIT_AGENT_OBJECT_PATH),
                )
                .await
                .map_err(|e| format!("RegisterAuthenticationAgent failed: {e}"))?;

                let _ = ready_tx.send(Ok(()));

                while let Ok(cmd) = cmd_rx.recv().await {
                    match cmd {
                        PolkitCommand::Submit { cookie, response } => {
                            let tx = pending_cmd.lock().ok().and_then(|mut g| g.remove(&cookie));
                            if let Some(tx) = tx {
                                let _ = tx.try_send(Some(response));
                            }
                        }
                        PolkitCommand::Cancel { cookie } => {
                            let tx = pending_cmd.lock().ok().and_then(|mut g| g.remove(&cookie));
                            if let Some(tx) = tx {
                                let _ = tx.try_send(None);
                            }
                        }
                    }
                }
                Ok::<(), String>(())
            });
            if let Err(e) = res {
                let _ = e;
            }
        })
        .map_err(|e| format!("failed to spawn polkit thread: {e}"))?;

    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(PolkitServiceHandle {
            events: event_rx,
            cmd_tx,
            _thread: Some(handle),
        }),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("timed out registering Polkit agent".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_message_and_prompt_and_drives_state_machine() {
        assert_eq!(clean_polkit_message("Authentication is required."), "Authentication is required");
        assert_eq!(clean_polkit_prompt("Password:"), "Password");

        let mut st = PolkitAgentState::default();
        assert!(!st.active);
        st.begin(PolkitPrompt {
            cookie: "abc".into(),
            action_id: "org.freedesktop.policykit.exec".into(),
            message: "Auth.".into(),
            clean_message: clean_polkit_message("Auth."),
            icon_name: "security".into(),
            details: HashMap::new(),
            identities: vec![],
            input_prompt: "Password:".into(),
            clean_prompt: clean_polkit_prompt("Password:"),
            response_visible: false,
            awaiting_auth: false,
        });
        assert!(st.active && st.interaction_available);
        st.mark_submitting();
        assert!(!st.interaction_available);
        st.mark_failed("Wrong password".into());
        assert!(st.interaction_available);
        st.cancel("abc");
        assert!(!st.active);
    }

    #[test]
    fn mock_channel_round_trip() {
        let (handle, cmd_rx, _event_tx) = PolkitServiceHandle::mock_pair();
        handle.submit("c1".into(), ZeroizingString::from("pw".to_string()));
        match cmd_rx.try_recv().unwrap() {
            PolkitCommand::Submit { cookie, mut response } => {
                assert_eq!(cookie, "c1");
                assert_eq!(response.as_str(), "pw");
                response.zeroize();
                assert!(response.is_empty());
            }
            _ => panic!("expected submit"),
        }
    }
}
