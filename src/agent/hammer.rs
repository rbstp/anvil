//! Hammers (Subagents) for Anvil
//!
//! Named subagents that can work on tasks independently in the background.
//! Each hammer has its own context and can execute tools autonomously.

// Allow dead code for foundation - these will be used when full execution is implemented
#![allow(dead_code)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;

/// Status of a hammer
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum HammerStatus {
    /// Hammer created but not started
    Pending,
    /// Hammer is actively running
    Running,
    /// Hammer is waiting for user approval of a tool execution
    WaitingApproval {
        tool: String,
        input: String,
    },
    /// Hammer paused (can be resumed)
    Paused,
    /// Hammer completed successfully
    Completed {
        summary: String,
    },
    /// Hammer failed with an error
    Failed {
        error: String,
    },
    /// Hammer was cancelled by user
    Cancelled,
}

impl std::fmt::Display for HammerStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HammerStatus::Pending => write!(f, "pending"),
            HammerStatus::Running => write!(f, "running"),
            HammerStatus::WaitingApproval { tool, .. } => write!(f, "waiting ({tool})"),
            HammerStatus::Paused => write!(f, "paused"),
            HammerStatus::Completed { .. } => write!(f, "completed"),
            HammerStatus::Failed { .. } => write!(f, "failed"),
            HammerStatus::Cancelled => write!(f, "cancelled"),
        }
    }
}

/// A hammer (subagent) that works on a task
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hammer {
    /// Unique identifier
    pub id: String,
    /// User-friendly name
    pub name: String,
    /// Task description
    pub task: String,
    /// Current status
    pub status: HammerStatus,
    /// Model to use (defaults to parent's model)
    pub model: Option<String>,
    /// Output log from the hammer
    pub output: Vec<HammerOutput>,
    /// When the hammer was created
    pub created_at: DateTime<Utc>,
    /// When the hammer was last updated
    pub updated_at: DateTime<Utc>,
    /// Working directory for this hammer
    pub working_dir: Option<String>,
    /// Linked task ID (from the task list)
    pub task_id: Option<String>,
}

/// An output entry from a hammer
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HammerOutput {
    /// Timestamp of the output
    pub timestamp: DateTime<Utc>,
    /// Type of output
    pub output_type: HammerOutputType,
    /// Content of the output
    pub content: String,
}

/// Type of hammer output
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum HammerOutputType {
    /// Text from the model
    Text,
    /// Tool being called
    ToolCall { name: String, input: Value },
    /// Tool result
    ToolResult { name: String, is_error: bool },
    /// Status update
    Status,
    /// Error message
    Error,
}

