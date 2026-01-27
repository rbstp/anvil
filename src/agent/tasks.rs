//! Task List for Anvil
//!
//! Persistent task management that can be worked on by hammers.
//! Tasks are stored in ~/.local/share/anvil/tasks.json

// Allow dead code for foundation - these will be used when full task integration is implemented
#![allow(dead_code)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// Priority level for tasks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
    Critical,
}

impl std::fmt::Display for Priority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Priority::Low => write!(f, "low"),
            Priority::Medium => write!(f, "medium"),
            Priority::High => write!(f, "high"),
            Priority::Critical => write!(f, "critical"),
        }
    }
}

impl Priority {
    /// Get priority indicator for display
    pub fn indicator(&self) -> &'static str {
        match self {
            Priority::Low => "○",
            Priority::Medium => "●",
            Priority::High => "◉",
            Priority::Critical => "⬤",
        }
    }

    /// Parse from string
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "low" | "l" => Some(Priority::Low),
            "medium" | "med" | "m" => Some(Priority::Medium),
            "high" | "hi" | "h" => Some(Priority::High),
            "critical" | "crit" | "c" | "!" => Some(Priority::Critical),
            _ => None,
        }
    }
}

/// Status of a task
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskStatus {
    /// Task not yet started
    Pending,
    /// Task is being worked on
    InProgress {
        /// Hammer assigned to this task (if any)
        hammer: Option<String>,
    },
    /// Task is blocked
    Blocked {
        reason: String,
    },
    /// Task completed
    Completed,
    /// Task cancelled
    Cancelled,
}

impl std::fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TaskStatus::Pending => write!(f, "pending"),
            TaskStatus::InProgress { hammer: Some(h) } => write!(f, "in progress ({h})"),
            TaskStatus::InProgress { hammer: None } => write!(f, "in progress"),
            TaskStatus::Blocked { reason } => write!(f, "blocked: {reason}"),
            TaskStatus::Completed => write!(f, "completed"),
            TaskStatus::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl TaskStatus {
    /// Get status indicator for display
    pub fn indicator(&self) -> &'static str {
        match self {
            TaskStatus::Pending => "○",
            TaskStatus::InProgress { .. } => "▶",
            TaskStatus::Blocked { .. } => "⏸",
            TaskStatus::Completed => "✓",
            TaskStatus::Cancelled => "✗",
        }
    }
}

/// A task in the task list
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    /// Unique identifier
    pub id: String,
    /// Short identifier for display (first 6 chars of id)
    #[serde(skip)]
    pub short_id: String,
    /// Task title
    pub title: String,
    /// Detailed description (optional)
    pub description: Option<String>,
    /// Current status
    pub status: TaskStatus,
    /// Priority level
    pub priority: Priority,
    /// Assigned hammer (if any)
    pub assigned_hammer: Option<String>,
    /// When the task was created
    pub created_at: DateTime<Utc>,
    /// When the task was completed (if completed)
    pub completed_at: Option<DateTime<Utc>>,
    /// Parent task ID (for subtasks)
    pub parent_id: Option<String>,
    /// Tags for organization
    pub tags: Vec<String>,
}

impl Task {
    /// Create a new task
    pub fn new(title: impl Into<String>) -> Self {
        let id = Uuid::new_v4().to_string();
        let short_id = id[..6].to_string();
        Self {
            id,
            short_id,
            title: title.into(),
            description: None,
            status: TaskStatus::Pending,
            priority: Priority::default(),
            assigned_hammer: None,
            created_at: Utc::now(),
            completed_at: None,
            parent_id: None,
            tags: Vec::new(),
        }
    }

