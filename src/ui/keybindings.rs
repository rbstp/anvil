//! Keybinding configuration for the TUI
//!
//! Allows customization of keyboard shortcuts through configuration.

#![allow(dead_code)] // Many methods will be used when fully integrated

use crossterm::event::{KeyCode, KeyModifiers};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// Action that can be triggered by a keybinding
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Send the current message
    Send,
    /// Insert a newline in the input
    NewLine,
    /// Quit the application
    Quit,
    /// Clear the screen/conversation
    Clear,
    /// Scroll up one page
    ScrollUp,
    /// Scroll down one page
    ScrollDown,
    /// Scroll up one line
    ScrollLineUp,
    /// Scroll down one line
    ScrollLineDown,
    /// Navigate up in input history
    HistoryUp,
    /// Navigate down in input history
    HistoryDown,
    /// Clear the current input
    ClearInput,
    /// Toggle help
    Help,
    /// Cancel current operation
    Cancel,
    /// Confirm (yes)
    Confirm,
    /// Reject (no)
    Reject,
}

/// A key combination (key + modifiers)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyBinding {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyBinding {
    pub fn new(code: KeyCode, modifiers: KeyModifiers) -> Self {
        Self { code, modifiers }
    }

    pub fn simple(code: KeyCode) -> Self {
        Self::new(code, KeyModifiers::NONE)
    }

    pub fn ctrl(code: KeyCode) -> Self {
        Self::new(code, KeyModifiers::CONTROL)
    }

    pub fn shift(code: KeyCode) -> Self {
        Self::new(code, KeyModifiers::SHIFT)
    }

    pub fn matches(&self, code: KeyCode, modifiers: KeyModifiers) -> bool {
        self.code == code && self.modifiers == modifiers
    }
}

/// Serializable keybinding representation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBindingConfig {
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

impl KeyBindingConfig {
    pub fn to_keybinding(&self) -> Option<KeyBinding> {
        let code = parse_key_code(&self.key)?;
        let mut modifiers = KeyModifiers::NONE;
        if self.ctrl {
            modifiers |= KeyModifiers::CONTROL;
        }
        if self.shift {
            modifiers |= KeyModifiers::SHIFT;
        }
        if self.alt {
            modifiers |= KeyModifiers::ALT;
        }
        Some(KeyBinding::new(code, modifiers))
    }
}

/// Parse a key name to KeyCode
fn parse_key_code(key: &str) -> Option<KeyCode> {
    match key.to_lowercase().as_str() {
        "enter" | "return" => Some(KeyCode::Enter),
        "esc" | "escape" => Some(KeyCode::Esc),
        "backspace" => Some(KeyCode::Backspace),
        "tab" => Some(KeyCode::Tab),
        "space" => Some(KeyCode::Char(' ')),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        "left" => Some(KeyCode::Left),
        "right" => Some(KeyCode::Right),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pageup" => Some(KeyCode::PageUp),
        "pagedown" => Some(KeyCode::PageDown),
        "insert" => Some(KeyCode::Insert),
        "delete" => Some(KeyCode::Delete),
        "f1" => Some(KeyCode::F(1)),
        "f2" => Some(KeyCode::F(2)),
        "f3" => Some(KeyCode::F(3)),
        "f4" => Some(KeyCode::F(4)),
        "f5" => Some(KeyCode::F(5)),
        "f6" => Some(KeyCode::F(6)),
        "f7" => Some(KeyCode::F(7)),
        "f8" => Some(KeyCode::F(8)),
        "f9" => Some(KeyCode::F(9)),
        "f10" => Some(KeyCode::F(10)),
        "f11" => Some(KeyCode::F(11)),
        "f12" => Some(KeyCode::F(12)),
        s if s.len() == 1 => s.chars().next().map(KeyCode::Char),
        _ => None,
    }
}

/// Keybindings manager
#[derive(Debug, Clone)]
pub struct Keybindings {
    bindings: HashMap<KeyBinding, Action>,
}

