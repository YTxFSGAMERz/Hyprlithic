#![allow(unused_imports)]
//! `quickshell:overlay` — Floating widget overlay & all 7 tools.
//!
//! Mirrors `modules/ii/overlay/Overlay.qml`, `OverlayContext.qml`, and
//! `StyledOverlayWidget.qml`:
//! - Layer-shell namespace `quickshell:overlay`, `WlrLayer::Overlay`.
//! - `overlayToggle` shortcut/IPC entrypoint.
//! - All 7 widgets: Crosshair, FPS Limiter, Floating Image, Notes, Recorder,
//!   Resources, Volume Mixer.
//! - Pin/unpin, drag/move (clamped to screen), 8-way edge resize, center,
//!   clickthrough toggle, and clickthrough opacity.

pub mod tools;

#[cfg(test)]
mod tests;

pub use tools::{
    AudioChannel, CrosshairState, FloatingImageState, FpsLimiterState, FpsLimiterStatus,
    NotesState, RecorderCommand, RecorderState, ResourceTab, ResourcesToolState, VolumeMixerState,
};

pub const NAMESPACE: &str = "quickshell:overlay";
pub const DEFAULT_RESIZE_MARGIN: f32 = 8.0;
pub const DEFAULT_CLICKTHROUGH_OPACITY: f32 = 0.45;
pub const TITLEBAR_HEIGHT: f32 = 42.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverlayToolId {
    Crosshair,
    FpsLimiter,
    FloatingImage,
    Notes,
    Recorder,
    Resources,
    VolumeMixer,
}

impl OverlayToolId {
    pub const ALL: [OverlayToolId; 7] = [
        OverlayToolId::Crosshair,
        OverlayToolId::FpsLimiter,
        OverlayToolId::FloatingImage,
        OverlayToolId::Recorder,
        OverlayToolId::Resources,
        OverlayToolId::Notes,
        OverlayToolId::VolumeMixer,
    ];

