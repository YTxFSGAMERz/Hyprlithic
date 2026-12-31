//! Interactive desktop widgets: `todo`, `notes`, and `customText`.

/// Shared size for `TodoWidget` and `NotesWidget` (`2x2`).
pub const FLIP_CARD_WIDTH_PX: f32 = 276.0;
pub const FLIP_CARD_HEIGHT_PX: f32 = 252.0;

/// 8 bundled handwriting TTF font families from `services/Fonts.qml`.
pub const HANDWRITING_FONTS: [&str; 8] = [
    "Caveat",
    "Dancing Script",
    "Pacifico",
    "Indie Flower",
    "Great Vibes",
    "Permanent Marker",
    "Patrick Hand",
    "Kalam",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub id: u64,
    pub content: String,
    pub done: bool,
}

/// `TodoWidget` (`276x252`, `FlipCard` between list & edit).
#[derive(Debug, Clone, Default)]
pub struct TodoWidgetState {
    pub editing: bool,
    pub draft: String,
    pub items: Vec<TodoItem>,
    next_id: u64,
}

impl TodoWidgetState {
    pub fn add_task(&mut self, text: &str) -> Option<u64> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(TodoItem {
            id,
            content: trimmed.to_string(),
            done: false,
        });
        self.draft.clear();
        Some(id)
    }

    pub fn set_done(&mut self, id: u64, done: bool) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.done = done;
            true
        } else {
            false
        }
    }

    pub fn delete_item(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != before
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteItem {
    pub id: u64,
    pub content: String,
}

/// `NotesWidget` (`276x252`, `FlipCard` between list & edit).
#[derive(Debug, Clone, Default)]
pub struct NotesWidgetState {
    pub editing: bool,
    pub active_note_id: Option<u64>,
    pub draft: String,
    pub items: Vec<NoteItem>,
    next_id: u64,
}

impl NotesWidgetState {
    pub fn add_note(&mut self, text: &str) -> Option<u64> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(NoteItem {
            id,
            content: trimmed.to_string(),
        });
        self.draft.clear();
        Some(id)
    }

    pub fn update_note(&mut self, id: u64, text: &str) -> bool {
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id) {
            n.content = text.to_string();
            true
        } else {
            false
        }
    }

    pub fn delete_note(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        if self.active_note_id == Some(id) {
            self.active_note_id = None;
        }
        self.items.len() != before
    }
}

/// `CustomTextWidget` (inline edit, `Ctrl+Enter` save, `Esc` cancel).
#[derive(Debug, Clone)]
pub struct CustomTextWidgetState {
    pub content: String,
    pub draft: String,
    pub editing: bool,
    pub font_family: String,
    pub font_size: f32,
    pub alignment: TextAlign,
    /// Empty string = adaptive `colText`.
    pub color_override: String,
    pub shadow: bool,
}

impl Default for CustomTextWidgetState {
    fn default() -> Self {
        Self {
            content: String::new(),
            draft: String::new(),
            editing: false,
            font_family: "Caveat".to_string(),
            font_size: 72.0,
            alignment: TextAlign::Center,
            color_override: String::new(),
            shadow: true,
        }
    }
}

impl CustomTextWidgetState {
    pub fn set_font_size(&mut self, size: f32) {
        self.font_size = size.clamp(12.0, 400.0);
    }

    pub fn begin_edit(&mut self) {
        self.draft = self.content.clone();
        self.editing = true;
    }

    pub fn commit_edit(&mut self) {
        self.content = self.draft.clone();
        self.editing = false;
    }

    pub fn cancel_edit(&mut self) {
        self.draft.clear();
        self.editing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_notes_and_custom_text_edit_cycle() {
        let mut todo = TodoWidgetState::default();
        let id = todo.add_task("Ship native shell").unwrap();
        assert!(todo.set_done(id, true));
        assert!(todo.items[0].done);
        assert!(todo.delete_item(id));

        let mut notes = NotesWidgetState::default();
        let nid = notes.add_note("First").unwrap();
        assert!(notes.update_note(nid, "Updated"));
        assert_eq!(notes.items[0].content, "Updated");

        let mut txt = CustomTextWidgetState::default();
        assert_eq!(HANDWRITING_FONTS.len(), 8);
        txt.set_font_size(999.0);
        assert_eq!(txt.font_size, 400.0);
        txt.begin_edit();
        txt.draft = "Hello".to_string();
        txt.cancel_edit();
        assert!(txt.content.is_empty());
        txt.begin_edit();
        txt.draft = "Saved".to_string();
        txt.commit_edit();
        assert_eq!(txt.content, "Saved");
    }
}