    /// Set description
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set priority
    pub fn with_priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }

    /// Set parent task
    pub fn with_parent(mut self, parent_id: impl Into<String>) -> Self {
        self.parent_id = Some(parent_id.into());
        self
    }

    /// Add a tag
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// Initialize short_id from id (called after deserialization)
    pub fn init_short_id(&mut self) {
        self.short_id = if self.id.len() >= 6 {
            self.id[..6].to_string()
        } else {
            self.id.clone()
        };
    }

    /// Start working on the task
    pub fn start(&mut self) {
        self.status = TaskStatus::InProgress { hammer: None };
    }

    /// Assign to a hammer
    pub fn assign(&mut self, hammer_name: impl Into<String>) {
        let name = hammer_name.into();
        self.assigned_hammer = Some(name.clone());
        self.status = TaskStatus::InProgress { hammer: Some(name) };
    }

    /// Block the task
    pub fn block(&mut self, reason: impl Into<String>) {
        self.status = TaskStatus::Blocked { reason: reason.into() };
    }

    /// Complete the task
    pub fn complete(&mut self) {
        self.status = TaskStatus::Completed;
        self.completed_at = Some(Utc::now());
    }

    /// Cancel the task
    pub fn cancel(&mut self) {
        self.status = TaskStatus::Cancelled;
    }

    /// Check if task is done (completed or cancelled)
    pub fn is_done(&self) -> bool {
        matches!(self.status, TaskStatus::Completed | TaskStatus::Cancelled)
    }

    /// Check if task is active (pending, in progress, or blocked)
    pub fn is_active(&self) -> bool {
        !self.is_done()
    }

    /// Format task for single-line display
    pub fn format_short(&self) -> String {
        format!(
            "{} {} [{}] {} - {}",
            self.status.indicator(),
            self.priority.indicator(),
            self.short_id,
            self.title,
            self.status
        )
    }

    /// Format task for detailed display
    pub fn format_detailed(&self) -> String {
        let mut output = String::new();
        
        output.push_str(&format!(
            "{} {} [{}]\n",
            self.status.indicator(),
            self.title,
            self.status
        ));
        output.push_str(&format!("  ID: {}\n", self.id));
        output.push_str(&format!("  Priority: {}\n", self.priority));
        output.push_str(&format!("  Created: {}\n", self.created_at.format("%Y-%m-%d %H:%M")));
        
        if let Some(desc) = &self.description {
            output.push_str(&format!("  Description: {desc}\n"));
        }
        
        if let Some(hammer) = &self.assigned_hammer {
            output.push_str(&format!("  Assigned to: {hammer}\n"));
        }
        
        if !self.tags.is_empty() {
            output.push_str(&format!("  Tags: {}\n", self.tags.join(", ")));
        }
        
        if let Some(completed) = &self.completed_at {
            output.push_str(&format!("  Completed: {}\n", completed.format("%Y-%m-%d %H:%M")));
        }
        
        output
    }
}

