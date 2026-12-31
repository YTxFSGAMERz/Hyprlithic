//! Adapter syncing `OsdState` with `hyprlithic_services::{audio,brightness,hyprsunset}`
//! and `hyprlithic_config::OsdConfig`.

use super::OsdState;
use hyprlithic_services::audio::{AudioProtection, AudioSnapshot};
use hyprlithic_services::brightness::BrightnessMonitor;
use hyprlithic_services::hyprsunset::HyprsunsetState;
use std::time::Instant;

/// Applies `OsdConfig` timeout and bar placement onto `OsdState`.
pub fn apply_config(
    state: &mut OsdState,
    osd_cfg: &hyprlithic_config::OsdConfig,
    bar_bottom: bool,
    bar_height: i32,
) {
    state.timeout_ms = (osd_cfg.timeout as u64).max(100);
    state.bar_bottom = bar_bottom;
    state.bar_height = bar_height;
}

/// Updates volume OSD from a PipeWire `AudioSnapshot` and checks volume spike protection.
pub fn sync_from_audio(
    state: &mut OsdState,
    prev_volume: f64,
    snap: &AudioSnapshot,
    protection: AudioProtection,
    now: Instant,
) {
    let Some(sink) = snap.default_sink.as_ref() else {
        return;
    };
    let (clamped, warning) = protection.check_and_clamp(prev_volume, sink.volume);
    if let Some(msg) = warning {
        state.trigger_volume_protection(msg, clamped as f32, now);
    } else {
        state.set_volume(sink.volume as f32, sink.muted, now);
    }
}

/// Updates brightness OSD from the focused monitor's `BrightnessMonitor` state.
pub fn sync_from_brightness(
    state: &mut OsdState,
    mon: &BrightnessMonitor,
    night_light_active: bool,
    now: Instant,
) {
    state.set_brightness(mon.brightness as f32, night_light_active, now);
}

/// Updates gamma OSD from `hyprlithic_services::hyprsunset::HyprsunsetState`.
pub fn sync_from_hyprsunset(state: &mut OsdState, hs: &HyprsunsetState, now: Instant) {
    state.set_gamma_pct(hs.gamma as f32, now);
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyprlithic_services::audio::AudioNode;

    #[test]
    fn syncs_audio_protection_and_hyprsunset_gamma() {
        let now = Instant::now();
        let mut st = OsdState::default();
        let snap = AudioSnapshot {
            default_sink: Some(AudioNode {
                id: 1,
                name: "sink".into(),
                description: "Speakers".into(),
                media_class: "Audio/Sink".into(),
                app_name: String::new(),
                volume: 1.5,
                muted: false,
                state: "running".into(),
                is_default: true,
            }),
            ..AudioSnapshot::default()
        };
        sync_from_audio(&mut st, 0.5, &snap, AudioProtection::default(), now);
        assert!(st.view_model().has_protection_banner());
        assert!((st.volume - 0.99).abs() < 0.01);

        let hs = HyprsunsetState {
            gamma: 60,
            ..HyprsunsetState::default()
        };
        sync_from_hyprsunset(&mut st, &hs, now);
        assert_eq!(st.view_model().readout_text, "60");
    }
}
