#![allow(dead_code, unused_imports)]
//! `quickshell:overview` — Overview & unified Launcher state machine.
//!
//! Mirrors `modules/ii/overview/{Overview,OverviewWidget,OverviewWindow,SearchWidget,ClipboardPopover}.qml`:
//! - Layer-shell namespace `quickshell:overview`, `WlrLayer::Top`.
//! - Workspace grid (`rows * columns`, optional `order_bottom_up` / `order_right_left`).
//! - Window cards with focus, move, close, and drag-between-workspaces.
//! - Unified search via `search::SearchIndex`.
//! - IPC shortcuts: `overviewWorkspacesToggle`, `overviewClipboardToggle`,
//!   `overviewEmojiToggle`, `overviewSymbolsToggle`, `searchToggle`.

pub mod search;

#[cfg(test)]
mod tests;

pub use search::{
    AppEntry, CliphistEntry, CommandEntry, EmojiEntry, MaterialSymbolEntry, SearchIndex,
    SearchMode, SearchPrefixes, SearchResult, SearchResultKind, WebappEntry, eval_math,
    format_number, fuzzy_score, try_unit_conversion,
};

pub const NAMESPACE: &str = "quickshell:overview";
pub const GLASS_NAMESPACE: &str = "hyprlithic-overview";
pub const LAYER_TOP: u32 = 2;
pub const DEFAULT_ROWS: usize = 2;
pub const DEFAULT_COLS: usize = 5;
pub const DEFAULT_SCALE: f32 = 0.18;
pub const DEFAULT_WORKSPACE_SPACING: f32 = 5.0;
pub const DEFAULT_SEARCH_LIMIT: usize = 15;
pub const ELEVATION_MARGIN: f32 = 10.0;
pub const MAX_WORKSPACE_ID: i32 = 100;

/// Simple floating-point rectangle descriptor for layout/rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverviewRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl OverviewRect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Overview configuration mirroring `Config.options.overview`.
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewConfig {
    pub enable: bool,
    pub rows: usize,
    pub columns: usize,
    pub scale: f32,
    pub order_bottom_up: bool,
    pub order_right_left: bool,
    pub workspace_spacing: f32,
    pub result_limit: usize,
    pub clipboard_preview_popup: bool,
}

impl Default for OverviewConfig {
    fn default() -> Self {
        Self {
            enable: true,
            rows: DEFAULT_ROWS,
            columns: DEFAULT_COLS,
            scale: DEFAULT_SCALE,
            order_bottom_up: false,
            order_right_left: false,
            workspace_spacing: DEFAULT_WORKSPACE_SPACING,
            result_limit: DEFAULT_SEARCH_LIMIT,
            clipboard_preview_popup: true,
        }
    }
}

/// Window snapshot used by the overview grid.
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewWindow {
    pub address: String,
    pub workspace_id: i32,
    pub title: String,
    pub class: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub floating: bool,
    pub fullscreen: bool,
    pub monitor_id: i32,
}

/// Computed layout descriptor for a workspace cell.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceCellLayout {
    pub workspace_id: i32,
    pub row: usize,
    pub col: usize,
    pub rect: OverviewRect,
    pub is_active: bool,
    pub is_drag_target: bool,
}

/// Computed layout descriptor for a window card inside the overview.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowCardLayout {
    pub address: String,
    pub workspace_id: i32,
    pub title: String,
    pub class: String,
    pub rect: OverviewRect,
    pub floating: bool,
    pub fullscreen: bool,
    pub is_dragging: bool,
    pub z_order: i32,
}

/// Complete overview layout descriptor emitted for rendering/hit-testing.
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewLayout {
    pub show_workspace_grid: bool,
    pub show_search_results: bool,
    pub search_query: String,
    pub search_mode: SearchMode,
    pub selected_result_index: usize,
    pub workspaces: Vec<WorkspaceCellLayout>,
    pub windows: Vec<WindowCardLayout>,
    pub results: Vec<SearchResult>,
    pub board_rect: OverviewRect,
}

/// Typed actions emitted by the overview module for the shell runtime to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverviewAction {
    Close,
    FocusWorkspace { workspace_id: i32 },
    SwitchWorkspaceRelative { delta: i32 },
    FocusWindow { address: String },
    CloseWindow { address: String },
    MoveWindow { address: String, target_workspace: i32, follow: bool },
    LaunchApp { desktop_id: String, exec: String },
    CopyText { text: String },
    PasteClipboardEntry { entry_id: String },
    DeleteClipboardEntry { entry_id: String },
    WipeClipboard,
    RunShellCommand { command: String },
    OpenUrl { url: String },
    RunBuiltinCommand { id: String },
    OpenWebapp { id: String, url: String },
}