impl Hammer {
    /// Create a new hammer
    pub fn new(name: impl Into<String>, task: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            task: task.into(),
            status: HammerStatus::Pending,
            model: None,
            output: Vec::new(),
            created_at: now,
            updated_at: now,
            working_dir: None,
            task_id: None,
        }
    }

    /// Link this hammer to a task from the task list
    pub fn with_task_id(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    /// Get the linked task ID (if any)
    pub fn linked_task(&self) -> Option<&str> {
        self.task_id.as_deref()
    }

    /// Set the linked task ID
    pub fn link_task(&mut self, task_id: impl Into<String>) {
        self.task_id = Some(task_id.into());
        self.updated_at = Utc::now();
    }

    /// Unlink from task
    pub fn unlink_task(&mut self) {
        self.task_id = None;
        self.updated_at = Utc::now();
    }

    /// Set the model for this hammer
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Set the working directory
    pub fn with_working_dir(mut self, dir: impl Into<String>) -> Self {
        self.working_dir = Some(dir.into());
        self
    }

    /// Start the hammer
    pub fn start(&mut self) {
        self.status = HammerStatus::Running;
        self.updated_at = Utc::now();
        self.add_output(HammerOutputType::Status, "Started");
    }

    /// Pause the hammer
    pub fn pause(&mut self) {
        if matches!(self.status, HammerStatus::Running) {
            self.status = HammerStatus::Paused;
            self.updated_at = Utc::now();
            self.add_output(HammerOutputType::Status, "Paused");
        }
    }

    /// Resume the hammer
    pub fn resume(&mut self) {
        if matches!(self.status, HammerStatus::Paused) {
            self.status = HammerStatus::Running;
            self.updated_at = Utc::now();
            self.add_output(HammerOutputType::Status, "Resumed");
        }
    }

    /// Mark as waiting for approval
    pub fn wait_for_approval(&mut self, tool: String, input: String) {
        self.status = HammerStatus::WaitingApproval { tool: tool.clone(), input: input.clone() };
        self.updated_at = Utc::now();
        self.add_output(
            HammerOutputType::Status,
            &format!("Waiting for approval: {tool}"),
        );
    }

    /// Complete the hammer
    pub fn complete(&mut self, summary: impl Into<String>) {
        let summary = summary.into();
        self.status = HammerStatus::Completed { summary: summary.clone() };
        self.updated_at = Utc::now();
        self.add_output(HammerOutputType::Status, &format!("Completed: {summary}"));
    }

    /// Fail the hammer
    pub fn fail(&mut self, error: impl Into<String>) {
        let error = error.into();
        self.status = HammerStatus::Failed { error: error.clone() };
        self.updated_at = Utc::now();
        self.add_output(HammerOutputType::Error, &error);
    }

    /// Cancel the hammer
    pub fn cancel(&mut self) {
        self.status = HammerStatus::Cancelled;
        self.updated_at = Utc::now();
        self.add_output(HammerOutputType::Status, "Cancelled");
    }

    /// Add text output
    pub fn add_text(&mut self, text: impl Into<String>) {
        self.add_output(HammerOutputType::Text, &text.into());
    }

    /// Add tool call output
    pub fn add_tool_call(&mut self, name: impl Into<String>, input: Value) {
        let name = name.into();
        let content = format!("Tool: {name}\nInput: {}", serde_json::to_string_pretty(&input).unwrap_or_default());
        self.output.push(HammerOutput {
            timestamp: Utc::now(),
            output_type: HammerOutputType::ToolCall { name, input },
            content,
        });
        self.updated_at = Utc::now();
    }

    /// Add tool result output
    pub fn add_tool_result(&mut self, name: impl Into<String>, result: impl Into<String>, is_error: bool) {
        let name = name.into();
        let content = result.into();
        self.output.push(HammerOutput {
            timestamp: Utc::now(),
            output_type: HammerOutputType::ToolResult { name, is_error },
            content,
        });
        self.updated_at = Utc::now();
    }

    /// Add a generic output entry
    fn add_output(&mut self, output_type: HammerOutputType, content: &str) {
        self.output.push(HammerOutput {
            timestamp: Utc::now(),
            output_type,
            content: content.to_string(),
        });
    }

    /// Check if the hammer is active (running or paused)
    pub fn is_active(&self) -> bool {
        matches!(
            self.status,
            HammerStatus::Pending
                | HammerStatus::Running
                | HammerStatus::WaitingApproval { .. }
                | HammerStatus::Paused
        )
    }

    /// Check if the hammer is done (completed, failed, or cancelled)
    pub fn is_done(&self) -> bool {
        matches!(
            self.status,
            HammerStatus::Completed { .. } | HammerStatus::Failed { .. } | HammerStatus::Cancelled
        )
    }

    /// Get a short status indicator
    pub fn status_indicator(&self) -> &'static str {
        match &self.status {
            HammerStatus::Pending => "⏳",
            HammerStatus::Running => "▶",
            HammerStatus::WaitingApproval { .. } => "⏸",
            HammerStatus::Paused => "⏸",
            HammerStatus::Completed { .. } => "✓",
            HammerStatus::Failed { .. } => "✗",
            HammerStatus::Cancelled => "⊘",
        }
    }

    /// Format the hammer for display
    pub fn format(&self) -> String {
        let mut output = String::new();

        output.push_str(&format!(
            "{} {} [{}]\n",
            self.status_indicator(),
            self.name,
            self.status
        ));
        output.push_str(&format!("  Task: {}\n", self.task));
        output.push_str(&format!("  Created: {}\n", self.created_at.format("%Y-%m-%d %H:%M:%S")));

        if let Some(model) = &self.model {
            output.push_str(&format!("  Model: {model}\n"));
        }

        if let Some(task_id) = &self.task_id {
            // Show short task ID (first 6 chars)
            let short_id = if task_id.len() >= 6 { &task_id[..6] } else { task_id };
            output.push_str(&format!("  Linked Task: {short_id}\n"));
        }

        if !self.output.is_empty() {
            output.push_str("\n  Recent output:\n");
            // Show last 5 entries
            for entry in self.output.iter().rev().take(5).rev() {
                let prefix = match &entry.output_type {
                    HammerOutputType::Text => "  ",
                    HammerOutputType::ToolCall { name, .. } => &format!("  [{name}] "),
                    HammerOutputType::ToolResult { name, is_error } => {
                        if *is_error {
                            &format!("  [{name}] ERROR: ")
                        } else {
                            &format!("  [{name}] ")
                        }
                    }
                    HammerOutputType::Status => "  [status] ",
                    HammerOutputType::Error => "  [error] ",
                };
                // Truncate long content
                let content = if entry.content.len() > 100 {
                    format!("{}...", &entry.content[..100])
                } else {
                    entry.content.clone()
                };
                output.push_str(&format!("{prefix}{content}\n"));
            }
        }

        output
    }

    /// Format full output log for preview panel
    pub fn format_full_output(&self) -> String {
        let mut output = String::new();
        
        for entry in &self.output {
            let timestamp = entry.timestamp.format("%H:%M:%S");
            let prefix = match &entry.output_type {
                HammerOutputType::Text => format!("[{timestamp}] "),
                HammerOutputType::ToolCall { name, .. } => format!("[{timestamp}] [{name}] CALL: "),
                HammerOutputType::ToolResult { name, is_error } => {
                    if *is_error {
                        format!("[{timestamp}] [{name}] ERROR: ")
                    } else {
                        format!("[{timestamp}] [{name}] RESULT: ")
                    }
                }
                HammerOutputType::Status => format!("[{timestamp}] STATUS: "),
                HammerOutputType::Error => format!("[{timestamp}] ERROR: "),
            };
            output.push_str(&format!("{prefix}{}\n", entry.content));
        }
        
        output
    }
}

