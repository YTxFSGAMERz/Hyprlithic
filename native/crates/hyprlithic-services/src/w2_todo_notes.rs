use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::util::{atomic_write_file, now_unix_ms, xdg_data_home};

static NOTE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Matches `Todo.qml` item schema (`{ "content": string, "done": bool }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub content: String,
    pub done: bool,
}

/// Matches `Notes.qml` item schema (`{ "id", "content", "attachments", "createdAt" }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: String,
    pub content: String,
    #[serde(default)]
    pub attachments: Vec<String>,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
}

/// Returns `~/.local/state/quickshell/user/todo.json` (respecting `$XDG_STATE_HOME`).
pub fn default_todo_path() -> PathBuf {
    xdg_state_home().join("quickshell/user/todo.json")
}

/// Returns `~/.local/state/quickshell/user/notes.json` (respecting `$XDG_STATE_HOME`).
pub fn default_notes_path() -> PathBuf {
    xdg_state_home().join("quickshell/user/notes.json")
}

fn xdg_state_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join(".local/state");
    }
    xdg_data_home()
}

/// Persistent atomic JSON store for `Todo.qml`.
#[derive(Debug, Clone)]
pub struct TodoStore {
    pub path: PathBuf,
    pub items: Vec<TodoItem>,
}

impl TodoStore {
    pub fn load(path: &Path) -> Self {
        let items = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<TodoItem>>(&s).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            items,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_vec(&self.items).map_err(|e| e.to_string())?;
        atomic_write_file(&self.path, &json, 0o644).map_err(|e| e.to_string())
    }

    pub fn add_task(&mut self, desc: &str) -> Result<(), String> {
        self.items.push(TodoItem {
            content: desc.to_string(),
            done: false,
        });
        self.save()
    }

    pub fn mark_done(&mut self, index: usize) -> Result<(), String> {
        if let Some(item) = self.items.get_mut(index) {
            item.done = true;
            return self.save();
        }
        Ok(())
    }

    pub fn mark_unfinished(&mut self, index: usize) -> Result<(), String> {
        if let Some(item) = self.items.get_mut(index) {
            item.done = false;
            return self.save();
        }
        Ok(())
    }

    pub fn delete_item(&mut self, index: usize) -> Result<(), String> {
        if index < self.items.len() {
            self.items.remove(index);
            return self.save();
        }
        Ok(())
    }

    pub fn refresh(&mut self) {
        *self = Self::load(&self.path);
    }
}

/// Persistent atomic JSON store for `Notes.qml`.
#[derive(Debug, Clone)]
pub struct NotesStore {
    pub path: PathBuf,
    pub items: Vec<NoteItem>,
}

impl NotesStore {
    pub fn load(path: &Path) -> Self {
        let items = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<NoteItem>>(&s).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            items,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_vec(&self.items).map_err(|e| e.to_string())?;
        atomic_write_file(&self.path, &json, 0o644).map_err(|e| e.to_string())
    }

    pub fn add_note(&mut self, content: &str, attachments: Vec<String>) -> Result<String, String> {
        let now = now_unix_ms();
        let seq = NOTE_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("{now}-{seq}");
        self.items.push(NoteItem {
            id: id.clone(),
            content: content.to_string(),
            attachments,
            created_at: now,
        });
        self.save()?;
        Ok(id)
    }

    pub fn update_note(
        &mut self,
        id: &str,
        content: &str,
        attachments: Option<Vec<String>>,
    ) -> Result<bool, String> {
        let Some(note) = self.items.iter_mut().find(|n| n.id == id) else {
            return Ok(false);
        };
        note.content = content.to_string();
        if let Some(att) = attachments {
            note.attachments = att;
        }
        self.save()?;
        Ok(true)
    }

    pub fn delete_note(&mut self, id: &str) -> Result<bool, String> {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        if self.items.len() != before {
            self.save()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn refresh(&mut self) {
        *self = Self::load(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestTempDir;

    #[test]
    fn todo_and_notes_roundtrip_atomic() {
        let dir = TestTempDir::new("hl-todo-notes");
        let todo_path = dir.path.join("todo.json");
        let notes_path = dir.path.join("notes.json");

        let mut todo = TodoStore::load(&todo_path);
        todo.add_task("Ship Wave 2").unwrap();
        todo.mark_done(0).unwrap();
        let todo2 = TodoStore::load(&todo_path);
        assert_eq!(todo2.items.len(), 1);
        assert!(todo2.items[0].done);
        let raw_todo = fs::read_to_string(&todo_path).unwrap();
        assert!(raw_todo.contains(r#""content":"Ship Wave 2""#));
        assert!(raw_todo.contains(r#""done":true"#));

        let mut notes = NotesStore::load(&notes_path);
        let id = notes.add_note("Quick thought", vec!["/tmp/a.png".into()]).unwrap();
        notes.update_note(&id, "Updated thought", None).unwrap();
        let notes2 = NotesStore::load(&notes_path);
        assert_eq!(notes2.items.len(), 1);
        assert_eq!(notes2.items[0].content, "Updated thought");
        let raw_notes = fs::read_to_string(&notes_path).unwrap();
        assert!(raw_notes.contains(r#""createdAt":"#));
    }
}
