//! Audio mixer subpanel: default sink/source sliders, mute, and per-app PipeWire streams.
//!
//! Mirrors `volumeMixer/VolumeDialog.qml`, `VolumeDialogContent.qml`, and `VolumeMixerEntry.qml`.

pub const MAX_VOLUME: f32 = 1.5;
pub const MIN_VOLUME: f32 = 0.0;
pub const DEFAULT_VOLUME_STEP: f32 = 0.05;

/// Whether the mixer dialog is showing output (sinks) or input (sources).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioMixerMode {
    #[default]
    Output,
    Input,
}

/// A PipeWire audio device (sink or source).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioDevice {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub is_sink: bool,
    pub volume: f32,
    pub muted: bool,
    pub is_default: bool,
}

impl AudioDevice {
    pub fn set_volume(&mut self, value: f32) {
        self.volume = value.clamp(MIN_VOLUME, MAX_VOLUME);
    }

    pub fn volume_percent(&self) -> u16 {
        (self.volume * 100.0).round().clamp(0.0, 150.0) as u16
    }
}

/// A per-application PipeWire stream (playback or recording).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub id: u32,
    pub app_name: String,
    pub binary: String,
    pub description: String,
    pub icon: String,
    pub is_output: bool,
    pub volume: f32,
    pub muted: bool,
    pub target_device_id: Option<u32>,
}

impl AudioStream {
    pub fn set_volume(&mut self, value: f32) {
        self.volume = value.clamp(MIN_VOLUME, MAX_VOLUME);
    }

    pub fn volume_percent(&self) -> u16 {
        (self.volume * 100.0).round().clamp(0.0, 150.0) as u16
    }
}

/// Actions emitted by the audio mixer.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioMixerAction {
    SetDeviceVolume { device_id: u32, volume: f32 },
    SetDeviceMuted { device_id: u32, muted: bool },
    SetDefaultDevice { device_id: u32, is_sink: bool },
    SetStreamVolume { stream_id: u32, volume: f32 },
    SetStreamMuted { stream_id: u32, muted: bool },
    RouteStream { stream_id: u32, device_id: u32 },
}

/// Complete state of the audio mixer dialog.
#[derive(Debug, Clone, Default)]
pub struct AudioMixerState {
    pub mode: AudioMixerMode,
    pub sinks: Vec<AudioDevice>,
    pub sources: Vec<AudioDevice>,
    pub streams: Vec<AudioStream>,
    pub selected_stream_index: usize,
}

impl AudioMixerState {
    pub fn devices_for_mode(&self) -> &[AudioDevice] {
        match self.mode {
            AudioMixerMode::Output => &self.sinks,
            AudioMixerMode::Input => &self.sources,
        }
    }

    pub fn streams_for_mode(&self) -> Vec<&AudioStream> {
        let want_output = self.mode == AudioMixerMode::Output;
        self.streams
            .iter()
            .filter(|s| s.is_output == want_output)
            .collect()
    }

    pub fn default_sink(&self) -> Option<&AudioDevice> {
        self.sinks.iter().find(|d| d.is_default)
    }

    pub fn default_source(&self) -> Option<&AudioDevice> {
        self.sources.iter().find(|d| d.is_default)
    }

    pub fn set_mode(&mut self, mode: AudioMixerMode) {
        self.mode = mode;
        self.selected_stream_index = 0;
    }

    pub fn set_default_device(&mut self, device_id: u32, is_sink: bool) -> Option<AudioMixerAction> {
        let devices = if is_sink {
            &mut self.sinks
        } else {
            &mut self.sources
        };
        if !devices.iter().any(|d| d.id == device_id) {
            return None;
        }
        for d in devices.iter_mut() {
            d.is_default = d.id == device_id;
        }
        Some(AudioMixerAction::SetDefaultDevice { device_id, is_sink })
    }

    pub fn set_default_volume(&mut self, is_sink: bool, volume: f32) -> Option<AudioMixerAction> {
        let devices = if is_sink {
            &mut self.sinks
        } else {
            &mut self.sources
        };
        let dev = devices.iter_mut().find(|d| d.is_default)?;
        dev.set_volume(volume);
        Some(AudioMixerAction::SetDeviceVolume {
            device_id: dev.id,
            volume: dev.volume,
        })
    }

    pub fn step_default_volume(&mut self, is_sink: bool, delta: f32) -> Option<AudioMixerAction> {
        let current = if is_sink {
            self.default_sink()?.volume
        } else {
            self.default_source()?.volume
        };
        self.set_default_volume(is_sink, current + delta)
    }

    pub fn toggle_default_mute(&mut self, is_sink: bool) -> Option<AudioMixerAction> {
        let devices = if is_sink {
            &mut self.sinks
        } else {
            &mut self.sources
        };
        let dev = devices.iter_mut().find(|d| d.is_default)?;
        dev.muted = !dev.muted;
        Some(AudioMixerAction::SetDeviceMuted {
            device_id: dev.id,
            muted: dev.muted,
        })
    }

    pub fn set_stream_volume(&mut self, stream_id: u32, volume: f32) -> Option<AudioMixerAction> {
        let stream = self.streams.iter_mut().find(|s| s.id == stream_id)?;
        stream.set_volume(volume);
        Some(AudioMixerAction::SetStreamVolume {
            stream_id,
            volume: stream.volume,
        })
    }

    pub fn toggle_stream_mute(&mut self, stream_id: u32) -> Option<AudioMixerAction> {
        let stream = self.streams.iter_mut().find(|s| s.id == stream_id)?;
        stream.muted = !stream.muted;
        Some(AudioMixerAction::SetStreamMuted {
            stream_id,
            muted: stream.muted,
        })
    }

    pub fn route_stream(&mut self, stream_id: u32, device_id: u32) -> Option<AudioMixerAction> {
        let stream_is_output = self.streams.iter().find(|s| s.id == stream_id)?.is_output;
        let valid_target = if stream_is_output {
            self.sinks.iter().any(|d| d.id == device_id)
        } else {
            self.sources.iter().any(|d| d.id == device_id)
        };
        if !valid_target {
            return None;
        }
        let stream = self.streams.iter_mut().find(|s| s.id == stream_id)?;
        stream.target_device_id = Some(device_id);
        Some(AudioMixerAction::RouteStream {
            stream_id,
            device_id,
        })
    }

    pub fn select_next_stream(&mut self) {
        let len = self.streams_for_mode().len();
        if len > 0 {
            self.selected_stream_index = (self.selected_stream_index + 1) % len;
        }
    }

    pub fn select_prev_stream(&mut self) {
        let len = self.streams_for_mode().len();
        if len > 0 {
            self.selected_stream_index = if self.selected_stream_index == 0 {
                len - 1
            } else {
                self.selected_stream_index - 1
            };
        }
    }
}