/// Manager for multiple hammers
#[derive(Debug, Default)]
pub struct HammerManager {
    /// All hammers by ID
    hammers: HashMap<String, Hammer>,
    /// Name to ID mapping for quick lookup
    name_to_id: HashMap<String, String>,
}

impl HammerManager {
    /// Create a new hammer manager
    pub fn new() -> Self {
        Self::default()
    }

    /// Create and add a new hammer
    pub fn create(&mut self, name: impl Into<String>, task: impl Into<String>) -> Result<&Hammer, String> {
        self.create_with_task_link(name, task, None)
    }

    /// Create and add a new hammer, optionally linked to a task
    pub fn create_with_task_link(
        &mut self, 
        name: impl Into<String>, 
        task: impl Into<String>,
        task_id: Option<String>,
    ) -> Result<&Hammer, String> {
        let name = name.into();
        
        // Check for duplicate name
        if self.name_to_id.contains_key(&name) {
            return Err(format!("Hammer with name '{name}' already exists"));
        }

        let mut hammer = Hammer::new(&name, task);
        if let Some(tid) = task_id {
            hammer.task_id = Some(tid);
        }
        let id = hammer.id.clone();
        
        self.name_to_id.insert(name, id.clone());
        self.hammers.insert(id.clone(), hammer);
        
        Ok(self.hammers.get(&id).unwrap())
    }

    /// Get a hammer by name or ID
    pub fn get(&self, name_or_id: &str) -> Option<&Hammer> {
        // Try as ID first
        if let Some(hammer) = self.hammers.get(name_or_id) {
            return Some(hammer);
        }
        // Try as name
        if let Some(id) = self.name_to_id.get(name_or_id) {
            return self.hammers.get(id);
        }
        None
    }

