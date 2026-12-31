//! Core bar widgets: `LauncherButton`, `LeftSidebarButton`, `Workspaces`, `WorkspacesAlt`
//! (`gnome`, `ticks`, `dots`), `ActiveWindow`, `ClockWidget`, `Divisor`, `PowerButton`,
//! `HyprlandXkbIndicator`, `NotificationUnreadCount`, `Avatar`, `LiveWallpaper`, and `Visualizer`.

#![allow(dead_code)]

use crate::bar::config_theme::{
    BarConfig, BarTheme, DividerStyle, WorkspaceIndicatorStyle, WorkspaceStyle,
};
use crate::bar::dynamic_island::DynamicIslandState;
use crate::bar::snapshot::BarSnapshot;
use crate::bar::tooltip_morph::PopupToolTipState;
use crate::bar::types::{
    AnimatedScalar, Corners, DrawNode, EasingCurve, HitRegion, HitTarget, IconSpec,
    MaterialShapeKind, Rect, Rgba, TextAlign, TextStyle, estimate_text_width,
};

/// `Workspaces` + `WorkspacesAlt` animation and hover state.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspacesState {
    pub initialized: bool,
    pub active_index: usize,
    pub hover_index: Option<usize>,
    pub show_numbers_temporarily: bool,
    pub super_hold_since_ms: Option<u64>,
    pub indicator_idx1: AnimatedScalar,
    pub indicator_idx2: AnimatedScalar,
    pub blob_pop: AnimatedScalar,
    pub blob_returning: bool,
    pub gnome_starts: Vec<AnimatedScalar>,
    pub gnome_lengths: Vec<AnimatedScalar>,
}

impl Default for WorkspacesState {
    fn default() -> Self {
        Self {
            initialized: false,
            active_index: 0,
            hover_index: None,
            show_numbers_temporarily: false,
            super_hold_since_ms: None,
            indicator_idx1: AnimatedScalar::new_settled(0.0),
            indicator_idx2: AnimatedScalar::new_settled(0.0),
            blob_pop: AnimatedScalar::new_settled(1.0),
            blob_returning: false,
            gnome_starts: Vec::new(),
            gnome_lengths: Vec::new(),
        }
    }
}

impl WorkspacesState {
    pub fn slot_length(&self, cfg: &BarConfig) -> f32 {
        match cfg.workspaces.style {
            WorkspaceStyle::Default => {
                if cfg.corner_style.is_material() { 30.0 } else { 26.0 }
            }
            WorkspaceStyle::Gnome | WorkspaceStyle::Ticks => 16.0,
            WorkspaceStyle::Dots => 24.0,
        }
    }

    pub fn gnome_extra(&self, cfg: &BarConfig) -> f32 {
        if cfg.workspaces.style == WorkspaceStyle::Gnome { 16.0 } else { 0.0 }
    }

    /// Maps local pointer offset along the workspace axis to slot index (`WorkspacesAlt.indexAt`).
    pub fn index_at(&self, position: f32, cfg: &BarConfig) -> Option<usize> {
        if position < 0.0 {
            return None;
        }
        let slot = self.slot_length(cfg);
        let extra = self.gnome_extra(cfg);
        let idx = if extra <= 0.0 {
            (position / slot).floor() as usize
        } else {
            let active = self.active_index;
            let active_start = active as f32 * slot;
            let active_end = (active + 1) as f32 * slot + extra;
            if position < active_start {
                (position / slot).floor() as usize
            } else if position < active_end {
                active
            } else {
                active + 1 + ((position - active_end) / slot).floor() as usize
            }
        };
        if idx < cfg.workspaces.shown {
            Some(idx)
        } else {
            None
        }
    }

