use super::*;

#[test]
fn sticky_shift_caps_and_auto_release() {
    let mut osk = OskState::default();
    assert!(osk.toggle());
    let shift = OskKeyDef::modifier("Shift", KeyShape::Shift, KEY_LEFTSHIFT);
    let key_a = OskKeyDef::normal("a", "A", 30);

    // Off -> Shift (one-shot)
    osk.press_key(&shift);
    assert_eq!(osk.shift_mode, ShiftMode::Shift);
    assert_eq!(key_a.display_label(osk.shift_mode), "A");

    // Press + release 'a' clears one-shot shift
    let press = osk.press_key(&key_a);
    assert_eq!(
        press,
        vec![OskAction::RunArgv {
            argv: vec!["ydotool", "key", "30:1"]
                .into_iter()
                .map(String::from)
                .collect()
        }]
    );
    let rel = osk.release_key(&key_a);
    assert_eq!(rel.len(), 2);
    assert_eq!(osk.shift_mode, ShiftMode::Off);

    // Double shift -> CapsLock, persists after 'a'
    osk.press_key(&shift);
    osk.press_key(&shift);
    assert_eq!(osk.shift_mode, ShiftMode::CapsLock);
    osk.press_key(&key_a);
    osk.release_key(&key_a);
    assert_eq!(osk.shift_mode, ShiftMode::CapsLock);
}

#[test]
fn layer_switching_and_repeat_feedback() {
    let mut osk = OskState::default();
    let sym = OskKeyDef::layer_switch("?123", OskLayer::Symbols);
    assert_eq!(
        osk.press_key(&sym),
        vec![OskAction::LayerChanged {
            layer: OskLayer::Symbols
        }]
    );
    assert_eq!(osk.layout().rows.len(), 3);

    osk.set_layer(OskLayer::Numbers);
    assert_eq!(osk.layout().rows.len(), 4);

    let key_q = OskKeyDef::normal("q", "Q", 16);
    osk.set_layer(OskLayer::Qwerty);
    osk.press_key(&key_q);
    assert_eq!(osk.repeat_count, 1);
    assert!(osk.repeat_tick().is_some());
    assert_eq!(osk.repeat_count, 2);
    osk.release_key(&key_q);
    assert_eq!(osk.repeat_count, 0);
}

#[test]
fn modifiers_and_release_all() {
    let mut osk = OskState::default();
    osk.press_key(&OskKeyDef::modifier("Ctrl", KeyShape::Control, KEY_LEFTCTRL));
    osk.press_key(&OskKeyDef::modifier("Alt", KeyShape::Normal, KEY_LEFTALT));
    osk.press_key(&OskKeyDef::modifier("Super", KeyShape::Normal, KEY_LEFTMETA));
    assert!(osk.ctrl_active && osk.alt_active && osk.super_active);

    let released = osk.release_all_modifiers();
    assert_eq!(released.len(), 3);
    assert!(!osk.ctrl_active && !osk.alt_active && !osk.super_active);
    assert_eq!(ydotool_tap_argv(57), vec!["ydotool", "key", "57:1", "57:0"]);
}
