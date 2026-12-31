use crate::util::{ZeroizingString, command_exists, run_cmd_timeout, volatile_zero};
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::time::Duration;

const PRIMARY_LIBPAM_PATH: &str = "/lib/x86_64-linux-gnu/libpam.so.0";
const FALLBACK_LIBPAM_NAME: &str = "libpam.so.0";

const PAM_SUCCESS: c_int = 0;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;

#[repr(C)]
struct PamHandle {
    _opaque: [u8; 0],
}

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type PamConvFn = unsafe extern "C" fn(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata_ptr: *mut c_void,
) -> c_int;

#[repr(C)]
struct PamConv {
    conv: Option<PamConvFn>,
    appdata_ptr: *mut c_void,
}

type FnPamStart = unsafe extern "C" fn(
    service_name: *const c_char,
    user: *const c_char,
    pam_conversation: *const PamConv,
    pamh: *mut *mut PamHandle,
) -> c_int;
type FnPamEnd = unsafe extern "C" fn(pamh: *mut PamHandle, pam_status: c_int) -> c_int;
type FnPamAuthenticate = unsafe extern "C" fn(pamh: *mut PamHandle, flags: c_int) -> c_int;
type FnPamAcctMgmt = unsafe extern "C" fn(pamh: *mut PamHandle, flags: c_int) -> c_int;
type FnPamStrerror = unsafe extern "C" fn(pamh: *mut PamHandle, errnum: c_int) -> *const c_char;

struct PamLibrary {
    handle: *mut c_void,
    pam_start: FnPamStart,
    pam_end: FnPamEnd,
    pam_authenticate: FnPamAuthenticate,
    pam_acct_mgmt: FnPamAcctMgmt,
    pam_strerror: FnPamStrerror,
}

impl PamLibrary {
    fn load() -> Result<Self, String> {
        let mut handle = dlopen_lib(PRIMARY_LIBPAM_PATH);
        if handle.is_null() {
            handle = dlopen_lib(FALLBACK_LIBPAM_NAME);
        }
        if handle.is_null() {
            let err = last_dlerror().unwrap_or_else(|| "unknown dlopen error".to_string());
            return Err(format!("failed to load libpam.so.0: {err}"));
        }

        // SAFETY: symbol names are null-terminated static C strings and signatures match Linux-PAM ABI.
        unsafe {
            let pam_start_ptr = load_sym(handle, c"pam_start")?;
            let pam_end_ptr = load_sym(handle, c"pam_end")?;
            let pam_auth_ptr = load_sym(handle, c"pam_authenticate")?;
            let pam_acct_ptr = load_sym(handle, c"pam_acct_mgmt")?;
            let pam_err_ptr = load_sym(handle, c"pam_strerror")?;
            Ok(Self {
                handle,
                pam_start: std::mem::transmute::<*mut c_void, FnPamStart>(pam_start_ptr),
                pam_end: std::mem::transmute::<*mut c_void, FnPamEnd>(pam_end_ptr),
                pam_authenticate: std::mem::transmute::<*mut c_void, FnPamAuthenticate>(pam_auth_ptr),
                pam_acct_mgmt: std::mem::transmute::<*mut c_void, FnPamAcctMgmt>(pam_acct_ptr),
                pam_strerror: std::mem::transmute::<*mut c_void, FnPamStrerror>(pam_err_ptr),
            })
        }
    }

