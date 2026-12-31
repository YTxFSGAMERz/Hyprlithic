//! `quickshell:verticalBar` — Left/right edge vertical bar layout engine.
//!
//! Mirrors `modules/ii/verticalBar/{VerticalBar,VerticalBarContent}.qml`:
//! - Left or right screen edge anchoring (`VerticalBarEdge::Left` / `Right`).
//! - Mirrors active bar widget lists (`top`, `middle`, `bottom`), auto-hiding
//!   `sysTray` when empty.
//! - Computes compact/rotated resource chips, workspace pills, vertical clock
//!   stack, tray group, and power button slots.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:verticalBar";
pub const DEFAULT_BAR_WIDTH: f32 = 42.0;
pub const DEFAULT_SCREEN_ROUNDING: f32 = 16.0;
pub const DEFAULT_GAPS_OUT: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalBarEdge {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalCornerStyle {
    Hug = 0,
    Floating = 1,
    Transparent = 2,
    Material = 3,
    MaterialHug = 4,
    Panel = 5,
    SplitHug = 6,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResourceChip {
    pub label: String,
    pub percent: f32,
    pub rotated_vertical: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePill {
    pub id: i32,
    pub active: bool,
    pub occupied: bool,
    pub urgent: bool,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockStack {
    pub hour: String,
    pub minute: String,
    pub show_date: bool,
    pub date_short: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerticalWidgetSlot {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub paint_material_pill: bool,
    pub mirrored: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerticalBarLayout {
    pub edge: VerticalBarEdge,
    pub visible: bool,
    pub width: f32,
    pub height: f32,
    pub exclusive_zone: f32,
    pub center_only: bool,
    pub top_slots: Vec<VerticalWidgetSlot>,
    pub middle_slots: Vec<VerticalWidgetSlot>,
    pub bottom_slots: Vec<VerticalWidgetSlot>,
    pub resources: Vec<ResourceChip>,
    pub workspaces: Vec<WorkspacePill>,
    pub clock: ClockStack,
    pub tray_count: usize,
    pub has_power_button: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerticalBarAction {
    ToggleBar,
    FocusWorkspace { id: i32 },
    OpenPowerMenu,
    ToggleTray,
}

#[derive(Debug, Clone)]
pub struct VerticalBarState {
    pub open: bool,
    pub edge: VerticalBarEdge,
    pub corner_style: VerticalCornerStyle,
    pub bar_width: f32,
    pub gaps_out: f32,
    pub auto_hide: bool,
    pub push_windows: bool,
    pub hovered: bool,
    pub super_show: bool,
    pub top_widgets: Vec<String>,
    pub middle_widgets: Vec<String>,
    pub bottom_widgets: Vec<String>,
    pub tray_count: usize,
    pub resources: Vec<ResourceChip>,
    pub workspaces: Vec<WorkspacePill>,
    pub clock: ClockStack,
}

impl Default for VerticalBarState {
    fn default() -> Self {
        Self {
            open: true,
            edge: VerticalBarEdge::Left,
            corner_style: VerticalCornerStyle::Hug,
            bar_width: DEFAULT_BAR_WIDTH,
            gaps_out: DEFAULT_GAPS_OUT,
            auto_hide: false,
            push_windows: true,
            hovered: false,
            super_show: false,
            top_widgets: vec![
                "leftSidebarButton".to_string(),
                "workspaces".to_string(),
            ],
            middle_widgets: vec!["clock".to_string()],
            bottom_widgets: vec![
                "resources".to_string(),
                "sysTray".to_string(),
                "powerButton".to_string(),
            ],
            tray_count: 0,
            resources: vec![
                ResourceChip {
                    label: "CPU".to_string(),
                    percent: 0.0,
                    rotated_vertical: true,
                },
                ResourceChip {
                    label: "RAM".to_string(),
                    percent: 0.0,
                    rotated_vertical: true,
                },
            ],
            workspaces: (1..=5)
                .map(|id| WorkspacePill {
                    id,
                    active: id == 1,
                    occupied: id == 1,
                    urgent: false,
                    height: if id == 1 { 26 } else { 14 },
                })
                .collect(),
            clock: ClockStack {
                hour: "12".to_string(),
                minute: "00".to_string(),
                show_date: false,
                date_short: "Jan 01".to_string(),
            },
        }
    }
}

impl VerticalBarState {
    pub fn should_paint_material_pill(&self, name: &str) -> bool {
        if !matches!(
            self.corner_style,
            VerticalCornerStyle::Material | VerticalCornerStyle::MaterialHug
        ) {
            return false;
        }
        !matches!(
            name,
            "workspaces"
                | "divisor"
                | "powerButton"
                | "media"
                | "docktoPanel"
                | "leftSidebarButton"
                | "dynamicIsland"
                | "avatar"
        )
    }

    pub fn effective_widgets(&self, raw: &[String]) -> Vec<String> {
        raw.iter()
            .filter(|name| self.tray_count > 0 || name.as_str() != "sysTray")
            .cloned()
            .collect()
    }

    pub fn widget_height_hint(&self, name: &str) -> f32 {
        match name {
            "workspaces" => (self.workspaces.len() as f32 * 18.0).max(40.0),
            "clock" => {
                if self.clock.show_date {
                    68.0
                } else {
                    48.0
                }
            }
            "resources" => (self.resources.len() as f32 * 30.0).max(32.0),
            "sysTray" => (self.tray_count as f32 * 24.0).max(24.0),
            "powerButton" | "leftSidebarButton" => 32.0,
            _ => 36.0,
        }
    }

    pub fn exclusive_zone(&self) -> f32 {
        let must_show = self.hovered || self.super_show;
        if self.auto_hide && (!must_show || !self.push_windows) {
            return 0.0;
        }
        self.bar_width
            + match self.corner_style {
                VerticalCornerStyle::Floating | VerticalCornerStyle::Material => self.gaps_out,
                _ => 0.0,
            }
    }

    pub fn layout(&self, screen_height: f32) -> VerticalBarLayout {
        let top_list = self.effective_widgets(&self.top_widgets);
        let mid_list = self.effective_widgets(&self.middle_widgets);
        let bot_list = self.effective_widgets(&self.bottom_widgets);

        let use_tabs = matches!(
            self.corner_style,
            VerticalCornerStyle::Material
                | VerticalCornerStyle::MaterialHug
                | VerticalCornerStyle::SplitHug
        );
        let center_only = !use_tabs && top_list.is_empty() && bot_list.is_empty();
        let x = match self.corner_style {
            VerticalCornerStyle::Floating => self.gaps_out,
            _ => 0.0,
        };
        let spacing = 4.0;

        let mut top_slots = Vec::new();
        let mut cursor_y = 10.0;
        let mut vis_count = 0usize;
        for name in &top_list {
            let h = self.widget_height_hint(name);
            let mirrored = if name == "visualizer" {
                vis_count += 1;
                (vis_count - 1) % 2 == 1
            } else {
                false
            };
            top_slots.push(VerticalWidgetSlot {
                name: name.clone(),
                x,
                y: cursor_y,
                width: self.bar_width,
                height: h,
                paint_material_pill: self.should_paint_material_pill(name),
                mirrored,
            });
            cursor_y += h + spacing;
        }

        let mid_total: f32 = mid_list
            .iter()
            .map(|n| self.widget_height_hint(n))
            .sum::<f32>()
            + mid_list.len().saturating_sub(1) as f32 * spacing;
        let mut mid_y = ((screen_height - mid_total) / 2.0).max(0.0);
        let mut middle_slots = Vec::new();
        for name in &mid_list {
            let h = self.widget_height_hint(name);
            middle_slots.push(VerticalWidgetSlot {
                name: name.clone(),
                x,
                y: mid_y,
                width: self.bar_width,
                height: h,
                paint_material_pill: self.should_paint_material_pill(name),
                mirrored: false,
            });
            mid_y += h + spacing;
        }

        let bot_total: f32 = bot_list
            .iter()
            .map(|n| self.widget_height_hint(n))
            .sum::<f32>()
            + bot_list.len().saturating_sub(1) as f32 * spacing;
        let mut bot_y = (screen_height - 10.0 - bot_total).max(0.0);
        let mut bottom_slots = Vec::new();
        for name in &bot_list {
            let h = self.widget_height_hint(name);
            bottom_slots.push(VerticalWidgetSlot {
                name: name.clone(),
                x,
                y: bot_y,
                width: self.bar_width,
                height: h,
                paint_material_pill: self.should_paint_material_pill(name),
                mirrored: false,
            });
            bot_y += h + spacing;
        }

        let has_power_button = top_list.iter().chain(&mid_list).chain(&bot_list).any(|w| w == "powerButton");

        VerticalBarLayout {
            edge: self.edge,
            visible: self.open,
            width: self.bar_width,
            height: screen_height,
            exclusive_zone: self.exclusive_zone(),
            center_only,
            top_slots,
            middle_slots,
            bottom_slots,
            resources: self.resources.clone(),
            workspaces: self.workspaces.clone(),
            clock: self.clock.clone(),
            tray_count: self.tray_count,
            has_power_button,
        }
    }
}
