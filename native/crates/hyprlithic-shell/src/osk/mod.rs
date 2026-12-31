//! `quickshell:osk` — On-Screen Keyboard state machine & `ydotool` argv builder.
//!
//! Mirrors `modules/ii/onScreenKeyboard/{OnScreenKeyboard,OskContent,OskKey}.qml`
//! and `layouts.js`:
//! - `oskToggle` shortcut/IPC entrypoint.
//! - Full US QWERTY (exact evdev keycodes) + Symbols + Numbers layers.
//! - Sticky modifiers: Shift (off / one-shot / caps lock), Ctrl, Alt, Super.
//! - Key press & repeat feedback state.
//! - Shell-free `ydotool key <code>:1` / `<code>:0` argv builders.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:osk";
pub const BASE_KEY_WIDTH: f32 = 45.0;
pub const BASE_KEY_HEIGHT: f32 = 45.0;
pub const KEY_SPACING: f32 = 5.0;

pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_RIGHTSHIFT: u16 = 54;
pub const KEY_LEFTCTRL: u16 = 29;
pub const KEY_RIGHTCTRL: u16 = 97;
pub const KEY_LEFTALT: u16 = 56;
pub const KEY_RIGHTALT: u16 = 100;
pub const KEY_LEFTMETA: u16 = 125;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OskLayer {
    Qwerty,
    Symbols,
    Numbers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Normal,
    Modifier,
    Spacer,
    LayerSwitch(OskLayer),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyShape {
    Normal,
    Fn,
    Tab,
    Caps,
    Shift,
    Control,
    Space,
    Expand,
    Empty,
}

impl KeyShape {
    pub fn width_multiplier(self) -> f32 {
        match self {
            Self::Normal | Self::Fn | Self::Empty | Self::Space | Self::Expand => 1.0,
            Self::Tab => 1.6,
            Self::Caps => 1.9,
            Self::Shift => 2.5,
            Self::Control => 1.3,
        }
    }

    pub fn height_multiplier(self) -> f32 {
        match self {
            Self::Fn => 0.7,
            _ => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftMode {
    Off = 0,
    Shift = 1,
    CapsLock = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OskKeyDef {
    pub kind: KeyKind,
    pub shape: KeyShape,
    pub label: &'static str,
    pub label_shift: Option<&'static str>,
    pub keycode: u16,
}

impl OskKeyDef {
    pub const fn normal(label: &'static str, label_shift: &'static str, keycode: u16) -> Self {
        Self {
            kind: KeyKind::Normal,
            shape: KeyShape::Normal,
            label,
            label_shift: Some(label_shift),
            keycode,
        }
    }

    pub const fn special(label: &'static str, shape: KeyShape, keycode: u16) -> Self {
        Self {
            kind: KeyKind::Normal,
            shape,
            label,
            label_shift: None,
            keycode,
        }
    }

    pub const fn modifier(label: &'static str, shape: KeyShape, keycode: u16) -> Self {
        Self {
            kind: KeyKind::Modifier,
            shape,
            label,
            label_shift: None,
            keycode,
        }
    }

    pub const fn spacer() -> Self {
        Self {
            kind: KeyKind::Spacer,
            shape: KeyShape::Empty,
            label: "",
            label_shift: None,
            keycode: 0,
        }
    }

    pub const fn layer_switch(label: &'static str, target: OskLayer) -> Self {
        Self {
            kind: KeyKind::LayerSwitch(target),
            shape: KeyShape::Control,
            label,
            label_shift: None,
            keycode: 0,
        }
    }

    pub fn display_label(&self, shift: ShiftMode) -> &'static str {
        match shift {
            ShiftMode::Off => self.label,
            ShiftMode::Shift => self.label_shift.unwrap_or(self.label),
            ShiftMode::CapsLock => {
                if self.keycode == KEY_LEFTSHIFT || self.keycode == KEY_RIGHTSHIFT {
                    "Caps"
                } else {
                    self.label_shift.unwrap_or(self.label)
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OskKeyDraw {
    pub label: &'static str,
    pub keycode: u16,
    pub kind: KeyKind,
    pub width: f32,
    pub height: f32,
    pub active: bool,
    pub pressed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OskLayout {
    pub open: bool,
    pub layer: OskLayer,
    pub shift_mode: ShiftMode,
    pub ctrl_active: bool,
    pub alt_active: bool,
    pub super_active: bool,
    pub rows: Vec<Vec<OskKeyDraw>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OskAction {
    RunArgv { argv: Vec<String> },
    LayerChanged { layer: OskLayer },
    Dismiss,
}

/// Shell-free `ydotool key` argv builder for press (`true`) or release (`false`).
pub fn ydotool_key_argv(keycode: u16, pressed: bool) -> Vec<String> {
    let state = if pressed { 1 } else { 0 };
    vec![
        "ydotool".to_string(),
        "key".to_string(),
        format!("{keycode}:{state}"),
    ]
}

/// Shell-free `ydotool key` argv builder for a full press+release tap.
pub fn ydotool_tap_argv(keycode: u16) -> Vec<String> {
    vec![
        "ydotool".to_string(),
        "key".to_string(),
        format!("{keycode}:1"),
        format!("{keycode}:0"),
    ]
}

pub fn qwerty_rows() -> Vec<Vec<OskKeyDef>> {
    vec![
        vec![
            OskKeyDef::special("Esc", KeyShape::Fn, 1),
            OskKeyDef::special("F1", KeyShape::Fn, 59),
            OskKeyDef::special("F2", KeyShape::Fn, 60),
            OskKeyDef::special("F3", KeyShape::Fn, 61),
            OskKeyDef::special("F4", KeyShape::Fn, 62),
            OskKeyDef::special("F5", KeyShape::Fn, 63),
            OskKeyDef::special("F6", KeyShape::Fn, 64),
            OskKeyDef::special("F7", KeyShape::Fn, 65),
            OskKeyDef::special("F8", KeyShape::Fn, 66),
            OskKeyDef::special("F9", KeyShape::Fn, 67),
            OskKeyDef::special("F10", KeyShape::Fn, 68),
            OskKeyDef::special("F11", KeyShape::Fn, 87),
            OskKeyDef::special("F12", KeyShape::Fn, 88),
            OskKeyDef::special("PrtSc", KeyShape::Fn, 99),
            OskKeyDef::special("Del", KeyShape::Fn, 111),
        ],
        vec![
            OskKeyDef::normal("`", "~", 41),
            OskKeyDef::normal("1", "!", 2),
            OskKeyDef::normal("2", "@", 3),
            OskKeyDef::normal("3", "#", 4),
            OskKeyDef::normal("4", "$", 5),
            OskKeyDef::normal("5", "%", 6),
            OskKeyDef::normal("6", "^", 7),
            OskKeyDef::normal("7", "&", 8),
            OskKeyDef::normal("8", "*", 9),
            OskKeyDef::normal("9", "(", 10),
            OskKeyDef::normal("0", ")", 11),
            OskKeyDef::normal("-", "_", 12),
            OskKeyDef::normal("=", "+", 13),
            OskKeyDef::special("Backspace", KeyShape::Expand, 14),
        ],
        vec![
            OskKeyDef::special("Tab", KeyShape::Tab, 15),
            OskKeyDef::normal("q", "Q", 16),
            OskKeyDef::normal("w", "W", 17),
            OskKeyDef::normal("e", "E", 18),
            OskKeyDef::normal("r", "R", 19),
            OskKeyDef::normal("t", "T", 20),
            OskKeyDef::normal("y", "Y", 21),
            OskKeyDef::normal("u", "U", 22),
            OskKeyDef::normal("i", "I", 23),
            OskKeyDef::normal("o", "O", 24),
            OskKeyDef::normal("p", "P", 25),
            OskKeyDef::normal("[", "{", 26),
            OskKeyDef::normal("]", "}", 27),
            OskKeyDef::normal("\\", "|", 43),
        ],
        vec![
            OskKeyDef::spacer(),
            OskKeyDef::normal("a", "A", 30),
            OskKeyDef::normal("s", "S", 31),
            OskKeyDef::normal("d", "D", 32),
            OskKeyDef::normal("f", "F", 33),
            OskKeyDef::normal("g", "G", 34),
            OskKeyDef::normal("h", "H", 35),
            OskKeyDef::normal("j", "J", 36),
            OskKeyDef::normal("k", "K", 37),
            OskKeyDef::normal("l", "L", 38),
            OskKeyDef::normal(";", ":", 39),
            OskKeyDef::normal("'", "\"", 40),
            OskKeyDef::special("Enter", KeyShape::Expand, 28),
        ],
        vec![
            OskKeyDef::modifier("Shift", KeyShape::Shift, KEY_LEFTSHIFT),
            OskKeyDef::normal("z", "Z", 44),
            OskKeyDef::normal("x", "X", 45),
            OskKeyDef::normal("c", "C", 46),
            OskKeyDef::normal("v", "V", 47),
            OskKeyDef::normal("b", "B", 48),
            OskKeyDef::normal("n", "N", 49),
            OskKeyDef::normal("m", "M", 50),
            OskKeyDef::normal(",", "<", 51),
            OskKeyDef::normal(".", ">", 52),
            OskKeyDef::normal("/", "?", 53),
            OskKeyDef::modifier("Shift", KeyShape::Expand, KEY_RIGHTSHIFT),
        ],
        vec![
            OskKeyDef::modifier("Ctrl", KeyShape::Control, KEY_LEFTCTRL),
            OskKeyDef::modifier("Super", KeyShape::Normal, KEY_LEFTMETA),
            OskKeyDef::modifier("Alt", KeyShape::Normal, KEY_LEFTALT),
            OskKeyDef::layer_switch("?123", OskLayer::Symbols),
            OskKeyDef::special("Space", KeyShape::Space, 57),
            OskKeyDef::layer_switch("123", OskLayer::Numbers),
            OskKeyDef::modifier("Alt", KeyShape::Normal, KEY_RIGHTALT),
            OskKeyDef::modifier("Ctrl", KeyShape::Control, KEY_RIGHTCTRL),
        ],
    ]
}

pub fn symbols_rows() -> Vec<Vec<OskKeyDef>> {
    vec![
        vec![
            OskKeyDef::special("!", KeyShape::Normal, 2),
            OskKeyDef::special("@", KeyShape::Normal, 3),
            OskKeyDef::special("#", KeyShape::Normal, 4),
            OskKeyDef::special("$", KeyShape::Normal, 5),
            OskKeyDef::special("%", KeyShape::Normal, 6),
            OskKeyDef::special("^", KeyShape::Normal, 7),
            OskKeyDef::special("&", KeyShape::Normal, 8),
            OskKeyDef::special("*", KeyShape::Normal, 9),
            OskKeyDef::special("(", KeyShape::Normal, 10),
            OskKeyDef::special(")", KeyShape::Normal, 11),
        ],
        vec![
            OskKeyDef::special("~", KeyShape::Normal, 41),
            OskKeyDef::special("_", KeyShape::Normal, 12),
            OskKeyDef::special("+", KeyShape::Normal, 13),
            OskKeyDef::special("{", KeyShape::Normal, 26),
            OskKeyDef::special("}", KeyShape::Normal, 27),
            OskKeyDef::special("|", KeyShape::Normal, 43),
            OskKeyDef::special(":", KeyShape::Normal, 39),
            OskKeyDef::special("\"", KeyShape::Normal, 40),
            OskKeyDef::special("<", KeyShape::Normal, 51),
            OskKeyDef::special(">", KeyShape::Normal, 52),
        ],
        vec![
            OskKeyDef::layer_switch("ABC", OskLayer::Qwerty),
            OskKeyDef::layer_switch("123", OskLayer::Numbers),
            OskKeyDef::special("Space", KeyShape::Space, 57),
            OskKeyDef::special("Backspace", KeyShape::Expand, 14),
            OskKeyDef::special("Enter", KeyShape::Expand, 28),
        ],
    ]
}

pub fn numbers_rows() -> Vec<Vec<OskKeyDef>> {
    vec![
        vec![
            OskKeyDef::special("7", KeyShape::Normal, 8),
            OskKeyDef::special("8", KeyShape::Normal, 9),
            OskKeyDef::special("9", KeyShape::Normal, 10),
            OskKeyDef::special("-", KeyShape::Normal, 12),
        ],
        vec![
            OskKeyDef::special("4", KeyShape::Normal, 5),
            OskKeyDef::special("5", KeyShape::Normal, 6),
            OskKeyDef::special("6", KeyShape::Normal, 7),
            OskKeyDef::special("=", KeyShape::Normal, 13),
        ],
        vec![
            OskKeyDef::special("1", KeyShape::Normal, 2),
            OskKeyDef::special("2", KeyShape::Normal, 3),
            OskKeyDef::special("3", KeyShape::Normal, 4),
            OskKeyDef::special("Backspace", KeyShape::Expand, 14),
        ],
        vec![
            OskKeyDef::layer_switch("ABC", OskLayer::Qwerty),
            OskKeyDef::special("0", KeyShape::Normal, 11),
            OskKeyDef::special(".", KeyShape::Normal, 52),
            OskKeyDef::special("Enter", KeyShape::Expand, 28),
        ],
    ]
}

#[derive(Debug, Clone)]
pub struct OskState {
    pub open: bool,
    pub layer: OskLayer,
    pub shift_mode: ShiftMode,
    pub ctrl_active: bool,
    pub alt_active: bool,
    pub super_active: bool,
    pub pressed_keycode: Option<u16>,
    pub repeat_count: u32,
}

impl Default for OskState {
    fn default() -> Self {
        Self {
            open: false,
            layer: OskLayer::Qwerty,
            shift_mode: ShiftMode::Off,
            ctrl_active: false,
            alt_active: false,
            super_active: false,
            pressed_keycode: None,
            repeat_count: 0,
        }
    }
}

impl OskState {
    /// Global shortcut / IPC `oskToggle`.
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        if !self.open {
            self.pressed_keycode = None;
            self.repeat_count = 0;
        }
        self.open
    }

    pub fn set_layer(&mut self, layer: OskLayer) -> OskAction {
        self.layer = layer;
        OskAction::LayerChanged { layer }
    }

    pub fn press_key(&mut self, key: &OskKeyDef) -> Vec<OskAction> {
        match key.kind {
            KeyKind::Spacer => Vec::new(),
            KeyKind::LayerSwitch(target) => vec![self.set_layer(target)],
            KeyKind::Modifier => self.toggle_modifier(key.keycode),
            KeyKind::Normal => {
                self.pressed_keycode = Some(key.keycode);
                self.repeat_count = 1;
                vec![OskAction::RunArgv {
                    argv: ydotool_key_argv(key.keycode, true),
                }]
            }
        }
    }

    pub fn repeat_tick(&mut self) -> Option<OskAction> {
        let kc = self.pressed_keycode?;
        self.repeat_count = self.repeat_count.saturating_add(1);
        Some(OskAction::RunArgv {
            argv: ydotool_key_argv(kc, true),
        })
    }

    pub fn release_key(&mut self, key: &OskKeyDef) -> Vec<OskAction> {
        if key.kind != KeyKind::Normal {
            return Vec::new();
        }
        self.pressed_keycode = None;
        self.repeat_count = 0;
        let mut actions = vec![OskAction::RunArgv {
            argv: ydotool_key_argv(key.keycode, false),
        }];
        if self.shift_mode == ShiftMode::Shift {
            self.shift_mode = ShiftMode::Off;
            actions.push(OskAction::RunArgv {
                argv: ydotool_key_argv(KEY_LEFTSHIFT, false),
            });
        }
        actions
    }

    fn toggle_modifier(&mut self, keycode: u16) -> Vec<OskAction> {
        match keycode {
            KEY_LEFTSHIFT | KEY_RIGHTSHIFT => {
                self.shift_mode = match self.shift_mode {
                    ShiftMode::Off => ShiftMode::Shift,
                    ShiftMode::Shift => ShiftMode::CapsLock,
                    ShiftMode::CapsLock => ShiftMode::Off,
                };
                let down = self.shift_mode != ShiftMode::Off;
                vec![OskAction::RunArgv {
                    argv: ydotool_key_argv(keycode, down),
                }]
            }
            KEY_LEFTCTRL | KEY_RIGHTCTRL => {
                self.ctrl_active = !self.ctrl_active;
                vec![OskAction::RunArgv {
                    argv: ydotool_key_argv(keycode, self.ctrl_active),
                }]
            }
            KEY_LEFTALT | KEY_RIGHTALT => {
                self.alt_active = !self.alt_active;
                vec![OskAction::RunArgv {
                    argv: ydotool_key_argv(keycode, self.alt_active),
                }]
            }
            KEY_LEFTMETA => {
                self.super_active = !self.super_active;
                vec![OskAction::RunArgv {
                    argv: ydotool_key_argv(keycode, self.super_active),
                }]
            }
            _ => Vec::new(),
        }
    }

    pub fn release_all_modifiers(&mut self) -> Vec<OskAction> {
        let mut actions = Vec::new();
        if self.shift_mode != ShiftMode::Off {
            self.shift_mode = ShiftMode::Off;
            actions.push(OskAction::RunArgv {
                argv: ydotool_key_argv(KEY_LEFTSHIFT, false),
            });
        }
        if self.ctrl_active {
            self.ctrl_active = false;
            actions.push(OskAction::RunArgv {
                argv: ydotool_key_argv(KEY_LEFTCTRL, false),
            });
        }
        if self.alt_active {
            self.alt_active = false;
            actions.push(OskAction::RunArgv {
                argv: ydotool_key_argv(KEY_LEFTALT, false),
            });
        }
        if self.super_active {
            self.super_active = false;
            actions.push(OskAction::RunArgv {
                argv: ydotool_key_argv(KEY_LEFTMETA, false),
            });
        }
        actions
    }

    pub fn is_modifier_active(&self, keycode: u16) -> bool {
        match keycode {
            KEY_LEFTSHIFT | KEY_RIGHTSHIFT => self.shift_mode != ShiftMode::Off,
            KEY_LEFTCTRL | KEY_RIGHTCTRL => self.ctrl_active,
            KEY_LEFTALT | KEY_RIGHTALT => self.alt_active,
            KEY_LEFTMETA => self.super_active,
            _ => false,
        }
    }

    pub fn active_rows(&self) -> Vec<Vec<OskKeyDef>> {
        match self.layer {
            OskLayer::Qwerty => qwerty_rows(),
            OskLayer::Symbols => symbols_rows(),
            OskLayer::Numbers => numbers_rows(),
        }
    }

    pub fn layout(&self) -> OskLayout {
        let rows = self
            .active_rows()
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|k| OskKeyDraw {
                        label: k.display_label(self.shift_mode),
                        keycode: k.keycode,
                        kind: k.kind,
                        width: BASE_KEY_WIDTH * k.shape.width_multiplier(),
                        height: BASE_KEY_HEIGHT * k.shape.height_multiplier(),
                        active: self.is_modifier_active(k.keycode),
                        pressed: self.pressed_keycode == Some(k.keycode) && k.keycode != 0,
                    })
                    .collect()
            })
            .collect();
        OskLayout {
            open: self.open,
            layer: self.layer,
            shift_mode: self.shift_mode,
            ctrl_active: self.ctrl_active,
            alt_active: self.alt_active,
            super_active: self.super_active,
            rows,
        }
    }
}