/// Active drag-between-workspaces state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragState {
    pub window_address: String,
    pub from_workspace: i32,
    pub target_workspace: Option<i32>,
}

/// Overview & launcher state machine.
#[derive(Debug, Clone)]
pub struct OverviewState {
    pub open: bool,
    pub dont_auto_cancel_search: bool,
    pub searching_text: String,
    pub selected_result_index: usize,
    pub active_workspace_id: i32,
    pub monitor_width: f32,
    pub monitor_height: f32,
    pub monitor_origin_x: f32,
    pub monitor_origin_y: f32,
    pub reserved: [f32; 4], // left, top, right, bottom
    pub config: OverviewConfig,
    pub windows: Vec<OverviewWindow>,
    pub search_index: SearchIndex,
    pub cached_results: Vec<SearchResult>,
    pub drag: Option<DragState>,
}

impl Default for OverviewState {
    fn default() -> Self {
        Self {
            open: false,
            dont_auto_cancel_search: false,
            searching_text: String::new(),
            selected_result_index: 0,
            active_workspace_id: 1,
            monitor_width: 1920.0,
            monitor_height: 1080.0,
            monitor_origin_x: 0.0,
            monitor_origin_y: 0.0,
            reserved: [0.0, 44.0, 0.0, 0.0],
            config: OverviewConfig::default(),
            windows: Vec::new(),
            search_index: SearchIndex::with_defaults(),
            cached_results: Vec::new(),
            drag: None,
        }
    }
}

impl OverviewState {
    pub fn workspaces_shown(&self) -> usize {
        self.config.rows.max(1) * self.config.columns.max(1)
    }

    /// Clamped active workspace ID (avoids lock-screen temp workspace leaking into UI).
    pub fn effective_active_workspace_id(&self) -> i32 {
        self.active_workspace_id.clamp(1, MAX_WORKSPACE_ID)
    }

    /// 0-indexed workspace group page.
    pub fn workspace_group(&self) -> i32 {
        let shown = self.workspaces_shown() as i32;
        (self.effective_active_workspace_id() - 1) / shown
    }

    /// 0-indexed row for a 1-indexed workspace ID.
    pub fn workspace_row(&self, ws: i32) -> usize {
        let cols = self.config.columns.max(1);
        let rows = self.config.rows.max(1);
        let normal_row = (((ws.max(1) - 1) as usize) / cols) % rows;
        if self.config.order_bottom_up {
            rows - normal_row - 1
        } else {
            normal_row
        }
    }

    /// 0-indexed column for a 1-indexed workspace ID.
    pub fn workspace_col(&self, ws: i32) -> usize {
        let cols = self.config.columns.max(1);
        let normal_col = ((ws.max(1) - 1) as usize) % cols;
        if self.config.order_right_left {
            cols - normal_col - 1
        } else {
            normal_col
        }
    }

    /// 1-indexed workspace ID located in grid cell `(row, col)` of the current group.
    pub fn workspace_in_cell(&self, row: usize, col: usize) -> i32 {
        let rows = self.config.rows.max(1);
        let cols = self.config.columns.max(1);
        let r = if self.config.order_bottom_up {
            rows - row - 1
        } else {
            row
        };
        let c = if self.config.order_right_left {
            cols - col - 1
        } else {
            col
        };
        let offset = (r * cols + c + 1) as i32;
        self.workspace_group() * (self.workspaces_shown() as i32) + offset
    }