    /// Get a mutable hammer by name or ID
    pub fn get_mut(&mut self, name_or_id: &str) -> Option<&mut Hammer> {
        // Try as ID first
        if self.hammers.contains_key(name_or_id) {
            return self.hammers.get_mut(name_or_id);
        }
        // Try as name
        if let Some(id) = self.name_to_id.get(name_or_id).cloned() {
            return self.hammers.get_mut(&id);
        }
        None
    }

    /// List all hammers
    pub fn list(&self) -> Vec<&Hammer> {
        let mut hammers: Vec<_> = self.hammers.values().collect();
        // Sort by created_at descending (newest first)
        hammers.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        hammers
    }

    /// List active hammers
    pub fn list_active(&self) -> Vec<&Hammer> {
        self.list().into_iter().filter(|h| h.is_active()).collect()
    }

    /// Cancel a hammer by name or ID
    pub fn cancel(&mut self, name_or_id: &str) -> Result<(), String> {
        if let Some(hammer) = self.get_mut(name_or_id) {
            hammer.cancel();
            Ok(())
        } else {
            Err(format!("Hammer '{name_or_id}' not found"))
        }
    }

    /// Approve a pending tool execution
    pub fn approve(&mut self, name_or_id: &str) -> Result<(), String> {
        if let Some(hammer) = self.get_mut(name_or_id) {
            if matches!(hammer.status, HammerStatus::WaitingApproval { .. }) {
                hammer.status = HammerStatus::Running;
                hammer.updated_at = Utc::now();
                hammer.add_output(HammerOutputType::Status, "Approved - continuing");
                Ok(())
            } else {
                Err(format!("Hammer '{name_or_id}' is not waiting for approval"))
            }
        } else {
            Err(format!("Hammer '{name_or_id}' not found"))
        }
    }

    /// Remove a completed/failed/cancelled hammer
    pub fn remove(&mut self, name_or_id: &str) -> Result<(), String> {
        let id = if self.hammers.contains_key(name_or_id) {
            name_or_id.to_string()
        } else if let Some(id) = self.name_to_id.get(name_or_id).cloned() {
            id
        } else {
            return Err(format!("Hammer '{name_or_id}' not found"));
        };

        if let Some(hammer) = self.hammers.get(&id) {
            if hammer.is_active() {
                return Err(format!("Cannot remove active hammer '{}'. Cancel it first.", hammer.name));
            }
            let name = hammer.name.clone();
            self.hammers.remove(&id);
            self.name_to_id.remove(&name);
            Ok(())
        } else {
            Err(format!("Hammer '{name_or_id}' not found"))
        }
    }

    /// Get count of hammers by status
    pub fn status_counts(&self) -> (usize, usize, usize) {
        let mut running = 0;
        let mut waiting = 0;
        let mut done = 0;

        for hammer in self.hammers.values() {
            match &hammer.status {
                HammerStatus::Running | HammerStatus::Pending => running += 1,
                HammerStatus::WaitingApproval { .. } | HammerStatus::Paused => waiting += 1,
                _ => done += 1,
            }
        }

        (running, waiting, done)
    }

    /// Get hammer linked to a specific task
    pub fn by_task(&self, task_id: &str) -> Option<&Hammer> {
        self.hammers.values().find(|h| h.task_id.as_deref() == Some(task_id))
    }

    /// Get mutable hammer linked to a specific task
    pub fn by_task_mut(&mut self, task_id: &str) -> Option<&mut Hammer> {
        self.hammers.values_mut().find(|h| h.task_id.as_deref() == Some(task_id))
    }

    /// Link an existing hammer to a task
    pub fn link_to_task(&mut self, hammer_name: &str, task_id: &str) -> Result<(), String> {
        if let Some(hammer) = self.get_mut(hammer_name) {
            hammer.link_task(task_id);
            Ok(())
        } else {
            Err(format!("Hammer '{hammer_name}' not found"))
        }
    }