    pub fn sync(&mut self, cfg: &BarConfig, snap: &BarSnapshot, now_ms: u64) -> bool {
        let count = cfg.workspaces.shown.max(1);
        let new_active = snap
            .hypr
            .workspaces
            .iter()
            .take(count)
            .position(|w| w.id == snap.hypr.active_workspace_id)
            .unwrap_or(0);

        if !self.initialized {
            self.initialized = true;
            self.active_index = new_active;
            self.indicator_idx1.snap(new_active as f32);
            self.indicator_idx2.snap(new_active as f32);
            self.blob_pop.snap(1.0);
            self.blob_returning = false;
            self.gnome_starts.clear();
            self.gnome_lengths.clear();
        } else if new_active != self.active_index {
            self.active_index = new_active;
            let (d1, d2) = if cfg.workspaces.style == WorkspaceStyle::Dots {
                (90, 330)
            } else {
                (100, 300)
            };
            self.indicator_idx1
                .set_target(new_active as f32, now_ms, d1, EasingCurve::ExpressiveFastSpatial);
            self.indicator_idx2
                .set_target(new_active as f32, now_ms, d2, EasingCurve::ExpressiveDefaultSpatial);
            if cfg.workspaces.style == WorkspaceStyle::Dots {
                self.blob_pop.set_target(1.35, now_ms, 110, EasingCurve::OutQuad);
                self.blob_returning = true;
            }
        }

        if self.blob_returning && self.blob_pop.settled {
            self.blob_pop.set_target(1.0, now_ms, 420, EasingCurve::OutBack(3.0));
            self.blob_returning = false;
        }

        let slot = self.slot_length(cfg);
        let extra = self.gnome_extra(cfg);
        if self.gnome_starts.len() != count {
            self.gnome_starts = (0..count)
                .map(|i| AnimatedScalar::new_settled(i as f32 * slot + if i > self.active_index { extra } else { 0.0 }))
                .collect();
            self.gnome_lengths = (0..count)
                .map(|i| AnimatedScalar::new_settled(slot + if i == self.active_index { extra } else { 0.0 }))
                .collect();
        } else {
            for i in 0..count {
                let ts = i as f32 * slot + if i > self.active_index { extra } else { 0.0 };
                let tl = slot + if i == self.active_index { extra } else { 0.0 };
                if cfg.workspaces.style == WorkspaceStyle::Gnome {
                    self.gnome_starts[i].set_target(ts, now_ms, 340, EasingCurve::OutBack(1.8));
                    self.gnome_lengths[i].set_target(tl, now_ms, 340, EasingCurve::OutBack(1.8));
                } else {
                    self.gnome_starts[i].snap(ts);
                    self.gnome_lengths[i].snap(tl);
                }
            }
        }

        let mut anim = false;
        if snap.globals.super_down && !cfg.workspaces.always_show_numbers {
            let start = *self.super_hold_since_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(start) >= cfg.workspaces.show_number_delay_ms {
                self.show_numbers_temporarily = true;
            } else {
                anim = true;
            }
        } else {
            self.super_hold_since_ms = None;
            self.show_numbers_temporarily = false;
        }

        self.indicator_idx1.tick(now_ms);
        self.indicator_idx2.tick(now_ms);
        self.blob_pop.tick(now_ms);
        for s in &mut self.gnome_starts {
            s.tick(now_ms);
            anim |= !s.settled;
        }
        for l in &mut self.gnome_lengths {
            l.tick(now_ms);
            anim |= !l.settled;
        }

        anim || self.blob_returning || !self.indicator_idx1.settled || !self.indicator_idx2.settled || !self.blob_pop.settled
    }

    pub fn dots_blob_geometry(&self, cfg: &BarConfig) -> (f32, f32, f32) {
        let slot = self.slot_length(cfg);
        let blob_size = 12.0;
        let idx1 = self.indicator_idx1.current;
        let idx2 = self.indicator_idx2.current;
        let start = idx1.min(idx2);
        let span = (idx1 - idx2).abs();
        let squash = 1.0 - 0.3 * (span / 1.5).min(1.0);
        let pop = if span > 0.05 { 1.0 } else { self.blob_pop.current };
        let length = (span * slot + blob_size) * pop;
        let thickness = blob_size * squash * pop;
        let base_len = span * slot + blob_size;
        let offset = start * slot + (slot - blob_size) * 0.5 - (length - base_len) * 0.5;
        (offset, length, thickness)
    }