    /// `overviewWorkspacesToggle` / `searchToggle`.
    pub fn toggle_workspaces(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            if !self.dont_auto_cancel_search {
                self.set_query("");
            }
        }
    }

    /// `overviewClipboardToggle`.
    pub fn toggle_clipboard(&mut self) {
        let prefix = self.search_index.prefixes.clipboard.clone();
        self.toggle_prefix_mode(&prefix);
    }

    /// `overviewEmojiToggle`.
    pub fn toggle_emojis(&mut self) {
        let prefix = self.search_index.prefixes.emojis.clone();
        self.toggle_prefix_mode(&prefix);
    }

    /// `overviewSymbolsToggle`.
    pub fn toggle_symbols(&mut self) {
        let prefix = self.search_index.prefixes.symbols.clone();
        self.toggle_prefix_mode(&prefix);
    }

    fn toggle_prefix_mode(&mut self, prefix: &str) {
        if self.open && self.dont_auto_cancel_search && self.searching_text.starts_with(prefix) {
            self.close();
            return;
        }
        self.dont_auto_cancel_search = true;
        self.open = true;
        self.set_query(prefix);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.dont_auto_cancel_search = false;
        self.drag = None;
        self.searching_text.clear();
        self.cached_results.clear();
        self.selected_result_index = 0;
    }

    /// Update the query text and refresh cached search results.
    pub fn set_query(&mut self, query: &str) {
        self.searching_text = query.to_string();
        self.refresh_results();
        self.selected_result_index = 0;
    }

    pub fn refresh_results(&mut self) {
        self.cached_results = self
            .search_index
            .search(&self.searching_text, self.config.result_limit);
        if self.selected_result_index >= self.cached_results.len() {
            self.selected_result_index = self.cached_results.len().saturating_sub(1);
        }
    }

    pub fn move_result_selection(&mut self, delta: i32) {
        if self.cached_results.is_empty() {
            self.selected_result_index = 0;
            return;
        }
        let max_idx = self.cached_results.len() as i32 - 1;
        let next = (self.selected_result_index as i32 + delta).clamp(0, max_idx);
        self.selected_result_index = next as usize;
    }

    /// Handle Escape / Left / Right / Up / Down / Enter keys.
    pub fn handle_key(&mut self, key: &str) -> Option<OverviewAction> {
        if !self.open {
            return None;
        }
        match key {
            "Escape" => {
                self.close();
                Some(OverviewAction::Close)
            }
            "Left" if self.searching_text.is_empty() => {
                Some(OverviewAction::SwitchWorkspaceRelative { delta: -1 })
            }
            "Right" if self.searching_text.is_empty() => {
                Some(OverviewAction::SwitchWorkspaceRelative { delta: 1 })
            }
            "Up" if !self.searching_text.is_empty() => {
                self.move_result_selection(-1);
                None
            }
            "Down" if !self.searching_text.is_empty() => {
                self.move_result_selection(1);
                None
            }
            "Return" | "Enter" if !self.searching_text.is_empty() => self.activate_selected(),
            _ => None,
        }
    }

    /// Activate the currently highlighted search result.
    pub fn activate_selected(&mut self) -> Option<OverviewAction> {
        let result = self.cached_results.get(self.selected_result_index)?.clone();
        let action = match result.kind {
            SearchResultKind::App { desktop_id, exec } => {
                self.close();
                OverviewAction::LaunchApp { desktop_id, exec }
            }
            SearchResultKind::Calculator { value, .. }
            | SearchResultKind::UnitConversion { value, .. } => {
                self.close();
                OverviewAction::CopyText { text: value }
            }
            SearchResultKind::ShellCommand { command } => {
                self.close();
                OverviewAction::RunShellCommand { command }
            }
            SearchResultKind::WebSearch { url, .. } => {
                self.close();
                OverviewAction::OpenUrl { url }
            }
            SearchResultKind::Command { id } => {
                self.close();
                if id == "clipwipe" {
                    OverviewAction::WipeClipboard
                } else {
                    OverviewAction::RunBuiltinCommand { id }
                }
            }
            SearchResultKind::Clipboard { entry_id, .. } => {
                self.close();
                OverviewAction::PasteClipboardEntry { entry_id }
            }
            SearchResultKind::Emoji { glyph, .. } => {
                self.search_index.record_recent_emoji(&glyph);
                self.close();
                OverviewAction::CopyText { text: glyph }
            }
            SearchResultKind::Webapp { id, url } => {
                self.close();
                OverviewAction::OpenWebapp { id, url }
            }
            SearchResultKind::MaterialSymbol { name } => {
                self.close();
                OverviewAction::CopyText { text: name }
            }
        };
        Some(action)
    }

    /// Begin dragging a window card between workspaces.
    pub fn begin_drag(&mut self, window_address: &str) -> bool {
        let Some(win) = self.windows.iter().find(|w| w.address == window_address) else {
            return false;
        };
        self.drag = Some(DragState {
            window_address: win.address.clone(),
            from_workspace: win.workspace_id,
            target_workspace: None,
        });
        true
    }

    /// Update hovered target workspace while dragging.
    pub fn hover_drag_workspace(&mut self, workspace_id: Option<i32>) {
        if let Some(drag) = &mut self.drag {
            drag.target_workspace = workspace_id;
        }
    }

    /// Complete a drag operation; emits `MoveWindow` and updates local state if moved.
    pub fn end_drag(&mut self, follow: bool) -> Option<OverviewAction> {
        let drag = self.drag.take()?;
        let target = drag.target_workspace?;
        if target == drag.from_workspace || target < 1 {
            return None;
        }
        if let Some(win) = self
            .windows
            .iter_mut()
            .find(|w| w.address == drag.window_address)
        {
            win.workspace_id = target;
        }
        Some(OverviewAction::MoveWindow {
            address: drag.window_address,
            target_workspace: target,
            follow,
        })
    }

    pub fn focus_workspace(&mut self, workspace_id: i32) -> OverviewAction {
        self.active_workspace_id = workspace_id.clamp(1, MAX_WORKSPACE_ID);
        self.close();
        OverviewAction::FocusWorkspace {
            workspace_id: self.active_workspace_id,
        }
    }

    pub fn focus_window(&mut self, address: &str) -> OverviewAction {
        self.close();
        OverviewAction::FocusWindow {
            address: address.to_string(),
        }
    }

    pub fn close_window(&mut self, address: &str) -> OverviewAction {
        self.windows.retain(|w| w.address != address);
        OverviewAction::CloseWindow {
            address: address.to_string(),
        }
    }

    /// Compute workspace cell dimensions inside the overview grid.
    pub fn workspace_cell_size(&self) -> (f32, f32) {
        let usable_w = (self.monitor_width - self.reserved[0] - self.reserved[2]).max(100.0);
        let usable_h = (self.monitor_height - self.reserved[1] - self.reserved[3]).max(100.0);
        (usable_w * self.config.scale, usable_h * self.config.scale)
    }

    /// Build the full layout descriptor for rendering and hit-testing.
    pub fn build_layout(&self) -> OverviewLayout {
        let (cell_w, cell_h) = self.workspace_cell_size();
        let rows = self.config.rows.max(1);
        let cols = self.config.columns.max(1);
        let spacing = self.config.workspace_spacing;
        let pad = 10.0;

        let grid_w = cols as f32 * cell_w + (cols.saturating_sub(1)) as f32 * spacing;
        let grid_h = rows as f32 * cell_h + (rows.saturating_sub(1)) as f32 * spacing;
        let board_rect = OverviewRect {
            x: 0.0,
            y: 0.0,
            w: grid_w + pad * 2.0,
            h: grid_h + pad * 2.0,
        };

        let active_ws = self.effective_active_workspace_id();
        let drag_target = self.drag.as_ref().and_then(|d| d.target_workspace);
        let mut workspaces = Vec::with_capacity(rows * cols);
        for r in 0..rows {
            for c in 0..cols {
                let ws_id = self.workspace_in_cell(r, c);
                workspaces.push(WorkspaceCellLayout {
                    workspace_id: ws_id,
                    row: r,
                    col: c,
                    rect: OverviewRect {
                        x: pad + c as f32 * (cell_w + spacing),
                        y: pad + r as f32 * (cell_h + spacing),
                        w: cell_w,
                        h: cell_h,
                    },
                    is_active: ws_id == active_ws,
                    is_drag_target: drag_target == Some(ws_id),
                });
            }
        }

        let group_start = self.workspace_group() * (self.workspaces_shown() as i32) + 1;
        let group_end = group_start + (self.workspaces_shown() as i32) - 1;
        let mut windows = Vec::new();
        for win in &self.windows {
            if win.workspace_id < group_start || win.workspace_id > group_end {
                continue;
            }
            let r = self.workspace_row(win.workspace_id);
            let c = self.workspace_col(win.workspace_id);
            let ox = pad + c as f32 * (cell_w + spacing);
            let oy = pad + r as f32 * (cell_h + spacing);
            let wx = ((win.x - self.monitor_origin_x - self.reserved[0]) * self.config.scale)
                .max(0.0);
            let wy = ((win.y - self.monitor_origin_y - self.reserved[1]) * self.config.scale)
                .max(0.0);
            let ww = (win.w * self.config.scale).clamp(8.0, cell_w);
            let wh = (win.h * self.config.scale).clamp(8.0, cell_h);
            let is_dragging = self
                .drag
                .as_ref()
                .is_some_and(|d| d.window_address == win.address);
            let z_order = if is_dragging {
                99_999
            } else {
                1 + i32::from(win.floating) + i32::from(win.fullscreen) * 2
            };
            windows.push(WindowCardLayout {
                address: win.address.clone(),
                workspace_id: win.workspace_id,
                title: win.title.clone(),
                class: win.class.clone(),
                rect: OverviewRect {
                    x: ox + wx,
                    y: oy + wy,
                    w: ww,
                    h: wh,
                },
                floating: win.floating,
                fullscreen: win.fullscreen,
                is_dragging,
                z_order,
            });
        }
        windows.sort_by_key(|w| w.z_order);

        let (search_mode, _) = self.search_index.parse_query(&self.searching_text);
        let show_results = !self.searching_text.is_empty();
        OverviewLayout {
            show_workspace_grid: self.config.enable && !show_results,
            show_search_results: show_results,
            search_query: self.searching_text.clone(),
            search_mode,
            selected_result_index: self.selected_result_index,
            workspaces,
            windows,
            results: self.cached_results.clone(),
            board_rect,
        }
    }

    /// Hit-test a pointer position against workspace cells.
    pub fn hit_test_workspace(&self, px: f32, py: f32) -> Option<i32> {
        let layout = self.build_layout();
        layout
            .workspaces
            .iter()
            .find(|cell| cell.rect.contains(px, py))
            .map(|cell| cell.workspace_id)
    }
}
