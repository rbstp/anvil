//! Undo system for file operations
//!
//! Tracks file modifications and allows reverting changes.

#![allow(dead_code)] // Some features not yet fully integrated

use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::VecDeque;
use std::path::PathBuf;
use tokio::fs;

/// Maximum number of operations to keep in history
const DEFAULT_MAX_HISTORY: usize = 50;

/// Manages file operation history for undo functionality
pub struct OperationHistory {
    operations: VecDeque<FileOperation>,
    max_history: usize,
}

/// A recorded file operation that can be undone
#[derive(Debug, Clone)]
pub enum FileOperation {
    /// File was written (created or modified)
    Write {
        path: PathBuf,
        /// Previous content (None if file was created)
        old_content: Option<String>,
        /// New content that was written
        new_content: String,
        /// When the operation occurred
        timestamp: DateTime<Utc>,
        /// Description of the operation
        description: String,
    },
    /// File was deleted
    Delete {
        path: PathBuf,
        /// Content that was deleted
        content: String,
        timestamp: DateTime<Utc>,
        description: String,
    },
    /// File was renamed/moved
    Rename {
        old_path: PathBuf,
        new_path: PathBuf,
        timestamp: DateTime<Utc>,
        description: String,
    },
}

/// Result of an undo operation
#[derive(Debug)]
pub struct UndoResult {
    pub operation: FileOperation,
    pub success: bool,
    pub message: String,
}

impl FileOperation {
    /// Get the primary path affected by this operation
    pub fn path(&self) -> &PathBuf {
        match self {
            FileOperation::Write { path, .. } => path,
            FileOperation::Delete { path, .. } => path,
            FileOperation::Rename { new_path, .. } => new_path,
        }
    }

    /// Get a human-readable description
    pub fn description(&self) -> &str {
        match self {
            FileOperation::Write { description, .. } => description,
            FileOperation::Delete { description, .. } => description,
            FileOperation::Rename { description, .. } => description,
        }
    }

    /// Get the timestamp
    pub fn timestamp(&self) -> DateTime<Utc> {
        match self {
            FileOperation::Write { timestamp, .. } => *timestamp,
            FileOperation::Delete { timestamp, .. } => *timestamp,
            FileOperation::Rename { timestamp, .. } => *timestamp,
        }
    }

    /// Get operation type as string
    pub fn operation_type(&self) -> &'static str {
        match self {
            FileOperation::Write {
                old_content: None, ..
            } => "create",
            FileOperation::Write { .. } => "modify",
            FileOperation::Delete { .. } => "delete",
            FileOperation::Rename { .. } => "rename",
        }
    }
}

impl OperationHistory {
    /// Create a new operation history
    pub fn new() -> Self {
        Self {
            operations: VecDeque::new(),
            max_history: DEFAULT_MAX_HISTORY,
        }
    }

    /// Create with custom max history size
    pub fn with_max_history(max_history: usize) -> Self {
        Self {
            operations: VecDeque::new(),
            max_history,
        }
    }

    /// Record a file write operation
    pub fn record_write(
        &mut self,
        path: PathBuf,
        old_content: Option<String>,
        new_content: String,
        description: impl Into<String>,
    ) {
        self.push(FileOperation::Write {
            path,
            old_content,
            new_content,
            timestamp: Utc::now(),
            description: description.into(),
        });
    }

    /// Record a file deletion
    pub fn record_delete(
        &mut self,
        path: PathBuf,
        content: String,
        description: impl Into<String>,
    ) {
        self.push(FileOperation::Delete {
            path,
            content,
            timestamp: Utc::now(),
            description: description.into(),
        });
    }

    /// Record a file rename/move
    pub fn record_rename(
        &mut self,
        old_path: PathBuf,
        new_path: PathBuf,
        description: impl Into<String>,
    ) {
        self.push(FileOperation::Rename {
            old_path,
            new_path,
            timestamp: Utc::now(),
            description: description.into(),
        });
    }

    /// Push an operation onto the history
    fn push(&mut self, operation: FileOperation) {
        self.operations.push_back(operation);

        // Trim to max size
        while self.operations.len() > self.max_history {
            self.operations.pop_front();
        }
    }

    /// Get the number of operations in history
    pub fn len(&self) -> usize {
        self.operations.len()
    }