    pub fn measure_width(&self, cfg: &BarConfig) -> f32 {
        cfg.workspaces.shown as f32 * self.slot_length(cfg) + self.gnome_extra(cfg)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit(
        &self,
        rect: Rect,
        cfg: &BarConfig,
        theme: &BarTheme,
        snap: &BarSnapshot,
        content_color: Rgba,
        content_overridden: bool,
        nodes: &mut Vec<DrawNode>,
        hits: &mut Vec<HitRegion>,
    ) {
        let count = cfg.workspaces.shown.min(snap.hypr.workspaces.len());
        let slot = self.slot_length(cfg);
        let occupied_color = if content_overridden {
            content_color
        } else {
            theme.col_on_layer1
        };
        let empty_color = if content_overridden {
            content_color.with_alpha(0.35)
        } else {
            theme.col_on_layer1_inactive
        };

        hits.push(HitRegion {
            rect,
            target: HitTarget::WorkspacesArea,
            z: 2,
        });

        match cfg.workspaces.style {
            WorkspaceStyle::Default => {
                let mut i = 0;
                while i < count {
                    let ws = &snap.hypr.workspaces[i];
                    let is_occ = ws.occupied && Some(ws.id) != snap.hypr.fake_workspace_id;
                    if !is_occ {
                        i += 1;
                        continue;
                    }
                    let start = i;
                    while i < count
                        && snap.hypr.workspaces[i].occupied
                        && Some(snap.hypr.workspaces[i].id) != snap.hypr.fake_workspace_id
                    {
                        i += 1;
                    }
                    let pr = Rect::new(
                        rect.x + start as f32 * slot + 2.0,
                        rect.center_y() - 12.0,
                        (i - start) as f32 * slot - 4.0,
                        24.0,
                    );
                    nodes.push(DrawNode::RoundedRect {
                        rect: pr,
                        radii: Corners::all(12.0),
                        fill: theme.col_secondary_container.with_alpha(0.65),
                        border_width: 0.0,
                        border_color: Rgba::TRANSPARENT,
                    });
                }

                let a1 = self.indicator_idx1.current;
                let a2 = self.indicator_idx2.current;
                let a_start = a1.min(a2);
                let a_span = (a1 - a2).abs();
                let active_rect = Rect::new(
                    rect.x + a_start * slot + 2.0,
                    rect.center_y() - 12.0,
                    (a_span + 1.0) * slot - 4.0,
                    24.0,
                );
                nodes.push(DrawNode::RoundedRect {
                    rect: active_rect,
                    radii: Corners::all(12.0),
                    fill: theme.col_primary,
                    border_width: 0.0,
                    border_color: Rgba::TRANSPARENT,
                });

                let show_nums = cfg.workspaces.always_show_numbers || self.show_numbers_temporarily;
                for (idx, ws) in snap.hypr.workspaces.iter().take(count).enumerate() {
                    let sr = Rect::new(rect.x + idx as f32 * slot, rect.y, slot, rect.h);
                    let active = idx == self.active_index;
                    let hovered = self.hover_index == Some(idx);
                    if hovered && !active {
                        nodes.push(DrawNode::RoundedRect {
                            rect: sr.inset(2.0, (sr.h - 24.0) * 0.5, 2.0, (sr.h - 24.0) * 0.5),
                            radii: Corners::all(12.0),
                            fill: theme.col_on_layer1.with_alpha(0.08),
                            border_width: 0.0,
                            border_color: Rgba::TRANSPARENT,
                        });
                    }
                    let pill_covers_slot = (idx as f32) >= a_start - 0.35
                        && (idx as f32) <= a_start + a_span + 0.35;
                    let fg = if active && pill_covers_slot {
                        theme.col_on_primary
                    } else if ws.urgent {
                        theme.col_error
                    } else if ws.occupied {
                        occupied_color
                    } else {
                        empty_color
                    };

                    if show_nums {
                        let label = cfg
                            .workspaces
                            .number_map
                            .get(idx)
                            .cloned()
                            .unwrap_or_else(|| ws.id.to_string());
                        nodes.push(DrawNode::Text {
                            rect: sr,
                            text: label,
                            style: TextStyle::body(&theme.font_numbers, theme.fonts.small, fg)
                                .numeric()
                                .weight(if active { 650 } else { 450 })
                                .align(TextAlign::Center),
                        });
                    } else if cfg.workspaces.show_app_icons && !ws.window_icons.is_empty() {
                        let icon = &ws.window_icons[0];
                        nodes.push(DrawNode::Image {
                            rect: Rect::new(sr.center_x() - 8.0, sr.center_y() - 8.0, 16.0, 16.0),
                            source: icon.clone(),
                            radii: Corners::all(3.0),
                            monochrome: cfg.workspaces.monochrome_icons,
                            tint: if cfg.workspaces.monochrome_icons { Some(fg) } else { None },
                        });
                    } else if cfg.workspaces.indicator_style == WorkspaceIndicatorStyle::Icon {
                        let g = if active { "radio_button_checked" } else { "circle" };
                        nodes.push(DrawNode::Icon {
                            rect: Rect::new(sr.center_x() - 5.0, sr.center_y() - 5.0, 10.0, 10.0),
                            spec: IconSpec::new(g, 10.0, if ws.occupied || active { 1.0 } else { 0.0 }, fg),
                        });
                    } else {
                        let d = if ws.occupied { 6.0 } else { 4.5 };
                        nodes.push(DrawNode::RoundedRect {
                            rect: Rect::new(sr.center_x() - d * 0.5, sr.center_y() - d * 0.5, d, d),
                            radii: Corners::all(d * 0.5),
                            fill: fg,
                            border_width: 0.0,
                            border_color: Rgba::TRANSPARENT,
                        });
                    }
                    hits.push(HitRegion {
                        rect: sr,
                        target: HitTarget::WorkspaceSlot {
                            index: idx,
                            workspace_id: ws.id,
                        },
                        z: 3,
                    });
                }

                if !snap.hypr.active_special_workspace.is_empty() {
                    let sp = Rect::new(rect.x + 2.0, rect.bottom() - 4.0, rect.w - 4.0, 3.0);
                    nodes.push(DrawNode::RoundedRect {
                        rect: sp,
                        radii: Corners::all(1.5),
                        fill: theme.col_tertiary,
                        border_width: 0.0,
                        border_color: Rgba::TRANSPARENT,
                    });
                }
            }
            WorkspaceStyle::Gnome => {
                for (idx, ws) in snap.hypr.workspaces.iter().take(count).enumerate() {
                    let cs = self.gnome_starts.get(idx).map(|a| a.current).unwrap_or(idx as f32 * slot);
                    let cl = self.gnome_lengths.get(idx).map(|a| a.current).unwrap_or(slot);
                    let cell = Rect::new(rect.x + cs, rect.y, cl, rect.h);
                    let active = idx == self.active_index;
                    let occ = ws.occupied && Some(ws.id) != snap.hypr.fake_workspace_id;
                    let hovered = self.hover_index == Some(idx);
                    let tone = if active {
                        theme.col_primary
                    } else if occ {
                        occupied_color
                    } else {
                        empty_color
                    };
                    let long_side = if active { 26.0 } else { 10.0 };
                    let mr = Rect::new(cell.center_x() - long_side * 0.5, cell.center_y() - 5.0, long_side, 10.0);
                    nodes.push(DrawNode::RoundedRect {
                        rect: mr,
                        radii: Corners::all(5.0),
                        fill: if active || occ || hovered { tone } else { tone.with_alpha(tone.a * 0.8) },
                        border_width: 0.0,
                        border_color: Rgba::TRANSPARENT,
                    });
                    hits.push(HitRegion {
                        rect: cell,
                        target: HitTarget::WorkspaceSlot { index: idx, workspace_id: ws.id },
                        z: 3,
                    });
                }
            }
            WorkspaceStyle::Ticks => {
                for (idx, ws) in snap.hypr.workspaces.iter().take(count).enumerate() {
                    let cell = Rect::new(rect.x + idx as f32 * slot, rect.y, slot, rect.h);
                    let active = idx == self.active_index;
                    let occ = ws.occupied && Some(ws.id) != snap.hypr.fake_workspace_id;
                    let hovered = self.hover_index == Some(idx);
                    let long_side = (if active { 22.0 } else if occ { 14.0 } else { 8.0 })
                        + if hovered { 4.0 } else { 0.0 };
                    let tone = if active {
                        theme.col_primary
                    } else if occ {
                        occupied_color
                    } else {
                        empty_color
                    };
                    nodes.push(DrawNode::RoundedRect {
                        rect: Rect::new(cell.center_x() - 2.5, cell.center_y() - long_side * 0.5, 5.0, long_side),
                        radii: Corners::all(2.5),
                        fill: tone,
                        border_width: 0.0,
                        border_color: Rgba::TRANSPARENT,
                    });
                    hits.push(HitRegion {
                        rect: cell,
                        target: HitTarget::WorkspaceSlot { index: idx, workspace_id: ws.id },
                        z: 3,
                    });
                }
            }
            WorkspaceStyle::Dots => {
                for (idx, ws) in snap.hypr.workspaces.iter().take(count).enumerate() {
                    let cell = Rect::new(rect.x + idx as f32 * slot, rect.y, slot, rect.h);
                    let active = idx == self.active_index;
                    let occ = ws.occupied && Some(ws.id) != snap.hypr.fake_workspace_id;
                    let hovered = self.hover_index == Some(idx);
                    let d = (if occ { 9.0 } else { 7.0 }) * if hovered && !active { 1.4 } else { 1.0 };
                    if !active {
                        nodes.push(DrawNode::RoundedRect {
                            rect: Rect::new(cell.center_x() - d * 0.5, cell.center_y() - d * 0.5, d, d),
                            radii: Corners::all(d * 0.5),
                            fill: if occ { occupied_color } else { empty_color },
                            border_width: 0.0,
                            border_color: Rgba::TRANSPARENT,
                        });
                    }
                    hits.push(HitRegion {
                        rect: cell,
                        target: HitTarget::WorkspaceSlot { index: idx, workspace_id: ws.id },
                        z: 3,
                    });
                }
                let (off, len, thick) = self.dots_blob_geometry(cfg);
                nodes.push(DrawNode::RoundedRect {
                    rect: Rect::new(rect.x + off, rect.center_y() - thick * 0.5, len, thick),
                    radii: Corners::all(len.min(thick) * 0.5),
                    fill: theme.col_primary,
                    border_width: 0.0,
                    border_color: Rgba::TRANSPARENT,
                });
            }
        }
    }
}

pub fn emit_launcher_button(
    rect: Rect,
    _theme: &BarTheme,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let br = Rect::new(rect.center_x() - 11.0, rect.center_y() - 11.0, 22.0, 22.0);
    nodes.push(DrawNode::Icon {
        rect: br.inset(2.0, 2.0, 2.0, 2.0),
        spec: IconSpec::new("search", 18.0, 0.0, fg),
    });
    hits.push(HitRegion {
        rect: rect.expand(2.0, 0.0, 2.0, 0.0),
        target: HitTarget::LauncherButton,
        z: 4,
    });
}

pub fn emit_left_sidebar_button(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let ir = Rect::new(rect.center_x() - 10.0, rect.center_y() - 10.0, 20.0, 20.0);
    nodes.push(DrawNode::Image {
        rect: ir,
        source: cfg.distro_icon.clone(),
        radii: Corners::ZERO,
        monochrome: true,
        tint: Some(fg),
    });
    if snap.globals.sidebar_left_response_pending && !snap.globals.sidebar_left_open {
        let dot = Rect::new(ir.right() - 4.0, ir.bottom() - 4.0, 8.0, 8.0);
        nodes.push(DrawNode::RoundedRect {
            rect: dot,
            radii: Corners::all(4.0),
            fill: theme.col_tertiary,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
    }
    hits.push(HitRegion {
        rect,
        target: HitTarget::LeftSidebarButton,
        z: 4,
    });
}

pub fn active_window_lines(snap: &BarSnapshot) -> (String, String) {
    if snap.hypr.active_window_title.is_empty() {
        (
            "Desktop".to_string(),
            format!("Workspace {}", snap.hypr.active_workspace_id),
        )
    } else {
        let app = if snap.hypr.active_window_app_id.is_empty() {
            "Window".to_string()
        } else {
            snap.hypr.active_window_app_id.clone()
        };
        (app, snap.hypr.active_window_title.clone())
    }
}

pub fn measure_active_window_width(theme: &BarTheme, snap: &BarSnapshot) -> f32 {
    let (top, bot) = active_window_lines(snap);
    let tw = estimate_text_width(&top, theme.fonts.smallest, 0.0);
    let bw = estimate_text_width(&bot, theme.fonts.smaller, 0.0);
    (tw.max(bw) + 12.0).min(280.0).max(60.0)
}

pub fn emit_active_window(
    rect: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    let (top, bot) = active_window_lines(snap);
    let inner = rect.inset(6.0, 4.0, 6.0, 4.0);
    nodes.push(DrawNode::Text {
        rect: Rect::new(inner.x, inner.y + 2.0, inner.w, 12.0),
        text: top,
        style: TextStyle::body(&theme.font_main, theme.fonts.smallest, fg.with_alpha(0.75)).elide(),
    });
    nodes.push(DrawNode::Text {
        rect: Rect::new(inner.x, inner.y + 14.0, inner.w, 14.0),
        text: bot,
        style: TextStyle::body(&theme.font_main, theme.fonts.smaller, fg).elide(),
    });
}

/// Splits `DateTime.time` into `(time_without_ampm, ampm)` matching `ClockWidget.qml`.
pub fn split_clock_ampm(time_str: &str) -> (String, String) {
    let mut time_parts = Vec::new();
    let mut ampm = String::new();
    for part in time_str.split(|c: char| c == ':' || c.is_whitespace()) {
        if part.is_empty() {
            continue;
        }
        if part.eq_ignore_ascii_case("am") || part.eq_ignore_ascii_case("pm") {
            ampm = part.to_string();
        } else {
            time_parts.push(part);
        }
    }
    (time_parts.join(":"), ampm)
}

pub fn measure_clock_width(cfg: &BarConfig, theme: &BarTheme, snap: &BarSnapshot) -> f32 {
    if cfg.corner_style.is_material() {
        let (t, ampm) = split_clock_ampm(&snap.datetime.time_str);
        let date_w = if cfg.time_show_date {
            estimate_text_width(&snap.datetime.long_date, theme.fonts.small, 0.0) + 9.0
        } else {
            0.0
        };
        let time_w = estimate_text_width(&t, theme.fonts.smallie, -0.4) + 16.0;
        let ampm_w = if ampm.is_empty() {
            0.0
        } else {
            estimate_text_width(&ampm, theme.fonts.smaller, 0.0) + 8.0 - 6.0
        };
        date_w + time_w + ampm_w
    } else {
        let txt = if cfg.time_show_date {
            format!("{} • {}", snap.datetime.long_date, snap.datetime.time_str)
        } else {
            snap.datetime.time_str.clone()
        };
        estimate_text_width(&txt, theme.fonts.small, -0.4) + 12.0
    }
}

pub fn emit_clock_widget(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    if cfg.corner_style.is_material() {
        let (t, ampm) = split_clock_ampm(&snap.datetime.time_str);
        let mut x = rect.x;
        if cfg.time_show_date {
            let dw = estimate_text_width(&snap.datetime.long_date, theme.fonts.small, 0.0) + 5.0;
            nodes.push(DrawNode::Text {
                rect: Rect::new(x + 5.0, rect.center_y() - 12.0, dw - 5.0, 24.0),
                text: snap.datetime.long_date.clone(),
                style: TextStyle::body(&theme.font_main, theme.fonts.small, fg),
            });
            x += dw + 4.0;
        }
        let tw = estimate_text_width(&t, theme.fonts.smallie, -0.4) + 16.0;
        let tp = Rect::new(x, rect.center_y() - 12.0, tw, 24.0);
        nodes.push(DrawNode::RoundedRect {
            rect: tp,
            radii: Corners::all(12.0),
            fill: theme.col_primary,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        nodes.push(DrawNode::Text {
            rect: tp,
            text: t,
            style: TextStyle::body(&theme.font_numbers, theme.fonts.smallie, theme.col_on_primary)
                .weight(700)
                .numeric()
                .letter_spacing(-0.4)
                .align(TextAlign::Center),
        });
        if !ampm.is_empty() {
            let aw = estimate_text_width(&ampm, theme.fonts.smaller, 0.0) + 8.0;
            let ap = Rect::new(tp.right() - 10.0, rect.center_y() - 12.0, aw, 24.0);
            nodes.push(DrawNode::RoundedRect {
                rect: ap,
                radii: Corners::all(12.0),
                fill: theme.col_tertiary_container,
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::Text {
                rect: ap,
                text: ampm,
                style: TextStyle::body(&theme.font_main, theme.fonts.smaller, theme.col_primary)
                    .align(TextAlign::Center),
            });
        }
    } else {
        let txt = if cfg.time_show_date {
            format!("{} • {}", snap.datetime.long_date, snap.datetime.time_str)
        } else {
            snap.datetime.time_str.clone()
        };
        nodes.push(DrawNode::Text {
            rect: rect.inset(6.0, 0.0, 6.0, 0.0),
            text: txt,
            style: TextStyle::body(&theme.font_numbers, theme.fonts.small, fg)
                .numeric()
                .letter_spacing(-0.4)
                .align(TextAlign::Center),
        });
    }
    hits.push(HitRegion {
        rect,
        target: HitTarget::ClockWidget,
        z: 4,
    });
}

pub fn measure_divisor_width(cfg: &BarConfig) -> f32 {
    match cfg.divider.style {
        DividerStyle::Rect => 7.0,
        DividerStyle::Dot => 18.0,
        DividerStyle::Space => cfg.divider.spacing.max(0.0),
    }
}

pub fn emit_divisor(rect: Rect, cfg: &BarConfig, theme: &BarTheme, fg: Rgba, nodes: &mut Vec<DrawNode>) {
    match cfg.divider.style {
        DividerStyle::Rect => {
            nodes.push(DrawNode::RoundedRect {
                rect: Rect::new(rect.center_x() - 0.5, rect.center_y() - 12.0, 1.0, 24.0),
                radii: Corners::ZERO,
                fill: fg.with_alpha(0.35),
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
        }
        DividerStyle::Dot => {
            nodes.push(DrawNode::Text {
                rect,
                text: "•".into(),
                style: TextStyle::body(&theme.font_main, theme.fonts.small, fg.with_alpha(0.5))
                    .align(TextAlign::Center),
            });
        }
        DividerStyle::Space => {}
    }
}

pub fn emit_power_button(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    if cfg.corner_style.is_material() {
        let br = Rect::new(rect.center_x() - 16.0, rect.center_y() - 16.0, 32.0, 32.0);
        nodes.push(DrawNode::MaterialShape {
            rect: br,
            shape: MaterialShapeKind::Cookie12Sided,
            fill: theme.col_error_container,
            border_width: 0.0,
            border_color: Rgba::TRANSPARENT,
        });
        nodes.push(DrawNode::Icon {
            rect: br.inset(7.0, 7.0, 7.0, 7.0),
            spec: IconSpec::new("power_settings_new", 18.0, 0.0, theme.col_on_error_container),
        });
    } else {
        let br = Rect::new(rect.center_x() - 11.0, rect.center_y() - 11.0, 22.0, 22.0);
        nodes.push(DrawNode::Icon {
            rect: br.inset(2.0, 2.0, 2.0, 2.0),
            spec: IconSpec::new("power_settings_new", 18.0, 0.0, fg),
        });
    }
    hits.push(HitRegion {
        rect,
        target: HitTarget::PowerButton,
        z: 4,
    });
}

pub fn emit_xkb_indicator(
    rect: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    let code = if snap.hypr.active_xkb_layout.is_empty() {
        "US"
    } else {
        &snap.hypr.active_xkb_layout
    };
    nodes.push(DrawNode::Text {
        rect: rect.inset(4.0, 0.0, 4.0, 0.0),
        text: code.to_string(),
        style: TextStyle::body(&theme.font_main, theme.fonts.small, fg).align(TextAlign::Center),
    });
}

pub fn emit_notification_unread_count(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    let icon_glyph = if snap.notifications.silent {
        "notifications_paused"
    } else {
        "notifications"
    };
    let ir = Rect::new(rect.center_x() - 9.5, rect.center_y() - 9.5, 19.0, 19.0);
    nodes.push(DrawNode::Icon {
        rect: ir,
        spec: IconSpec::new(icon_glyph, 19.0, 0.0, fg),
    });
    if !snap.notifications.silent && snap.notifications.unread > 0 {
        if cfg.notifications_show_unread_count {
            let txt = snap.notifications.unread.min(99).to_string();
            let bw = (estimate_text_width(&txt, 9.0, 0.0) + 6.0).max(14.0);
            let br = Rect::new(ir.right() - bw * 0.5, ir.y - 2.0, bw, 13.0);
            nodes.push(DrawNode::RoundedRect {
                rect: br,
                radii: Corners::all(6.5),
                fill: theme.col_primary,
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
            nodes.push(DrawNode::Text {
                rect: br,
                text: txt,
                style: TextStyle::body(&theme.font_numbers, 9.0, theme.col_on_primary)
                    .numeric()
                    .weight(700)
                    .align(TextAlign::Center),
            });
        } else {
            nodes.push(DrawNode::RoundedRect {
                rect: Rect::new(ir.right() - 4.0, ir.y, 8.0, 8.0),
                radii: Corners::all(4.0),
                fill: theme.col_primary,
                border_width: 0.0,
                border_color: Rgba::TRANSPARENT,
            });
        }
    }
}

pub fn emit_avatar(
    rect: Rect,
    cfg: &BarConfig,
    theme: &BarTheme,
    snap: &BarSnapshot,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let size = if cfg.corner_style.is_material() { 32.0 } else { 24.0 };
    let ar = Rect::new(rect.center_x() - size * 0.5, rect.center_y() - size * 0.5, size, size);
    nodes.push(DrawNode::RoundedRect {
        rect: ar,
        radii: Corners::all(size * 0.5),
        fill: theme.col_primary_container,
        border_width: 0.0,
        border_color: Rgba::TRANSPARENT,
    });
    nodes.push(DrawNode::Image {
        rect: ar,
        source: DynamicIslandState::resolved_avatar_source(snap),
        radii: Corners::all(size * 0.5),
        monochrome: false,
        tint: None,
    });
    hits.push(HitRegion {
        rect,
        target: HitTarget::AvatarWidget,
        z: 4,
    });
}

pub fn emit_live_wallpaper(
    rect: Rect,
    theme: &BarTheme,
    snap: &BarSnapshot,
    hovered: bool,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
    hits: &mut Vec<HitRegion>,
) {
    let icon = if !snap.live_wallpaper.active {
        "motion_photos_off"
    } else if snap.live_wallpaper.paused {
        "motion_photos_paused"
    } else {
        "motion_play"
    };
    let color = if snap.live_wallpaper.paused {
        fg.with_alpha(0.75)
    } else {
        fg
    };
    nodes.push(DrawNode::Icon {
        rect: Rect::new(rect.center_x() - 9.0, rect.center_y() - 9.0, 18.0, 18.0),
        spec: IconSpec::new(icon, 18.0, 0.0, color),
    });
    let tip = PopupToolTipState {
        text: if !snap.live_wallpaper.active {
            "Pick live wallpaper".into()
        } else if snap.live_wallpaper.paused {
            "Resume live wallpaper".into()
        } else {
            "Pause live wallpaper".into()
        },
        hovered,
        extra_visible_condition: hovered,
    };
    tip.emit(rect, theme, nodes);
    hits.push(HitRegion {
        rect,
        target: HitTarget::LiveWallpaperWidget,
        z: 4,
    });
}

pub const VISUALIZER_BAR_COUNT: usize = 20;
pub const VISUALIZER_DOT_SIZE: f32 = 3.0;
pub const VISUALIZER_DOT_SPACING: f32 = 3.0;

pub fn measure_visualizer_width(cfg: &BarConfig) -> f32 {
    VISUALIZER_BAR_COUNT as f32 * (VISUALIZER_DOT_SIZE + VISUALIZER_DOT_SPACING)
        + if cfg.corner_style.is_material() { 16.0 } else { 0.0 }
}

pub fn emit_visualizer(
    rect: Rect,
    _theme: &BarTheme,
    snap: &BarSnapshot,
    mirrored: bool,
    fg: Rgba,
    nodes: &mut Vec<DrawNode>,
) {
    let mut levels = Vec::with_capacity(VISUALIZER_BAR_COUNT);
    for i in 0..VISUALIZER_BAR_COUNT {
        let idx = if mirrored { VISUALIZER_BAR_COUNT - 1 - i } else { i };
        levels.push(snap.visualizer_levels.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0));
    }
    nodes.push(DrawNode::VisualizerBars {
        rect: rect.inset(0.0, rect.h * 0.15, 0.0, rect.h * 0.15),
        levels,
        dot_size: VISUALIZER_DOT_SIZE,
        dot_spacing: VISUALIZER_DOT_SPACING,
        color: fg,
        opacity: if snap.media.is_playing { 0.85 } else { 0.3 },
        mirrored,
    });
}