    /// Format a summary of all hammers
    pub fn format_summary(&self) -> String {
        let hammers = self.list();
        
        if hammers.is_empty() {
            return "No hammers. Use /hammer new <name> <task> to create one.".to_string();
        }

        let count = hammers.len();
        let mut output = String::new();
        output.push_str("Hammers:\n\n");

        for hammer in hammers {
            // Build status extras (duration, task link, tool count)
            let mut extras = Vec::new();
            
            // Add duration for active hammers
            if hammer.is_active() && !matches!(hammer.status, HammerStatus::Pending) {
                let duration = Utc::now().signed_duration_since(hammer.created_at);
                let mins = duration.num_minutes();
                let secs = duration.num_seconds() % 60;
                if mins > 0 {
                    extras.push(format!("{mins}m{secs}s"));
                } else {
                    extras.push(format!("{secs}s"));
                }
            }
            
            // Add task link if present
            if let Some(id) = &hammer.task_id {
                let short_id = if id.len() >= 6 { &id[..6] } else { id };
                extras.push(format!("task:{short_id}"));
            }
            
            // Add tool call count if any
            let tool_count = hammer.output.iter()
                .filter(|o| matches!(o.output_type, HammerOutputType::ToolCall { .. }))
                .count();
            if tool_count > 0 {
                extras.push(format!("{tool_count} tools"));
            }
            
            let extras_str = if extras.is_empty() {
                String::new()
            } else {
                format!(" ({})", extras.join(", "))
            };
            
            output.push_str(&format!(
                "  {} {} [{}]{} - {}\n",
                hammer.status_indicator(),
                hammer.name,
                hammer.status,
                extras_str,
                if hammer.task.len() > 40 {
                    format!("{}...", &hammer.task[..40])
                } else {
                    hammer.task.clone()
                }
            ));
        }

        let (running, waiting, done) = self.status_counts();
        output.push_str(&format!(
            "\nTotal: {count} | Running: {running} | Waiting: {waiting} | Done: {done}"
        ));
        
        // Add helpful hints based on state
        if waiting > 0 {
            output.push_str("\n\nUse /hammer approve <name> to approve pending tools");
        }

        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hammer_creation() {
        let hammer = Hammer::new("test-hammer", "Run tests and fix failures");
        
        assert_eq!(hammer.name, "test-hammer");
        assert_eq!(hammer.task, "Run tests and fix failures");
        assert!(matches!(hammer.status, HammerStatus::Pending));
        assert!(hammer.output.is_empty());
    }

    #[test]
    fn test_hammer_lifecycle() {
        let mut hammer = Hammer::new("test", "test task");
        
        assert!(matches!(hammer.status, HammerStatus::Pending));
        assert!(hammer.is_active());
        assert!(!hammer.is_done());

        hammer.start();
        assert!(matches!(hammer.status, HammerStatus::Running));

        hammer.pause();
        assert!(matches!(hammer.status, HammerStatus::Paused));

        hammer.resume();
        assert!(matches!(hammer.status, HammerStatus::Running));

        hammer.complete("All tests passed");
        assert!(matches!(hammer.status, HammerStatus::Completed { .. }));
        assert!(hammer.is_done());
    }

    #[test]
    fn test_hammer_failure() {
        let mut hammer = Hammer::new("failing", "will fail");
        hammer.start();
        hammer.fail("Something went wrong");
        
        assert!(matches!(hammer.status, HammerStatus::Failed { ref error } if error == "Something went wrong"));
        assert!(hammer.is_done());
    }

    #[test]
    fn test_hammer_manager_create() {
        let mut manager = HammerManager::new();
        
        let result = manager.create("my-hammer", "do something");
        assert!(result.is_ok());
        
        // Duplicate name should fail
        let result = manager.create("my-hammer", "another task");
        assert!(result.is_err());
    }

    #[test]
    fn test_hammer_manager_get() {
        let mut manager = HammerManager::new();
        manager.create("finder", "find files").unwrap();
        
        // Get by name
        let hammer = manager.get("finder");
        assert!(hammer.is_some());
        assert_eq!(hammer.unwrap().name, "finder");
        
        // Get by ID
        let id = hammer.unwrap().id.clone();
        let hammer = manager.get(&id);
        assert!(hammer.is_some());
    }

    #[test]
    fn test_hammer_manager_list() {
        let mut manager = HammerManager::new();
        manager.create("first", "task 1").unwrap();
        manager.create("second", "task 2").unwrap();
        manager.create("third", "task 3").unwrap();
        
        let list = manager.list();
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn test_hammer_manager_cancel() {
        let mut manager = HammerManager::new();
        manager.create("to-cancel", "will be cancelled").unwrap();
        
        let result = manager.cancel("to-cancel");
        assert!(result.is_ok());
        
        let hammer = manager.get("to-cancel").unwrap();
        assert!(matches!(hammer.status, HammerStatus::Cancelled));
    }

    #[test]
    fn test_hammer_output() {
        let mut hammer = Hammer::new("test", "test task");
        hammer.start();
        hammer.add_text("Processing files...");
        hammer.add_tool_call("read_file", serde_json::json!({"path": "/tmp/test.txt"}));
        hammer.add_tool_result("read_file", "file contents", false);
        
        assert_eq!(hammer.output.len(), 4); // start + text + tool_call + tool_result
    }

    #[test]
    fn test_hammer_format() {
        let mut hammer = Hammer::new("formatter", "format code");
        hammer.start();
        hammer.add_text("Formatting...");
        
        let formatted = hammer.format();
        assert!(formatted.contains("formatter"));
        assert!(formatted.contains("running"));
        assert!(formatted.contains("format code"));
    }

    #[test]
    fn test_hammer_task_link() {
        let mut hammer = Hammer::new("fixer", "fix bugs");
        assert!(hammer.task_id.is_none());
        
        hammer.link_task("task-123");
        assert_eq!(hammer.task_id, Some("task-123".to_string()));
        assert_eq!(hammer.linked_task(), Some("task-123"));
        
        hammer.unlink_task();
        assert!(hammer.task_id.is_none());
    }

    #[test]
    fn test_hammer_with_task_id() {
        let hammer = Hammer::new("fixer", "fix bugs")
            .with_task_id("task-abc");
        
        assert_eq!(hammer.task_id, Some("task-abc".to_string()));
    }

    #[test]
    fn test_hammer_manager_create_with_task() {
        let mut manager = HammerManager::new();
        
        let result = manager.create_with_task_link("linked-hammer", "do task", Some("task-xyz".to_string()));
        assert!(result.is_ok());
        
        let hammer = manager.get("linked-hammer").unwrap();
        assert_eq!(hammer.task_id, Some("task-xyz".to_string()));
    }

    #[test]
    fn test_hammer_manager_by_task() {
        let mut manager = HammerManager::new();
        manager.create_with_task_link("h1", "task 1", Some("task-1".to_string())).unwrap();
        manager.create_with_task_link("h2", "task 2", Some("task-2".to_string())).unwrap();
        manager.create("h3", "task 3").unwrap(); // No task link
        
        assert!(manager.by_task("task-1").is_some());
        assert_eq!(manager.by_task("task-1").unwrap().name, "h1");
        assert!(manager.by_task("task-2").is_some());
        assert!(manager.by_task("task-3").is_none()); // No hammer linked to this task
    }

    #[test]
    fn test_hammer_manager_link_to_task() {
        let mut manager = HammerManager::new();
        manager.create("my-hammer", "some task").unwrap();
        
        // Link existing hammer to a task
        let result = manager.link_to_task("my-hammer", "new-task-id");
        assert!(result.is_ok());
        
        let hammer = manager.get("my-hammer").unwrap();
        assert_eq!(hammer.task_id, Some("new-task-id".to_string()));
        
        // Non-existent hammer should fail
        let result = manager.link_to_task("nonexistent", "task");
        assert!(result.is_err());
    }

    #[test]
    fn test_hammer_format_with_task() {
        let mut hammer = Hammer::new("linked", "linked task");
        hammer.link_task("abcdef123456");
        
        let formatted = hammer.format();
        assert!(formatted.contains("Linked Task: abcdef"));
    }
}