/// Persistent task list
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TaskList {
    /// All tasks
    pub tasks: Vec<Task>,
    /// Path to the storage file
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl TaskList {
    /// Create a new empty task list
    pub fn new() -> Self {
        Self::default()
    }

    /// Create with a storage path
    pub fn with_path(path: PathBuf) -> Self {
        Self {
            tasks: Vec::new(),
            path: Some(path),
        }
    }

    /// Load from default location (~/.local/share/anvil/tasks.json)
    pub fn load_default() -> Result<Self, std::io::Error> {
        let path = Self::default_path()?;
        Self::load(&path)
    }

    /// Get default storage path
    pub fn default_path() -> Result<PathBuf, std::io::Error> {
        let data_dir = dirs::data_local_dir()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "No data directory"))?;
        
        let anvil_dir = data_dir.join("anvil");
        if !anvil_dir.exists() {
            std::fs::create_dir_all(&anvil_dir)?;
        }
        
        Ok(anvil_dir.join("tasks.json"))
    }

    /// Load from a file
    pub fn load(path: &PathBuf) -> Result<Self, std::io::Error> {
        if !path.exists() {
            return Ok(Self::with_path(path.clone()));
        }
        
        let content = std::fs::read_to_string(path)?;
        let mut list: TaskList = serde_json::from_str(&content)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        
        // Initialize short IDs after deserialization
        for task in &mut list.tasks {
            task.init_short_id();
        }
        
        list.path = Some(path.clone());
        Ok(list)
    }

    /// Save to file
    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = self.path.as_ref()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "No path set"))?;
        
        let content = serde_json::to_string_pretty(&self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        
        std::fs::write(path, content)
    }

    /// Add a new task
    pub fn add(&mut self, title: impl Into<String>) -> &Task {
        let task = Task::new(title);
        self.tasks.push(task);
        self.tasks.last().unwrap()
    }

    /// Add a task with full details
    pub fn add_task(&mut self, task: Task) -> &Task {
        self.tasks.push(task);
        self.tasks.last().unwrap()
    }

    /// Get a task by ID (full or short)
    pub fn get(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id || t.short_id == id || t.id.starts_with(id))
    }

    /// Get a mutable task by ID (full or short)
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id || t.short_id == id || t.id.starts_with(id))
    }

    /// Remove a task by ID
    pub fn remove(&mut self, id: &str) -> Option<Task> {
        if let Some(pos) = self.tasks.iter().position(|t| t.id == id || t.short_id == id || t.id.starts_with(id)) {
            Some(self.tasks.remove(pos))
        } else {
            None
        }
    }

    /// Get all tasks
    pub fn all(&self) -> &[Task] {
        &self.tasks
    }

    /// Get active tasks (not completed or cancelled)
    pub fn active(&self) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.is_active()).collect()
    }

    /// Get completed tasks
    pub fn completed(&self) -> Vec<&Task> {
        self.tasks.iter().filter(|t| matches!(t.status, TaskStatus::Completed)).collect()
    }

    /// Get tasks by priority
    pub fn by_priority(&self, priority: Priority) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.priority == priority).collect()
    }

    /// Get tasks assigned to a hammer
    pub fn by_hammer(&self, hammer_name: &str) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.assigned_hammer.as_deref() == Some(hammer_name)).collect()
    }

    /// Get subtasks of a parent task
    pub fn subtasks(&self, parent_id: &str) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.parent_id.as_deref() == Some(parent_id)).collect()
    }

    /// Count tasks by status
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let mut pending = 0;
        let mut in_progress = 0;
        let mut completed = 0;
        let mut blocked = 0;

        for task in &self.tasks {
            match &task.status {
                TaskStatus::Pending => pending += 1,
                TaskStatus::InProgress { .. } => in_progress += 1,
                TaskStatus::Completed => completed += 1,
                TaskStatus::Blocked { .. } => blocked += 1,
                TaskStatus::Cancelled => {}
            }
        }

        (pending, in_progress, completed, blocked)
    }

    /// Format summary for display
    pub fn format_summary(&self) -> String {
        if self.tasks.is_empty() {
            return "No tasks. Use /task add <title> to create one.".to_string();
        }

        let mut output = String::new();
        output.push_str("Tasks:\n\n");

        // Group by status: in_progress first, then pending, then blocked
        let mut in_progress: Vec<_> = self.tasks.iter()
            .filter(|t| matches!(t.status, TaskStatus::InProgress { .. }))
            .collect();
        let mut pending: Vec<_> = self.tasks.iter()
            .filter(|t| matches!(t.status, TaskStatus::Pending))
            .collect();
        let mut blocked: Vec<_> = self.tasks.iter()
            .filter(|t| matches!(t.status, TaskStatus::Blocked { .. }))
            .collect();

        // Sort each group by priority (critical first)
        let priority_order = |t: &&Task| match t.priority {
            Priority::Critical => 0,
            Priority::High => 1,
            Priority::Medium => 2,
            Priority::Low => 3,
        };
        in_progress.sort_by_key(priority_order);
        pending.sort_by_key(priority_order);
        blocked.sort_by_key(priority_order);

        if !in_progress.is_empty() {
            output.push_str("In Progress:\n");
            for task in in_progress {
                output.push_str(&format!("  {}\n", task.format_short()));
            }
            output.push('\n');
        }

        if !pending.is_empty() {
            output.push_str("Pending:\n");
            for task in pending {
                output.push_str(&format!("  {}\n", task.format_short()));
            }
            output.push('\n');
        }

        if !blocked.is_empty() {
            output.push_str("Blocked:\n");
            for task in blocked {
                output.push_str(&format!("  {}\n", task.format_short()));
            }
            output.push('\n');
        }

        let (p, ip, c, b) = self.counts();
        output.push_str(&format!(
            "Total: {} | Pending: {p} | In Progress: {ip} | Completed: {c} | Blocked: {b}",
            self.tasks.len()
        ));

        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_creation() {
        let task = Task::new("Implement feature X");
        
        assert_eq!(task.title, "Implement feature X");
        assert!(matches!(task.status, TaskStatus::Pending));
        assert_eq!(task.priority, Priority::Medium);
        assert!(task.short_id.len() == 6);
    }

    #[test]
    fn test_task_with_builder() {
        let task = Task::new("Test task")
            .with_priority(Priority::High)
            .with_description("A detailed description")
            .with_tag("test")
            .with_tag("feature");
        
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.description, Some("A detailed description".to_string()));
        assert_eq!(task.tags.len(), 2);
    }

    #[test]
    fn test_task_lifecycle() {
        let mut task = Task::new("Test");
        
        assert!(matches!(task.status, TaskStatus::Pending));
        assert!(task.is_active());
        
        task.start();
        assert!(matches!(task.status, TaskStatus::InProgress { hammer: None }));
        
        task.assign("fixer");
        assert!(matches!(task.status, TaskStatus::InProgress { hammer: Some(_) }));
        assert_eq!(task.assigned_hammer, Some("fixer".to_string()));
        
        task.complete();
        assert!(matches!(task.status, TaskStatus::Completed));
        assert!(task.is_done());
        assert!(task.completed_at.is_some());
    }

    #[test]
    fn test_task_block() {
        let mut task = Task::new("Test");
        task.block("Waiting for dependency");
        
        assert!(matches!(task.status, TaskStatus::Blocked { ref reason } if reason == "Waiting for dependency"));
        assert!(task.is_active()); // blocked is still active
    }

    #[test]
    fn test_priority_parsing() {
        assert_eq!(Priority::from_str("high"), Some(Priority::High));
        assert_eq!(Priority::from_str("H"), Some(Priority::High));
        assert_eq!(Priority::from_str("critical"), Some(Priority::Critical));
        assert_eq!(Priority::from_str("!"), Some(Priority::Critical));
        assert_eq!(Priority::from_str("invalid"), None);
    }

    #[test]
    fn test_task_list_add_and_get() {
        let mut list = TaskList::new();
        
        let task = list.add("Task 1");
        let id = task.id.clone();
        let short_id = task.short_id.clone();
        
        assert_eq!(list.tasks.len(), 1);
        
        // Get by full ID
        assert!(list.get(&id).is_some());
        
        // Get by short ID
        assert!(list.get(&short_id).is_some());
        
        // Get by prefix
        assert!(list.get(&id[..8]).is_some());
    }

    #[test]
    fn test_task_list_remove() {
        let mut list = TaskList::new();
        let task = list.add("To remove");
        let id = task.short_id.clone();
        
        assert_eq!(list.tasks.len(), 1);
        
        let removed = list.remove(&id);
        assert!(removed.is_some());
        assert_eq!(list.tasks.len(), 0);
    }

    #[test]
    fn test_task_list_filters() {
        let mut list = TaskList::new();
        
        // Add various tasks
        let mut t1 = Task::new("Task 1").with_priority(Priority::High);
        t1.init_short_id();
        list.add_task(t1);
        
        let mut t2 = Task::new("Task 2").with_priority(Priority::Low);
        t2.init_short_id();
        list.add_task(t2);
        
        let mut t3 = Task::new("Task 3");
        t3.complete();
        t3.init_short_id();
        list.add_task(t3);
        
        assert_eq!(list.active().len(), 2);
        assert_eq!(list.completed().len(), 1);
        assert_eq!(list.by_priority(Priority::High).len(), 1);
    }

    #[test]
    fn test_task_list_counts() {
        let mut list = TaskList::new();
        
        list.add("Pending 1");
        list.add("Pending 2");
        
        if let Some(task) = list.get_mut(&list.tasks[0].short_id.clone()) {
            task.start();
        }
        
        let (pending, in_progress, completed, blocked) = list.counts();
        assert_eq!(pending, 1);
        assert_eq!(in_progress, 1);
        assert_eq!(completed, 0);
        assert_eq!(blocked, 0);
    }

    #[test]
    fn test_task_format() {
        let task = Task::new("Test task").with_priority(Priority::High);
        
        let short = task.format_short();
        assert!(short.contains("Test task"));
        assert!(short.contains("pending"));
        
        let detailed = task.format_detailed();
        assert!(detailed.contains("Test task"));
        assert!(detailed.contains("Priority: high"));
    }

    #[test]
    fn test_task_list_format_summary() {
        let mut list = TaskList::new();
        
        let summary = list.format_summary();
        assert!(summary.contains("No tasks"));
        
        list.add("Task 1");
        list.add("Task 2");
        
        let summary = list.format_summary();
        assert!(summary.contains("Pending:"));
        assert!(summary.contains("Task 1"));
        assert!(summary.contains("Total: 2"));
    }
}