    /// Check if history is empty
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }

    /// Get the most recent operation without removing it
    pub fn peek(&self) -> Option<&FileOperation> {
        self.operations.back()
    }

    /// Get all operations (most recent last)
    pub fn list(&self) -> Vec<&FileOperation> {
        self.operations.iter().collect()
    }

    /// Get recent operations (most recent first)
    pub fn list_recent(&self, count: usize) -> Vec<&FileOperation> {
        self.operations.iter().rev().take(count).collect()
    }

    /// Undo the most recent operation
    pub async fn undo(&mut self) -> Result<Option<UndoResult>> {
        let operation = match self.operations.pop_back() {
            Some(op) => op,
            None => return Ok(None),
        };

        let result = self.perform_undo(&operation).await;
        Ok(Some(result))
    }

    /// Undo multiple operations
    pub async fn undo_multiple(&mut self, count: usize) -> Result<Vec<UndoResult>> {
        let mut results = Vec::new();

        for _ in 0..count {
            match self.undo().await? {
                Some(result) => results.push(result),
                None => break,
            }
        }

        Ok(results)
    }

    /// Perform the actual undo operation
    async fn perform_undo(&self, operation: &FileOperation) -> UndoResult {
        match operation {
            FileOperation::Write {
                path, old_content, ..
            } => {
                if let Some(old) = old_content {
                    // Restore previous content
                    match fs::write(path, old).await {
                        Ok(_) => UndoResult {
                            operation: operation.clone(),
                            success: true,
                            message: format!("Restored {}", path.display()),
                        },
                        Err(e) => UndoResult {
                            operation: operation.clone(),
                            success: false,
                            message: format!("Failed to restore {}: {}", path.display(), e),
                        },
                    }
                } else {
                    // File was created, delete it
                    match fs::remove_file(path).await {
                        Ok(_) => UndoResult {
                            operation: operation.clone(),
                            success: true,
                            message: format!("Deleted created file {}", path.display()),
                        },
                        Err(e) => UndoResult {
                            operation: operation.clone(),
                            success: false,
                            message: format!("Failed to delete {}: {}", path.display(), e),
                        },
                    }
                }
            }
            FileOperation::Delete { path, content, .. } => {
                // Recreate the deleted file
                // First ensure parent directory exists
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent).await;
                }

                match fs::write(path, content).await {
                    Ok(_) => UndoResult {
                        operation: operation.clone(),
                        success: true,
                        message: format!("Restored deleted file {}", path.display()),
                    },
                    Err(e) => UndoResult {
                        operation: operation.clone(),
                        success: false,
                        message: format!("Failed to restore {}: {}", path.display(), e),
                    },
                }
            }
            FileOperation::Rename {
                old_path, new_path, ..
            } => {
                // Move back to original location
                match fs::rename(new_path, old_path).await {
                    Ok(_) => UndoResult {
                        operation: operation.clone(),
                        success: true,
                        message: format!(
                            "Moved {} back to {}",
                            new_path.display(),
                            old_path.display()
                        ),
                    },
                    Err(e) => UndoResult {
                        operation: operation.clone(),
                        success: false,
                        message: format!(
                            "Failed to move {} to {}: {}",
                            new_path.display(),
                            old_path.display(),
                            e
                        ),
                    },
                }
            }
        }
    }

    /// Clear all history
    pub fn clear(&mut self) {
        self.operations.clear();
    }

    /// Get a summary of recent operations for display
    pub fn summary(&self, count: usize) -> String {
        let recent = self.list_recent(count);

        if recent.is_empty() {
            return "No operations in history".to_string();
        }

        let mut output = String::new();
        for (i, op) in recent.iter().enumerate() {
            let time = op.timestamp().format("%H:%M:%S");
            let desc = op.description();
            let path = op.path().display();
            let op_type = op.operation_type();

            output.push_str(&format!(
                "{}. [{}] {} {} - {}\n",
                i + 1,
                time,
                op_type,
                path,
                desc
            ));
        }

        output
    }
}

impl Default for OperationHistory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_record_operations() {
        let mut history = OperationHistory::new();

        history.record_write(
            PathBuf::from("/test/file.txt"),
            None,
            "new content".into(),
            "Created file",
        );

        assert_eq!(history.len(), 1);
        assert_eq!(history.peek().unwrap().operation_type(), "create");
    }

    #[test]
    fn test_max_history() {
        let mut history = OperationHistory::with_max_history(3);

        for i in 0..5 {
            history.record_write(
                PathBuf::from(format!("/test/file{i}.txt")),
                None,
                "content".into(),
                format!("Created file {i}"),
            );
        }

        assert_eq!(history.len(), 3);
    }

    #[tokio::test]
    async fn test_undo_write() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");

        // Create the file first
        fs::write(&file_path, "new content").await.unwrap();

        let mut history = OperationHistory::new();
        history.record_write(
            file_path.clone(),
            Some("old content".into()),
            "new content".into(),
            "Modified file",
        );

        let result = history.undo().await.unwrap().unwrap();
        assert!(result.success);

        let content = fs::read_to_string(&file_path).await.unwrap();
        assert_eq!(content, "old content");
    }

    #[tokio::test]
    async fn test_undo_create() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("new.txt");

        // Create the file
        fs::write(&file_path, "content").await.unwrap();

        let mut history = OperationHistory::new();
        history.record_write(file_path.clone(), None, "content".into(), "Created file");

        let result = history.undo().await.unwrap().unwrap();
        assert!(result.success);

        assert!(!file_path.exists());
    }

    #[test]
    fn test_summary() {
        let mut history = OperationHistory::new();

        history.record_write(
            PathBuf::from("/test/file.txt"),
            None,
            "content".into(),
            "Created file",
        );

        let summary = history.summary(5);
        assert!(summary.contains("create"));
        assert!(summary.contains("/test/file.txt"));
    }
}