impl Default for Keybindings {
    fn default() -> Self {
        let mut bindings = HashMap::new();

        // Default keybindings
        bindings.insert(KeyBinding::simple(KeyCode::Enter), Action::Send);
        bindings.insert(KeyBinding::shift(KeyCode::Enter), Action::NewLine);
        bindings.insert(KeyBinding::ctrl(KeyCode::Char('c')), Action::Quit);
        bindings.insert(KeyBinding::ctrl(KeyCode::Char('l')), Action::Clear);
        bindings.insert(KeyBinding::simple(KeyCode::PageUp), Action::ScrollUp);
        bindings.insert(KeyBinding::simple(KeyCode::PageDown), Action::ScrollDown);
        bindings.insert(KeyBinding::ctrl(KeyCode::Up), Action::ScrollLineUp);
        bindings.insert(KeyBinding::ctrl(KeyCode::Down), Action::ScrollLineDown);
        bindings.insert(KeyBinding::simple(KeyCode::Up), Action::HistoryUp);
        bindings.insert(KeyBinding::simple(KeyCode::Down), Action::HistoryDown);
        bindings.insert(KeyBinding::ctrl(KeyCode::Char('u')), Action::ClearInput);
        bindings.insert(KeyBinding::simple(KeyCode::F(1)), Action::Help);
        bindings.insert(KeyBinding::simple(KeyCode::Esc), Action::Cancel);
        bindings.insert(KeyBinding::simple(KeyCode::Char('y')), Action::Confirm);
        bindings.insert(KeyBinding::simple(KeyCode::Char('Y')), Action::Confirm);
        bindings.insert(KeyBinding::simple(KeyCode::Char('n')), Action::Reject);
        bindings.insert(KeyBinding::simple(KeyCode::Char('N')), Action::Reject);

        Self { bindings }
    }
}

impl Keybindings {
    /// Create keybindings from config file
    pub fn from_file(path: &PathBuf) -> Option<Self> {
        let content = fs::read_to_string(path).ok()?;
        let config: KeybindingsFile = toml::from_str(&content).ok()?;
        Some(config.into())
    }

    /// Load keybindings from default config location
    pub fn load() -> Self {
        if let Some(config_dir) = dirs::config_dir() {
            let path = config_dir.join("anvil").join("keybindings.toml");
            if let Some(bindings) = Self::from_file(&path) {
                return bindings;
            }
        }
        Self::default()
    }

    /// Get the action for a key combination
    pub fn get_action(&self, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        let key = KeyBinding::new(code, modifiers);
        self.bindings.get(&key).copied()
    }

    /// Add or update a keybinding
    pub fn bind(&mut self, key: KeyBinding, action: Action) {
        self.bindings.insert(key, action);
    }

    /// Remove a keybinding
    pub fn unbind(&mut self, key: &KeyBinding) {
        self.bindings.remove(key);
    }

    /// Get all bindings for an action
    pub fn bindings_for(&self, action: Action) -> Vec<&KeyBinding> {
        self.bindings
            .iter()
            .filter(|(_, a)| **a == action)
            .map(|(k, _)| k)
            .collect()
    }

    /// Generate help text for keybindings
    pub fn help_text(&self) -> String {
        let mut lines = vec!["Keybindings:".to_string()];
        
        let actions = [
            (Action::Send, "Send message"),
            (Action::NewLine, "Insert newline"),
            (Action::Quit, "Quit"),
            (Action::Clear, "Clear screen"),
            (Action::ScrollUp, "Scroll up (page)"),
            (Action::ScrollDown, "Scroll down (page)"),
            (Action::ScrollLineUp, "Scroll up (line)"),
            (Action::ScrollLineDown, "Scroll down (line)"),
            (Action::HistoryUp, "History up"),
            (Action::HistoryDown, "History down"),
            (Action::ClearInput, "Clear input"),
            (Action::Help, "Show help"),
            (Action::Cancel, "Cancel"),
        ];

        for (action, description) in actions {
            let bindings: Vec<String> = self
                .bindings_for(action)
                .iter()
                .map(|k| format_keybinding(k))
                .collect();
            if !bindings.is_empty() {
                lines.push(format!("  {:20} {}", bindings.join(", "), description));
            }
        }

        lines.join("\n")
    }
}

/// Format a keybinding for display
fn format_keybinding(key: &KeyBinding) -> String {
    let mut parts = Vec::new();
    
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        parts.push("Ctrl");
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) {
        parts.push("Shift");
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        parts.push("Alt");
    }
    
    let key_name = match key.code {
        KeyCode::Enter => "Enter",
        KeyCode::Esc => "Esc",
        KeyCode::Backspace => "Backspace",
        KeyCode::Tab => "Tab",
        KeyCode::Up => "Up",
        KeyCode::Down => "Down",
        KeyCode::Left => "Left",
        KeyCode::Right => "Right",
        KeyCode::PageUp => "PageUp",
        KeyCode::PageDown => "PageDown",
        KeyCode::Home => "Home",
        KeyCode::End => "End",
        KeyCode::Insert => "Insert",
        KeyCode::Delete => "Delete",
        KeyCode::F(n) => return format!("{}+F{}", parts.join("+"), n),
        KeyCode::Char(' ') => "Space",
        KeyCode::Char(c) => return format!("{}+{}", parts.join("+"), c.to_uppercase()),
        _ => "?",
    };
    
    if parts.is_empty() {
        key_name.to_string()
    } else {
        format!("{}+{}", parts.join("+"), key_name)
    }
}

