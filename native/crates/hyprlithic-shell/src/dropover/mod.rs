//! `quickshell:dropshelf` — Floating drag-and-drop file shelf state machine.
//!
//! Mirrors `modules/ii/dropover/DropShelfPanel.qml`:
//! - Layer-shell namespace `quickshell:dropshelf`, `WlrLayer::Overlay`, width `360px`.
//! - `wl_data_device` `text/uri-list` drop parser (CRLF, comments, percent-decoding).
//! - Pin/remove/clear/open/drag-out items and auto-hide toggle.

#[cfg(test)]
mod tests;

pub const NAMESPACE: &str = "quickshell:dropshelf";
pub const GLASS_NAMESPACE: &str = "hyprlithic-dropshelf";
pub const SHELF_WIDTH: f32 = 360.0;
pub const SHELF_EDGE_MARGIN: f32 = 20.0;

/// Single item stored in the drop shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropShelfItem {
    pub path: String,
    pub file_name: String,
    pub is_dir: bool,
    pub is_image: bool,
    pub pinned: bool,
}

impl DropShelfItem {
    pub fn from_path(path: &str) -> Self {
        let is_dir = path.ends_with('/');
        let trimmed = path.trim_end_matches('/');
        let file_name = trimmed
            .rsplit('/')
            .next()
            .unwrap_or(trimmed)
            .to_string();
        let lower = file_name.to_lowercase();
        let is_image = [".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"]
            .iter()
            .any(|ext| lower.ends_with(ext));
        Self {
            path: path.to_string(),
            file_name,
            is_dir,
            is_image,
            pinned: false,
        }
    }

    pub fn to_file_uri(&self) -> String {
        if self.path.starts_with("file://") {
            self.path.clone()
        } else {
            format!("file://{}", self.path)
        }
    }
}

/// Typed actions emitted by the drop shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropShelfAction {
    Hide,
    OpenItem { path: String },
    CopyUriList { uri_list: String },
    BeginDragOut { uri_list: String },
    ClearCompleted,
}

/// Computed layout descriptor for the floating shelf window.
#[derive(Debug, Clone, PartialEq)]
pub struct DropShelfLayout {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub auto_hide: bool,
    pub item_count: usize,
    pub status_label: String,
}

/// DropOver / DropShelf state machine.
#[derive(Debug, Clone)]
pub struct DropShelfState {
    pub open: bool,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub auto_hide: bool,
    pub items: Vec<DropShelfItem>,
}

impl Default for DropShelfState {
    fn default() -> Self {
        Self {
            open: false,
            anchor_x: 200.0,
            anchor_y: 300.0,
            auto_hide: false,
            items: Vec::new(),
        }
    }
}

impl DropShelfState {
    pub fn open_at(&mut self, x: f32, y: f32) {
        self.anchor_x = x;
        self.anchor_y = y;
        self.open = true;
    }

    pub fn hide(&mut self) -> DropShelfAction {
        self.open = false;
        DropShelfAction::Hide
    }

    pub fn toggle_auto_hide(&mut self) -> bool {
        self.auto_hide = !self.auto_hide;
        self.auto_hide
    }

    /// Add dropped `text/uri-list` payload, deduplicating existing paths. Returns added count.
    pub fn add_uri_list(&mut self, payload: &str) -> usize {
        let mut added = 0;
        for path in parse_uri_list(payload) {
            if !self.items.iter().any(|i| i.path == path) {
                self.items.push(DropShelfItem::from_path(&path));
                added += 1;
            }
        }
        if added > 0 {
            self.open = true;
        }
        added
    }

    pub fn toggle_pin(&mut self, path: &str) -> Option<bool> {
        let item = self.items.iter_mut().find(|i| i.path == path)?;
        item.pinned = !item.pinned;
        Some(item.pinned)
    }

    /// Remove an item by path. Pinned items are refused unless `force` is true.
    pub fn remove_item(&mut self, path: &str, force: bool) -> bool {
        let Some(pos) = self.items.iter().position(|i| i.path == path) else {
            return false;
        };
        if self.items[pos].pinned && !force {
            return false;
        }
        self.items.remove(pos);
        if self.auto_hide && self.items.is_empty() {
            self.open = false;
        }
        true
    }

    /// Clear items (preserves pinned items when `keep_pinned` is true).
    pub fn clear(&mut self, keep_pinned: bool) -> DropShelfAction {
        if keep_pinned {
            self.items.retain(|i| i.pinned);
        } else {
            self.items.clear();
        }
        if self.auto_hide && self.items.is_empty() {
            self.open = false;
        }
        DropShelfAction::ClearCompleted
    }

    pub fn open_item(&self, path: &str) -> Option<DropShelfAction> {
        self.items
            .iter()
            .find(|i| i.path == path)
            .map(|i| DropShelfAction::OpenItem {
                path: i.path.clone(),
            })
    }

    /// Format all items (or a single item) as a CRLF `text/uri-list` payload for drag-out / copy.
    pub fn format_uri_list(&self) -> String {
        self.items
            .iter()
            .map(DropShelfItem::to_file_uri)
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    pub fn copy_all(&self) -> DropShelfAction {
        DropShelfAction::CopyUriList {
            uri_list: self.format_uri_list(),
        }
    }

    pub fn drag_out_item(&self, path: &str) -> Option<DropShelfAction> {
        self.items
            .iter()
            .find(|i| i.path == path)
            .map(|i| DropShelfAction::BeginDragOut {
                uri_list: i.to_file_uri(),
            })
    }

    pub fn build_layout(&self, screen_w: f32, screen_h: f32, est_height: f32) -> DropShelfLayout {
        let max_x = (screen_w - SHELF_WIDTH - SHELF_EDGE_MARGIN).max(SHELF_EDGE_MARGIN);
        let max_y = (screen_h - est_height - SHELF_EDGE_MARGIN).max(SHELF_EDGE_MARGIN);
        let x = (self.anchor_x - SHELF_WIDTH * 0.5).clamp(SHELF_EDGE_MARGIN, max_x);
        let y = (self.anchor_y - est_height - 30.0).clamp(SHELF_EDGE_MARGIN, max_y);
        DropShelfLayout {
            x,
            y,
            width: SHELF_WIDTH,
            auto_hide: self.auto_hide,
            item_count: self.items.len(),
            status_label: format!("{} elements", self.items.len()),
        }
    }
}

/// Parse an RFC 2483 `text/uri-list` payload into local filesystem paths.
pub fn parse_uri_list(payload: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in payload.split(&['\r', '\n'][..]) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let path = if let Some(rest) = line.strip_prefix("file://") {
            let stripped = rest.strip_prefix("localhost").unwrap_or(rest);
            percent_decode(stripped)
        } else {
            line.to_string()
        };
        if !path.is_empty() {
            out.push(path);
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