    pub fn identifier(self) -> &'static str {
        match self {
            OverlayToolId::Crosshair => "crosshair",
            OverlayToolId::FpsLimiter => "fpsLimiter",
            OverlayToolId::FloatingImage => "floatingImage",
            OverlayToolId::Notes => "notes",
            OverlayToolId::Recorder => "recorder",
            OverlayToolId::Resources => "resources",
            OverlayToolId::VolumeMixer => "volumeMixer",
        }
    }

    pub fn from_identifier(id: &str) -> Option<Self> {
        match id {
            "crosshair" => Some(Self::Crosshair),
            "fpsLimiter" => Some(Self::FpsLimiter),
            "floatingImage" => Some(Self::FloatingImage),
            "notes" => Some(Self::Notes),
            "recorder" => Some(Self::Recorder),
            "resources" => Some(Self::Resources),
            "volumeMixer" => Some(Self::VolumeMixer),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            OverlayToolId::Crosshair => "Crosshair",
            OverlayToolId::FpsLimiter => "Fps Limiter",
            OverlayToolId::FloatingImage => "Floating Image",
            OverlayToolId::Notes => "Notes",
            OverlayToolId::Recorder => "Recorder",
            OverlayToolId::Resources => "Resources",
            OverlayToolId::VolumeMixer => "Volume Mixer",
        }
    }

    pub fn material_symbol(self) -> &'static str {
        match self {
            OverlayToolId::Crosshair => "point_scan",
            OverlayToolId::FpsLimiter => "animation",
            OverlayToolId::FloatingImage => "imagesmode",
            OverlayToolId::Recorder => "screen_record",
            OverlayToolId::Resources => "browse_activity",
            OverlayToolId::Notes => "note_stack",
            OverlayToolId::VolumeMixer => "volume_up",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeCursor {
    Arrow,
    SizeFDiag,
    SizeBDiag,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OverlayWidgetFrame {
    pub id: OverlayToolId,
    pub open: bool,
    pub pinned: bool,
    pub clickthrough: bool,
    pub resizable: bool,
    pub fancy_borders: bool,
    pub show_center_button: bool,
    pub show_clickability_button: bool,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
    pub resize_margin: f32,
    pub z_order: u32,
}

impl OverlayWidgetFrame {
    pub fn default_for(id: OverlayToolId) -> Self {
        match id {
            OverlayToolId::Crosshair => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: true,
                resizable: false,
                fancy_borders: false,
                show_center_button: true,
                show_clickability_button: false,
                x: 900.0,
                y: 480.0,
                width: 60.0,
                height: 60.0,
                min_width: 40.0,
                min_height: 40.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
            OverlayToolId::FpsLimiter => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: false,
                resizable: false,
                fancy_borders: true,
                show_center_button: false,
                show_clickability_button: true,
                x: 60.0,
                y: 60.0,
                width: 280.0,
                height: 80.0,
                min_width: 260.0,
                min_height: 76.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
            OverlayToolId::FloatingImage => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: true,
                resizable: false,
                fancy_borders: true,
                show_center_button: false,
                show_clickability_button: false,
                x: 120.0,
                y: 120.0,
                width: 240.0,
                height: 180.0,
                min_width: 64.0,
                min_height: 64.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
            OverlayToolId::Notes => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: false,
                resizable: true,
                fancy_borders: true,
                show_center_button: false,
                show_clickability_button: true,
                x: 180.0,
                y: 160.0,
                width: 300.0,
                height: 200.0,
                min_width: 240.0,
                min_height: 160.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
            OverlayToolId::Recorder => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: false,
                resizable: true,
                fancy_borders: true,
                show_center_button: false,
                show_clickability_button: true,
                x: 240.0,
                y: 220.0,
                width: 310.0,
                height: 130.0,
                min_width: 310.0,
                min_height: 130.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
            OverlayToolId::Resources => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: false,
                resizable: true,
                fancy_borders: true,
                show_center_button: false,
                show_clickability_button: true,
                x: 320.0,
                y: 260.0,
                width: 340.0,
                height: 220.0,
                min_width: 300.0,
                min_height: 200.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
            OverlayToolId::VolumeMixer => Self {
                id,
                open: false,
                pinned: false,
                clickthrough: false,
                resizable: true,
                fancy_borders: true,
                show_center_button: false,
                show_clickability_button: true,
                x: 400.0,
                y: 180.0,
                width: 320.0,
                height: 380.0,
                min_width: 300.0,
                min_height: 380.0,
                resize_margin: DEFAULT_RESIZE_MARGIN,
                z_order: 1,
            },
        }
    }

    pub fn actually_pinned(&self) -> bool {
        self.pinned && self.open
    }

    pub fn actually_clickable(&self) -> bool {
        !self.clickthrough && self.actually_pinned()
    }

    pub fn is_visible(&self, overlay_open: bool) -> bool {
        overlay_open || self.actually_pinned()
    }

    pub fn effective_opacity(&self, overlay_open: bool, clickthrough_opacity: f32) -> f32 {
        if overlay_open || !self.clickthrough {
            1.0
        } else {
            clickthrough_opacity.clamp(0.0, 1.0)
        }
    }

    pub fn total_width(&self) -> f32 {
        self.width + self.resize_margin * 2.0
    }

    pub fn total_height(&self) -> f32 {
        self.height + TITLEBAR_HEIGHT + self.resize_margin * 2.0
    }

    pub fn resize_direction(&self, local_x: f32, local_y: f32) -> (i8, i8) {
        if !self.resizable {
            return (0, 0);
        }
        let tw = self.total_width();
        let th = self.total_height();
        let m = self.resize_margin;
        let dx = if local_x < m {
            -1
        } else if local_x > tw - m {
            1
        } else {
            0
        };
        let dy = if local_y < m {
            -1
        } else if local_y > th - m {
            1
        } else {
            0
        };
        (dx, dy)
    }

    pub fn cursor_at(&self, local_x: f32, local_y: f32) -> ResizeCursor {
        let (dx, dy) = self.resize_direction(local_x, local_y);
        if dx == 0 && dy == 0 {
            return ResizeCursor::Arrow;
        }
        let left = local_x < self.total_width() / 2.0;
        let top = local_y < self.total_height() / 2.0;
        if (left && top) || (!left && !top) {
            ResizeCursor::SizeFDiag
        } else {
            ResizeCursor::SizeBDiag
        }
    }
}

/// Typed actions emitted by the overlay manager.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayAction {
    RunArgv { argv: Vec<String> },
    CopyToClipboard { text: String },
    SaveNotes { content: String },
    WriteMangoHudConfig { path: String, fps_limit: u32, reload_argv: Vec<String> },
    UpdateInputMask,
    CloseOverlay,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OverlayWidgetDraw {
    pub id: OverlayToolId,
    pub title: &'static str,
    pub symbol: &'static str,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub opacity: f32,
    pub show_chrome: bool,
    pub pinned: bool,
    pub clickthrough: bool,
    pub clickable_region: bool,
    pub z_order: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OverlayLayout {
    pub overlay_open: bool,
    pub window_active: bool,
    pub exclusive_keyboard: bool,
    pub on_demand_keyboard: bool,
    pub widgets: Vec<OverlayWidgetDraw>,
    pub clickable_rects: Vec<(OverlayToolId, f32, f32, f32, f32)>,
}

/// Complete overlay state machine covering all 7 widgets.
#[derive(Debug, Clone)]
pub struct OverlayState {
    pub overlay_open: bool,
    pub clickthrough_opacity: f32,
    pub screen_width: f32,
    pub screen_height: f32,
    pub frames: [OverlayWidgetFrame; 7],
    pub crosshair: CrosshairState,
    pub fps_limiter: FpsLimiterState,
    pub floating_image: FloatingImageState,
    pub notes: NotesState,
    pub recorder: RecorderState,
    pub resources: ResourcesToolState,
    pub volume_mixer: VolumeMixerState,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new(1920.0, 1080.0)
    }
}

impl OverlayState {
    pub fn new(screen_width: f32, screen_height: f32) -> Self {
        Self {
            overlay_open: false,
            clickthrough_opacity: DEFAULT_CLICKTHROUGH_OPACITY,
            screen_width,
            screen_height,
            frames: [
                OverlayWidgetFrame::default_for(OverlayToolId::Crosshair),
                OverlayWidgetFrame::default_for(OverlayToolId::FpsLimiter),
                OverlayWidgetFrame::default_for(OverlayToolId::FloatingImage),
                OverlayWidgetFrame::default_for(OverlayToolId::Notes),
                OverlayWidgetFrame::default_for(OverlayToolId::Recorder),
                OverlayWidgetFrame::default_for(OverlayToolId::Resources),
                OverlayWidgetFrame::default_for(OverlayToolId::VolumeMixer),
            ],
            crosshair: CrosshairState::default(),
            fps_limiter: FpsLimiterState::default(),
            floating_image: FloatingImageState::default(),
            notes: NotesState::default(),
            recorder: RecorderState::default(),
            resources: ResourcesToolState::default(),
            volume_mixer: VolumeMixerState::default(),
        }
    }

    pub fn frame(&self, id: OverlayToolId) -> &OverlayWidgetFrame {
        &self.frames[id as usize]
    }

    pub fn frame_mut(&mut self, id: OverlayToolId) -> &mut OverlayWidgetFrame {
        &mut self.frames[id as usize]
    }

    pub fn toggle_overlay(&mut self) -> OverlayAction {
        self.overlay_open = !self.overlay_open;
        OverlayAction::UpdateInputMask
    }

    pub fn set_screen_size(&mut self, width: f32, height: f32) {
        let sw = width.max(1.0);
        let sh = height.max(1.0);
        self.screen_width = sw;
        self.screen_height = sh;
        for id in OverlayToolId::ALL {
            let f = self.frame_mut(id);
            let max_x = (sw - f.total_width()).max(0.0);
            let max_y = (sh - f.total_height()).max(0.0);
            f.x = f.x.clamp(0.0, max_x);
            f.y = f.y.clamp(0.0, max_y);
        }
    }

    pub fn open_widget(&mut self, id: OverlayToolId) -> OverlayAction {
        let f = self.frame_mut(id);
        f.open = true;
        f.z_order = 2;
        OverlayAction::UpdateInputMask
    }

    pub fn close_widget(&mut self, id: OverlayToolId) -> OverlayAction {
        let f = self.frame_mut(id);
        f.open = false;
        OverlayAction::UpdateInputMask
    }

    pub fn toggle_pin(&mut self, id: OverlayToolId) -> OverlayAction {
        let f = self.frame_mut(id);
        f.pinned = !f.pinned;
        OverlayAction::UpdateInputMask
    }

    pub fn toggle_clickthrough(&mut self, id: OverlayToolId) -> OverlayAction {
        let f = self.frame_mut(id);
        f.clickthrough = !f.clickthrough;
        OverlayAction::UpdateInputMask
    }

    pub fn set_clickthrough_opacity(&mut self, opacity: f32) {
        self.clickthrough_opacity = opacity.clamp(0.0, 1.0);
    }

    pub fn drag_widget(&mut self, id: OverlayToolId, dx: f32, dy: f32) {
        let sw = self.screen_width;
        let sh = self.screen_height;
        let f = self.frame_mut(id);
        let max_x = (sw - f.total_width()).max(0.0);
        let max_y = (sh - f.total_height()).max(0.0);
        f.x = (f.x + dx).clamp(0.0, max_x).round();
        f.y = (f.y + dy).clamp(0.0, max_y).round();
        f.z_order = 2;
    }

    pub fn resize_widget(
        &mut self,
        id: OverlayToolId,
        dir_x: i8,
        dir_y: i8,
        delta_x: f32,
        delta_y: f32,
    ) {
        let f = self.frame_mut(id);
        if !f.resizable {
            return;
        }
        let old_w = f.width;
        let old_h = f.height;
        let new_w = (old_w + delta_x * dir_x as f32).max(f.min_width).round();
        let new_h = (old_h + delta_y * dir_y as f32).max(f.min_height).round();
        if dir_x < 0 {
            f.x = (f.x + (old_w - new_w)).round();
        }
        if dir_y < 0 {
            f.y = (f.y + (old_h - new_h)).round();
        }
        f.width = new_w;
        f.height = new_h;
    }

    pub fn center_widget(&mut self, id: OverlayToolId) {
        let sw = self.screen_width;
        let sh = self.screen_height;
        let f = self.frame_mut(id);
        f.x = ((sw - f.total_width()) / 2.0).max(0.0).round();
        f.y = ((sh - f.total_height()) / 2.0).max(0.0).round();
    }

    pub fn has_pinned_widgets(&self) -> bool {
        self.frames.iter().any(|f| f.actually_pinned())
    }

    pub fn trigger_recorder(&mut self, cmd: RecorderCommand) -> Vec<OverlayAction> {
        self.overlay_open = false;
        let argv = self.recorder.build_command_argv(cmd);
        vec![OverlayAction::CloseOverlay, OverlayAction::RunArgv { argv }]
    }

    pub fn apply_fps_limit(&mut self) -> Option<OverlayAction> {
        let (fps_limit, reload_argv) = self.fps_limiter.apply().ok()?;
        Some(OverlayAction::WriteMangoHudConfig {
            path: self.fps_limiter.mangohud_config_path.clone(),
            fps_limit,
            reload_argv,
        })
    }

    pub fn copy_note_bullet(&mut self, line_index: usize) -> Option<OverlayAction> {
        let text = self.notes.copy_entry(line_index)?;
        Some(OverlayAction::CopyToClipboard { text })
    }

    pub fn layout(&self) -> OverlayLayout {
        let has_pinned = self.has_pinned_widgets();
        let mut widgets = Vec::new();
        let mut clickable_rects = Vec::new();

        for f in &self.frames {
            if !f.is_visible(self.overlay_open) {
                continue;
            }
            let clickable = f.actually_clickable();
            if clickable {
                clickable_rects.push((f.id, f.x, f.y, f.total_width(), f.total_height()));
            }
            widgets.push(OverlayWidgetDraw {
                id: f.id,
                title: f.id.title(),
                symbol: f.id.material_symbol(),
                x: f.x,
                y: f.y,
                width: f.total_width(),
                height: f.total_height(),
                opacity: f.effective_opacity(self.overlay_open, self.clickthrough_opacity),
                show_chrome: self.overlay_open,
                pinned: f.pinned,
                clickthrough: f.clickthrough,
                clickable_region: clickable,
                z_order: f.z_order,
            });
        }

        let on_demand_keyboard = !self.overlay_open && !clickable_rects.is_empty();
        OverlayLayout {
            overlay_open: self.overlay_open,
            window_active: self.overlay_open || has_pinned,
            exclusive_keyboard: self.overlay_open,
            on_demand_keyboard,
            widgets,
            clickable_rects,
        }
    }
}