    fn strerror(&self, pamh: *mut PamHandle, code: c_int) -> String {
        unsafe {
            let ptr = (self.pam_strerror)(pamh, code);
            if ptr.is_null() {
                format!("PAM error {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }
}

impl Drop for PamLibrary {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                libc::dlclose(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

fn dlopen_lib(path: &str) -> *mut c_void {
    let Ok(cpath) = CString::new(path) else {
        return ptr::null_mut();
    };
    unsafe { libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }
}

fn last_dlerror() -> Option<String> {
    unsafe {
        let p = libc::dlerror();
        (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

unsafe fn load_sym(handle: *mut c_void, name: &CStr) -> Result<*mut c_void, String> {
    let sym = unsafe { libc::dlsym(handle, name.as_ptr()) };
    if sym.is_null() {
        let err = last_dlerror().unwrap_or_else(|| "missing symbol".to_string());
        Err(format!("dlsym({name:?}) failed: {err}"))
    } else {
        Ok(sym)
    }
}

struct ConvState {
    secret: Vec<u8>,
    used: bool,
    messages: Vec<String>,
}

impl ConvState {
    fn wipe(&mut self) {
        volatile_zero(&mut self.secret);
        self.secret.clear();
    }
}

impl Drop for ConvState {
    fn drop(&mut self) {
        self.wipe();
    }
}

unsafe extern "C" fn pam_conversation(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata_ptr: *mut c_void,
) -> c_int {
    if num_msg <= 0 || msg.is_null() || resp.is_null() || appdata_ptr.is_null() {
        return PAM_CONV_ERR;
    }
    let state = unsafe { &mut *(appdata_ptr as *mut ConvState) };
    let count = num_msg as usize;
    // Linux-PAM owns and calls free() on the allocated PamResponse array and resp strings.
    let replies = unsafe { libc::calloc(count, std::mem::size_of::<PamResponse>()) as *mut PamResponse };
    if replies.is_null() {
        return PAM_BUF_ERR;
    }

    for i in 0..count {
        let m_ptr = unsafe { *msg.add(i) };
        if m_ptr.is_null() {
            unsafe { free_responses(replies, count) };
            return PAM_CONV_ERR;
        }
        let m = unsafe { &*m_ptr };
        match m.msg_style {
            PAM_PROMPT_ECHO_OFF | PAM_PROMPT_ECHO_ON => {
                if state.used {
                    unsafe { free_responses(replies, count) };
                    return PAM_CONV_ERR;
                }
                let len = state.secret.len();
                let buf = unsafe { libc::malloc(len + 1) as *mut u8 };
                if buf.is_null() {
                    unsafe { free_responses(replies, count) };
                    return PAM_BUF_ERR;
                }
                unsafe {
                    if len > 0 {
                        ptr::copy_nonoverlapping(state.secret.as_ptr(), buf, len);
                    }
                    *buf.add(len) = 0;
                    (*replies.add(i)).resp = buf as *mut c_char;
                    (*replies.add(i)).resp_retcode = 0;
                }
                state.used = true;
            }
            PAM_ERROR_MSG | PAM_TEXT_INFO => {
                if !m.msg.is_null() {
                    let txt = unsafe { CStr::from_ptr(m.msg) }.to_string_lossy().into_owned();
                    state.messages.push(txt);
                }
            }
            _ => {
                unsafe { free_responses(replies, count) };
                return PAM_CONV_ERR;
            }
        }
    }

    unsafe { *resp = replies };
    PAM_SUCCESS
}

unsafe fn free_responses(replies: *mut PamResponse, count: usize) {
    for i in 0..count {
        let r = unsafe { (*replies.add(i)).resp };
        if !r.is_null() {
            let mut len = 0usize;
            unsafe {
                while *r.add(len) != 0 {
                    ptr::write_volatile(r.add(len), 0);
                    len += 1;
                }
                libc::free(r as *mut c_void);
            }
        }
    }
    unsafe { libc::free(replies as *mut c_void) };
}

/// Outcome of a PAM lock-screen authentication attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PamAuthResult {
    Success,
    AuthFailed(String),
    AccountError(String),
    Unavailable(String),
}

/// Picks the best available PAM service (`hyprlock` if installed, else `login`).
pub fn default_pam_service() -> &'static str {
    if Path::new("/etc/pam.d/hyprlock").is_file() {
        "hyprlock"
    } else {
        "login"
    }
}

/// Safe runtime `dlopen` PAM authenticator that zeroizes password buffers immediately.
pub struct PamAuthenticator;

impl PamAuthenticator {
    /// Checks whether `libpam.so.0` can be loaded dynamically on this host.
    pub fn is_library_available() -> bool {
        PamLibrary::load().is_ok()
    }

    /// Authenticates `username` against `service`, immediately wiping `password` afterwards.
    pub fn authenticate(
        service: &str,
        username: &str,
        mut password: ZeroizingString,
    ) -> PamAuthResult {
        if !is_valid_username(username) {
            password.zeroize();
            return PamAuthResult::AuthFailed("invalid username".to_string());
        }
        let Ok(c_service) = CString::new(service) else {
            password.zeroize();
            return PamAuthResult::Unavailable("invalid PAM service name".to_string());
        };
        let Ok(c_user) = CString::new(username) else {
            password.zeroize();
            return PamAuthResult::AuthFailed("invalid username".to_string());
        };

        let lib = match PamLibrary::load() {
            Ok(l) => l,
            Err(e) => {
                password.zeroize();
                return PamAuthResult::Unavailable(e);
            }
        };

        let mut conv_state = ConvState {
            secret: password.as_bytes().to_vec(),
            used: false,
            messages: Vec::new(),
        };
        // Wipe caller's buffer before entering PAM C code.
        password.zeroize();

        let conv = PamConv {
            conv: Some(pam_conversation),
            appdata_ptr: (&mut conv_state as *mut ConvState).cast::<c_void>(),
        };

        let mut pamh: *mut PamHandle = ptr::null_mut();
        let start_rc = unsafe { (lib.pam_start)(c_service.as_ptr(), c_user.as_ptr(), &conv, &mut pamh) };
        if start_rc != PAM_SUCCESS || pamh.is_null() {
            conv_state.wipe();
            return PamAuthResult::Unavailable(format!("pam_start failed (code {start_rc})"));
        }

        let auth_rc = unsafe { (lib.pam_authenticate)(pamh, 0) };
        // Immediately wipe secret copy after pam_authenticate returns.
        conv_state.wipe();

        let result = if auth_rc != PAM_SUCCESS {
            PamAuthResult::AuthFailed(lib.strerror(pamh, auth_rc))
        } else {
            let acct_rc = unsafe { (lib.pam_acct_mgmt)(pamh, 0) };
            if acct_rc == PAM_SUCCESS {
                PamAuthResult::Success
            } else {
                PamAuthResult::AccountError(lib.strerror(pamh, acct_rc))
            }
        };

        let end_rc = if auth_rc == PAM_SUCCESS { PAM_SUCCESS } else { auth_rc };
        unsafe {
            (lib.pam_end)(pamh, end_rc);
        }
        result
    }
}

/// Validates POSIX username syntax and rejects leading `-` (prevents CLI flag injection).
pub fn is_valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.len() <= 64
        && !username.starts_with('-')
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Fingerprint reader availability & enrollment summary (`fprintd-list`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FprintdStatus {
    pub available: bool,
    pub enrolled: bool,
    pub fingers: Vec<String>,
    pub summary: String,
}

/// Parses `fprintd-list <user>` stdout.
pub fn parse_fprintd_list(stdout: &str, username: &str) -> FprintdStatus {
    let header = format!("Fingerprints for user {username}");
    let has_header = stdout.contains(&header) || stdout.contains("Fingerprints for user ");
    let mut fingers = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("- #")
            && let Some((_, name)) = rest.split_once(':')
        {
            let finger = name.trim();
            if !finger.is_empty() {
                fingers.push(finger.to_string());
            }
        }
    }
    let enrolled = has_header && !fingers.is_empty();
    let summary = if enrolled {
        format!("{} fingerprint(s) enrolled", fingers.len())
    } else if has_header {
        "no fingerprints enrolled".to_string()
    } else {
        "fprintd unavailable or no reader".to_string()
    };
    FprintdStatus {
        available: true,
        enrolled,
        fingers,
        summary,
    }
}

/// Probes `fprintd-list <username>` with a bounded 4s timeout.
pub fn probe_fprintd(username: &str) -> FprintdStatus {
    if !is_valid_username(username) {
        return FprintdStatus {
            available: false,
            enrolled: false,
            fingers: Vec::new(),
            summary: "invalid username".to_string(),
        };
    }
    if !command_exists("fprintd-list") {
        return FprintdStatus {
            available: false,
            enrolled: false,
            fingers: Vec::new(),
            summary: "fprintd-list not installed".to_string(),
        };
    }
    match run_cmd_timeout("fprintd-list", &[username], None, Duration::from_secs(4)) {
        Ok(out) if !out.timed_out && out.success => parse_fprintd_list(&out.stdout, username),
        Ok(out) if out.timed_out => FprintdStatus {
            available: false,
            enrolled: false,
            fingers: Vec::new(),
            summary: "fprintd-list timed out".to_string(),
        },
        Ok(out) => FprintdStatus {
            available: false,
            enrolled: false,
            fingers: Vec::new(),
            summary: out.stderr.trim().to_string(),
        },
        Err(e) => FprintdStatus {
            available: false,
            enrolled: false,
            fingers: Vec::new(),
            summary: e,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dlopen_loads_libpam_and_validates_symbols() {
        assert!(PamAuthenticator::is_library_available());
    }

    #[test]
    fn fprintd_parser_extracts_enrolled_fingers() {
        let sample = "\
found 1 devices
Device at /net/reactivated/Fprint/Device/0
Using device /net/reactivated/Fprint/Device/0
Fingerprints for user fsociety on ElanTech Embedded Fingerprint Sensor (press):
 - #0: right-index-finger
 - #1: left-index-finger
";
        let st = parse_fprintd_list(sample, "fsociety");
        assert!(st.available);
        assert!(st.enrolled);
        assert_eq!(st.fingers, vec!["right-index-finger", "left-index-finger"]);
    }

    #[test]
    fn username_validation_blocks_flag_injection() {
        assert!(is_valid_username("fsociety"));
        assert!(!is_valid_username("--help"));
        assert!(!is_valid_username(""));
        assert!(!is_valid_username("bad user"));
    }
}
