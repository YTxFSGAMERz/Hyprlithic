//! `quickshell:polkit` — `org.freedesktop.PolicyKit1` authentication dialog state machine.
//!
//! Mirrors `modules/ii/polkit/FullscreenPolkitWindow.qml` & `PolkitContent.qml`:
//! - Layer-shell namespace `quickshell:polkit`, `WlrLayer::Overlay`, keyboard focus `OnDemand`.
//! - Centered `450px` glass `WindowDialog`: `security` icon (26px), `"Authentication"` title,
//!   `cleanMessage` (strips trailing `.`), input field (`responseVisible` toggle, `cleanPrompt`
//!   strips trailing `:`, fallback `"Password"`/`"Input"`), `Cancel` & `OK` buttons.
//! - Zeroizes buffered response bytes on submit, cancel, failure, and drop.

pub mod adapter;

pub const NAMESPACE: &str = "quickshell:polkit";
pub const GLASS_NAMESPACE: &str = "hyprlithic-overlay";
pub const LAYER_OVERLAY: u32 = 3;
pub const DIALOG_WIDTH_PX: i32 = 450;
pub const SECURITY_ICON_SIZE_PX: i32 = 26;

/// Active PolicyKit authentication request delivered from `org.freedesktop.PolicyKit1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolkitRequest {
    pub action_id: String,
    pub message: String,
    pub prompt: String,
    pub response_visible: bool,
}

/// Output action produced by the Polkit UI back to the D-Bus agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolkitCommand {
    None,
    Submit(String),
    Cancel,
}

/// Zeroizes string buffer contents in place.
fn zeroize_string(s: &mut String) {
    // SAFETY: writing ASCII zeroes preserves valid UTF-8.
    unsafe {
        for b in s.as_bytes_mut() {
            std::ptr::write_volatile(b, 0);
        }
    }
    s.clear();
}

/// Strips trailing `.` matching `PolkitService.cleanMessage`.
pub fn clean_message(message: &str) -> String {
    message.trim().trim_end_matches('.').trim().to_string()
}

/// Strips trailing `:` matching `PolkitService.cleanPrompt`, with fallback.
pub fn clean_prompt(prompt: &str, response_visible: bool) -> String {
    let cleaned = prompt.trim().trim_end_matches(':').trim();
    if cleaned.is_empty() {
        if response_visible {
            "Input".to_string()
        } else {
            "Password".to_string()
        }
    } else {
        cleaned.to_string()
    }
}

/// State machine for the fullscreen PolicyKit prompt across monitors.
#[derive(Debug)]
pub struct PolkitState {
    pub active: bool,
    pub interaction_available: bool,
    pub awaiting_auth: bool,
    pub failed: bool,
    pub should_refocus: bool,
    pub request: Option<PolkitRequest>,
    input: String,
}

impl Default for PolkitState {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PolkitState {
    fn drop(&mut self) {
        zeroize_string(&mut self.input);
    }
}

impl PolkitState {
    pub fn new() -> Self {
        Self {
            active: false,
            interaction_available: false,
            awaiting_auth: false,
            failed: false,
            should_refocus: false,
            request: None,
            input: String::new(),
        }
    }

    pub fn start_request(&mut self, request: PolkitRequest) {
        zeroize_string(&mut self.input);
        self.request = Some(request);
        self.active = true;
        self.interaction_available = true;
        self.awaiting_auth = false;
        self.failed = false;
        self.should_refocus = true;
    }

    pub fn push_char(&mut self, ch: char) {
        if self.interaction_available && !self.awaiting_auth && !ch.is_control() {
            self.input.push(ch);
            self.failed = false;
        }
    }

    pub fn backspace(&mut self) {
        if self.interaction_available && !self.awaiting_auth {
            self.input.pop();
        }
    }

    pub fn input_len(&self) -> usize {
        self.input.chars().count()
    }

    /// Rendered input representation: plain text if `response_visible`, else bullet mask.
    pub fn display_input(&self) -> String {
        let visible = self.request.as_ref().is_some_and(|r| r.response_visible);
        if visible {
            self.input.clone()
        } else {
            "•".repeat(self.input.chars().count())
        }
    }

    pub fn display_message(&self) -> String {
        self.request
            .as_ref()
            .map(|r| clean_message(&r.message))
            .unwrap_or_default()
    }

    pub fn display_prompt(&self) -> String {
        self.request
            .as_ref()
            .map(|r| clean_prompt(&r.prompt, r.response_visible))
            .unwrap_or_else(|| "Password".to_string())
    }

    /// Handles `Enter` / `OK` click; returns `Submit` and zeroes internal buffer.
    pub fn submit(&mut self) -> PolkitCommand {
        if !self.active || !self.interaction_available || self.awaiting_auth {
            return PolkitCommand::None;
        }
        let secret = std::mem::take(&mut self.input);
        self.awaiting_auth = true;
        self.interaction_available = false;
        self.failed = false;
        PolkitCommand::Submit(secret)
    }

    /// Handles `Esc` / `Cancel` click.
    pub fn cancel(&mut self) -> PolkitCommand {
        if !self.active {
            return PolkitCommand::None;
        }
        self.close();
        PolkitCommand::Cancel
    }

    /// Called when PAM/polkit rejects the submitted response and requests retry.
    pub fn on_auth_failed(&mut self) {
        zeroize_string(&mut self.input);
        self.awaiting_auth = false;
        self.interaction_available = true;
        self.failed = true;
        self.should_refocus = true;
    }

    /// Closes the prompt once authentication succeeds or is cancelled by the daemon.
    pub fn close(&mut self) {
        zeroize_string(&mut self.input);
        self.active = false;
        self.interaction_available = false;
        self.awaiting_auth = false;
        self.failed = false;
        self.should_refocus = false;
        self.request = None;
    }

    pub fn take_refocus(&mut self) -> bool {
        std::mem::replace(&mut self.should_refocus, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_message_and_prompt() {
        assert_eq!(
            clean_message("Authentication is required to run GParted."),
            "Authentication is required to run GParted"
        );
        assert_eq!(clean_prompt("Password:", false), "Password");
        assert_eq!(clean_prompt("", false), "Password");
        assert_eq!(clean_prompt("", true), "Input");
    }

    #[test]
    fn submit_zeroizes_and_failure_refocuses() {
        let mut st = PolkitState::new();
        st.start_request(PolkitRequest {
            action_id: "org.freedesktop.policykit.exec".to_string(),
            message: "Authentication required.".to_string(),
            prompt: "Password:".to_string(),
            response_visible: false,
        });
        assert!(st.take_refocus());
        for c in "secret".chars() {
            st.push_char(c);
        }
        assert_eq!(st.display_input(), "••••••");
        assert_eq!(st.submit(), PolkitCommand::Submit("secret".to_string()));
        assert_eq!(st.input_len(), 0);
        assert!(st.awaiting_auth);
        assert!(!st.interaction_available);

        st.on_auth_failed();
        assert!(st.failed);
        assert!(st.interaction_available);
        assert!(st.take_refocus());

        assert_eq!(st.cancel(), PolkitCommand::Cancel);
        assert!(!st.active);
    }
}
