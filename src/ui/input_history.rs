//! Input history for command-line navigation
//!
//! Provides up/down arrow navigation through previous inputs,
//! with persistence across sessions.

#![allow(dead_code)] // Methods like search() will be used for Ctrl+R functionality

use std::fs;
use std::path::PathBuf;

/// Maximum number of history entries to keep
const MAX_HISTORY_SIZE: usize = 1000;

/// Input history manager
#[derive(Debug)]
pub struct InputHistory {
    /// All history entries (oldest first)
    entries: Vec<String>,
    /// Current position in history (None = at prompt, editing new input)
    position: Option<usize>,
    /// The current input being edited (saved when navigating history)
    current_input: String,
    /// Path to history file for persistence
    history_file: Option<PathBuf>,
    /// Whether history has been modified and needs saving
    dirty: bool,
}

impl InputHistory {
    /// Create a new empty history
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            position: None,
            current_input: String::new(),
            history_file: None,
            dirty: false,
        }
    }

    /// Create history with file persistence
    pub fn with_file(path: PathBuf) -> Self {
        let mut history = Self::new();
        history.history_file = Some(path.clone());
        history.load_from_file(&path);
        history
    }

    /// Load history from file
    fn load_from_file(&mut self, path: &PathBuf) {
        if let Ok(content) = fs::read_to_string(path) {
            self.entries = content
                .lines()
                .filter(|line| !line.is_empty())
                .map(String::from)
                .collect();

            // Trim to max size, keeping newest
            if self.entries.len() > MAX_HISTORY_SIZE {
                let start = self.entries.len() - MAX_HISTORY_SIZE;
                self.entries = self.entries.drain(start..).collect();
            }
        }
    }

    /// Save history to file
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }

        if let Some(ref path) = self.history_file {
            // Ensure parent directory exists
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }

            let content = self.entries.join("\n");
            if let Err(e) = fs::write(path, content) {
                tracing::warn!(error = %e, "Failed to save history file");
            } else {
                self.dirty = false;
            }
        }
    }

    /// Add a new entry to history
    pub fn add(&mut self, entry: String) {
        if entry.trim().is_empty() {
            return;
        }

        // Don't add duplicates of the most recent entry
        if self.entries.last().map(String::as_str) == Some(entry.as_str()) {
            return;
        }

        self.entries.push(entry);

        // Trim to max size
        if self.entries.len() > MAX_HISTORY_SIZE {
            self.entries.remove(0);
        }

        // Reset navigation state
        self.position = None;
        self.current_input.clear();
        self.dirty = true;
    }

    /// Move up in history (older entries)
    /// Returns the entry to display, or None if at the oldest entry
    pub fn up(&mut self, current_input: &str) -> Option<String> {
        match self.position {
            None => {
                if self.entries.is_empty() {
                    return None;
                }
                // Save current input and move to most recent history entry
                self.current_input = current_input.to_string();
                self.position = Some(self.entries.len() - 1);
                Some(self.entries[self.entries.len() - 1].clone())
            }
            Some(pos) if pos > 0 => {
                // Move to older entry
                self.position = Some(pos - 1);
                Some(self.entries[pos - 1].clone())
            }
            Some(_) => {
                // Already at oldest entry
                None
            }
        }
    }

    /// Move down in history (newer entries)
    /// Returns the entry to display, or None if back at current input
    pub fn down(&mut self) -> Option<String> {
        match self.position {
            None => {
                // Already at current input
                None
            }
            Some(pos) if pos < self.entries.len() - 1 => {
                // Move to newer entry
                self.position = Some(pos + 1);
                Some(self.entries[pos + 1].clone())
            }
            Some(_) => {
                // Move back to current input
                self.position = None;
                Some(self.current_input.clone())
            }
        }
    }

    /// Reset navigation state (e.g., when input is modified)
    pub fn reset_navigation(&mut self) {
        self.position = None;
        self.current_input.clear();
    }

    /// Check if currently navigating history
    pub fn is_navigating(&self) -> bool {
        self.position.is_some()
    }

    /// Get the number of history entries
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if history is empty
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Search history for entries matching a pattern (case-insensitive)
    /// Returns entries from newest to oldest
    pub fn search(&self, pattern: &str) -> Vec<&str> {
        let pattern_lower = pattern.to_lowercase();
        self.entries
            .iter()
            .rev()
            .filter(|entry| entry.to_lowercase().contains(&pattern_lower))
            .map(String::as_str)
            .collect()
    }

    /// Get the default history file path
    pub fn default_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|dir| dir.join("anvil").join("input_history"))
    }
}

impl Default for InputHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for InputHistory {
    fn drop(&mut self) {
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_add_and_navigate() {
        let mut history = InputHistory::new();

        history.add("first".to_string());
        history.add("second".to_string());
        history.add("third".to_string());

        assert_eq!(history.len(), 3);

        // Navigate up (newer to older)
        assert_eq!(history.up("current").as_deref(), Some("third"));
        assert_eq!(history.up("current").as_deref(), Some("second"));
        assert_eq!(history.up("current").as_deref(), Some("first"));
        assert_eq!(history.up("current"), None); // Can't go further back

        // Navigate down (older to newer)
        assert_eq!(history.down().as_deref(), Some("second"));
        assert_eq!(history.down().as_deref(), Some("third"));
        assert_eq!(history.down().as_deref(), Some("current")); // Back to current input
        assert_eq!(history.down(), None); // Can't go further forward
    }

    #[test]
    fn test_no_duplicate_consecutive() {
        let mut history = InputHistory::new();

        history.add("same".to_string());
        history.add("same".to_string());
        history.add("same".to_string());

        assert_eq!(history.len(), 1);
    }

    #[test]
    fn test_empty_not_added() {
        let mut history = InputHistory::new();

        history.add("".to_string());
        history.add("   ".to_string());

        assert!(history.is_empty());
    }

    #[test]
    fn test_persistence() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("history");

        // Create and populate history
        {
            let mut history = InputHistory::with_file(path.clone());
            history.add("first".to_string());
            history.add("second".to_string());
            history.save();
        }

        // Load and verify
        {
            let history = InputHistory::with_file(path);
            assert_eq!(history.len(), 2);
            assert_eq!(history.entries[0], "first");
            assert_eq!(history.entries[1], "second");
        }
    }

    #[test]
    fn test_search() {
        let mut history = InputHistory::new();

        history.add("kubectl get pods".to_string());
        history.add("terraform plan".to_string());
        history.add("kubectl apply -f".to_string());
        history.add("git status".to_string());

        let results = history.search("kubectl");
        assert_eq!(results.len(), 2);
        // Newest first
        assert_eq!(results[0], "kubectl apply -f");
        assert_eq!(results[1], "kubectl get pods");
    }

    #[test]
    fn test_max_size() {
        let mut history = InputHistory::new();

        for i in 0..MAX_HISTORY_SIZE + 100 {
            history.add(format!("entry {i}"));
        }

        assert_eq!(history.len(), MAX_HISTORY_SIZE);
        // Should have kept the newest entries
        assert!(history.entries.last().unwrap().contains(&(MAX_HISTORY_SIZE + 99).to_string()));
    }

    #[test]
    fn test_current_input_preserved() {
        let mut history = InputHistory::new();

        history.add("old".to_string());

        // Start typing something new, then navigate up
        let result = history.up("partial input");
        assert_eq!(result.as_deref(), Some("old"));

        // Navigate back down - should restore partial input
        let result = history.down();
        assert_eq!(result.as_deref(), Some("partial input"));
    }
}
