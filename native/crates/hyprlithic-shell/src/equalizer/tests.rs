use super::*;

#[test]
fn band_clamping_and_reset() {
    let mut eq = EqualizerState::default();
    let act = eq.set_band_gain(0, 99.0);
    assert_eq!(
        act,
        Some(EqualizerAction::SetBandGain {
            index: 0,
            freq_hz: 31,
            gain_db: MAX_GAIN_DB,
        })
    );
    eq.set_band_gain(9, -40.0);
    assert_eq!(eq.gains_db[9], MIN_GAIN_DB);
    assert_eq!(eq.active_preset, "Custom");
    assert_eq!(eq.set_band_gain(99, 0.0), None);

    assert_eq!(eq.reset(), EqualizerAction::ResetFlat);
    assert_eq!(eq.gains_db, [0.0; BAND_COUNT]);
    assert_eq!(eq.active_preset, "Flat");
}

#[test]
fn presets_dropdown_custom_save_delete_and_bypass() {
    let mut eq = EqualizerState::default();
    eq.toggle_dropdown();
    assert!(eq.dropdown_open);

    let act = eq.select_preset("Bass Boost");
    assert!(matches!(act, Some(EqualizerAction::LoadPreset { .. })));
    assert!(!eq.dropdown_open);
    assert_eq!(eq.gains_db[0], 6.0);

    assert!(eq.save_custom_preset("My EQ").is_some());
    assert!(eq.delete_custom_preset("Flat").is_none()); // built-ins protected
    assert!(eq.delete_custom_preset("My EQ").is_some());

    assert_eq!(eq.toggle_bypass(), EqualizerAction::SetBypass { bypassed: true });
    let bypassed_curve = eq.curve_samples(4);
    assert!(bypassed_curve.iter().all(|&(_, y)| (y - 0.5).abs() < 1e-4));
}