/// Config file structure for keybindings
#[derive(Debug, Serialize, Deserialize)]
pub struct KeybindingsFile {
    #[serde(default)]
    pub send: Option<KeyBindingConfig>,
    #[serde(default)]
    pub newline: Option<KeyBindingConfig>,
    #[serde(default)]
    pub quit: Option<KeyBindingConfig>,
    #[serde(default)]
    pub clear: Option<KeyBindingConfig>,
    #[serde(default)]
    pub scroll_up: Option<KeyBindingConfig>,
    #[serde(default)]
    pub scroll_down: Option<KeyBindingConfig>,
    #[serde(default)]
    pub scroll_line_up: Option<KeyBindingConfig>,
    #[serde(default)]
    pub scroll_line_down: Option<KeyBindingConfig>,
    #[serde(default)]
    pub history_up: Option<KeyBindingConfig>,
    #[serde(default)]
    pub history_down: Option<KeyBindingConfig>,
    #[serde(default)]
    pub clear_input: Option<KeyBindingConfig>,
    #[serde(default)]
    pub help: Option<KeyBindingConfig>,
    #[serde(default)]
    pub cancel: Option<KeyBindingConfig>,
}

impl From<KeybindingsFile> for Keybindings {
    fn from(file: KeybindingsFile) -> Self {
        let mut bindings = Keybindings::default();

        // Override with configured bindings
        if let Some(config) = file.send {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::Send);
            }
        }
        if let Some(config) = file.newline {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::NewLine);
            }
        }
        if let Some(config) = file.quit {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::Quit);
            }
        }
        if let Some(config) = file.clear {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::Clear);
            }
        }
        if let Some(config) = file.scroll_up {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::ScrollUp);
            }
        }
        if let Some(config) = file.scroll_down {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::ScrollDown);
            }
        }
        if let Some(config) = file.scroll_line_up {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::ScrollLineUp);
            }
        }
        if let Some(config) = file.scroll_line_down {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::ScrollLineDown);
            }
        }
        if let Some(config) = file.history_up {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::HistoryUp);
            }
        }
        if let Some(config) = file.history_down {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::HistoryDown);
            }
        }
        if let Some(config) = file.clear_input {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::ClearInput);
            }
        }
        if let Some(config) = file.help {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::Help);
            }
        }
        if let Some(config) = file.cancel {
            if let Some(key) = config.to_keybinding() {
                bindings.bind(key, Action::Cancel);
            }
        }

        bindings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_keybindings() {
        let bindings = Keybindings::default();
        
        assert_eq!(
            bindings.get_action(KeyCode::Enter, KeyModifiers::NONE),
            Some(Action::Send)
        );
        assert_eq!(
            bindings.get_action(KeyCode::Enter, KeyModifiers::SHIFT),
            Some(Action::NewLine)
        );
        assert_eq!(
            bindings.get_action(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Some(Action::Quit)
        );
    }

    #[test]
    fn test_parse_key_code() {
        assert_eq!(parse_key_code("enter"), Some(KeyCode::Enter));
        assert_eq!(parse_key_code("Enter"), Some(KeyCode::Enter));
        assert_eq!(parse_key_code("esc"), Some(KeyCode::Esc));
        assert_eq!(parse_key_code("f1"), Some(KeyCode::F(1)));
        assert_eq!(parse_key_code("a"), Some(KeyCode::Char('a')));
        assert_eq!(parse_key_code("unknown_key"), None);
    }

    #[test]
    fn test_keybinding_config() {
        let config = KeyBindingConfig {
            key: "c".to_string(),
            ctrl: true,
            shift: false,
            alt: false,
        };
        
        let binding = config.to_keybinding().unwrap();
        assert_eq!(binding.code, KeyCode::Char('c'));
        assert!(binding.modifiers.contains(KeyModifiers::CONTROL));
    }

    #[test]
    fn test_format_keybinding() {
        let kb = KeyBinding::ctrl(KeyCode::Char('c'));
        assert_eq!(format_keybinding(&kb), "Ctrl+C");

        let kb = KeyBinding::simple(KeyCode::Enter);
        assert_eq!(format_keybinding(&kb), "Enter");

        let kb = KeyBinding::shift(KeyCode::Enter);
        assert_eq!(format_keybinding(&kb), "Shift+Enter");
    }

    #[test]
    fn test_bindings_for_action() {
        let bindings = Keybindings::default();
        let send_bindings = bindings.bindings_for(Action::Send);
        assert!(!send_bindings.is_empty());
    }

    #[test]
    fn test_config_file_parsing() {
        let config_str = r#"
            [send]
            key = "enter"
            
            [quit]
            key = "q"
            ctrl = true
        "#;

        let config: KeybindingsFile = toml::from_str(config_str).unwrap();
        let bindings: Keybindings = config.into();
        
        assert_eq!(
            bindings.get_action(KeyCode::Char('q'), KeyModifiers::CONTROL),
            Some(Action::Quit)
        );
    }
}
