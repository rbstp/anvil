//! Project instructions loading (CLAUDE.md / AGENT.md)
//!
//! Automatically loads project-specific instructions from markdown files
//! to customize the AI assistant's behavior for the current project.

use std::path::{Path, PathBuf};
use tokio::fs;
use tracing::{debug, info};

/// Names of instruction files to search for, in priority order
const INSTRUCTION_FILES: &[&str] = &[
    "CLAUDE.md",
    "AGENT.md",
    ".claude/instructions.md",
    ".agent/instructions.md",
];

/// Maximum size of instruction files (to avoid loading huge files)
const MAX_INSTRUCTION_SIZE: usize = 50_000; // 50KB

/// Loaded project instructions
#[derive(Debug, Clone)]
pub struct ProjectInstructions {
    /// Path to the loaded instruction file
    pub source_path: PathBuf,
    /// The instruction content
    pub content: String,
    /// Whether the content was truncated
    pub truncated: bool,
}

impl ProjectInstructions {
    /// Get the instruction file name for display
    #[allow(dead_code)] // May be used in future UI enhancements
    pub fn file_name(&self) -> &str {
        self.source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("instructions")
    }

    /// Format instructions for inclusion in system prompt
    pub fn format_for_system_prompt(&self) -> String {
        let mut output = String::new();
        output.push_str("\n\n## Project-Specific Instructions\n\n");
        output.push_str(&format!(
            "The following instructions were loaded from `{}`:\n\n",
            self.source_path.display()
        ));
        output.push_str(&self.content);
        if self.truncated {
            output.push_str("\n\n*(Instructions were truncated due to size)*");
        }
        output
    }

    /// Get a summary for display to the user
    pub fn summary(&self) -> String {
        let lines = self.content.lines().count();
        let chars = self.content.len();
        let truncated_note = if self.truncated { " (truncated)" } else { "" };

        format!(
            "Loaded {} ({} lines, {} chars){}\n\nPreview:\n{}",
            self.source_path.display(),
            lines,
            chars,
            truncated_note,
            self.preview(10)
        )
    }

    /// Get first N lines as a preview
    fn preview(&self, max_lines: usize) -> String {
        let lines: Vec<&str> = self.content.lines().take(max_lines).collect();
        let preview = lines.join("\n");
        if self.content.lines().count() > max_lines {
            format!("{preview}\n...")
        } else {
            preview
        }
    }
}

/// Load project instructions from a directory
pub async fn load_instructions(project_root: impl AsRef<Path>) -> Option<ProjectInstructions> {
    let root = project_root.as_ref();

    for file_name in INSTRUCTION_FILES {
        let path = root.join(file_name);
        debug!(path = %path.display(), "Checking for instruction file");

        if path.exists() {
            match load_instruction_file(&path).await {
                Ok(instructions) => {
                    info!(
                        path = %path.display(),
                        lines = instructions.content.lines().count(),
                        "Loaded project instructions"
                    );
                    return Some(instructions);
                }
                Err(e) => {
                    debug!(path = %path.display(), error = %e, "Failed to load instruction file");
                }
            }
        }
    }

    debug!(root = %root.display(), "No instruction files found");
    None
}

/// Load a single instruction file
async fn load_instruction_file(path: &Path) -> Result<ProjectInstructions, std::io::Error> {
    let content = fs::read_to_string(path).await?;

    let (content, truncated) = if content.len() > MAX_INSTRUCTION_SIZE {
        // Truncate at a line boundary
        let truncated_content: String = content.chars().take(MAX_INSTRUCTION_SIZE).collect();
        let last_newline = truncated_content.rfind('\n').unwrap_or(MAX_INSTRUCTION_SIZE);
        (truncated_content[..last_newline].to_string(), true)
    } else {
        (content, false)
    };

    Ok(ProjectInstructions {
        source_path: path.to_path_buf(),
        content,
        truncated,
    })
}

/// Find instruction file in a directory (without loading)
#[allow(dead_code)] // Utility function for future use
pub async fn find_instructions(project_root: impl AsRef<Path>) -> Option<PathBuf> {
    let root = project_root.as_ref();

    for file_name in INSTRUCTION_FILES {
        let path = root.join(file_name);
        if path.exists() {
            return Some(path);
        }
    }

    None
}

/// Get the list of supported instruction file names
#[allow(dead_code)] // Utility function for documentation/help
pub fn supported_file_names() -> &'static [&'static str] {
    INSTRUCTION_FILES
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_load_claude_md() {
        let dir = tempdir().unwrap();
        let content = "# Project Instructions\n\nBe helpful and concise.";
        fs::write(dir.path().join("CLAUDE.md"), content)
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await;
        assert!(instructions.is_some());

        let inst = instructions.unwrap();
        assert_eq!(inst.content, content);
        assert_eq!(inst.file_name(), "CLAUDE.md");
        assert!(!inst.truncated);
    }

    #[tokio::test]
    async fn test_load_agent_md() {
        let dir = tempdir().unwrap();
        let content = "# Agent Instructions\n\nFollow these rules.";
        fs::write(dir.path().join("AGENT.md"), content)
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await;
        assert!(instructions.is_some());
        assert_eq!(instructions.unwrap().file_name(), "AGENT.md");
    }

    #[tokio::test]
    async fn test_claude_md_priority_over_agent_md() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "claude instructions")
            .await
            .unwrap();
        fs::write(dir.path().join("AGENT.md"), "agent instructions")
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await;
        assert!(instructions.is_some());
        assert_eq!(instructions.unwrap().file_name(), "CLAUDE.md");
    }

    #[tokio::test]
    async fn test_no_instructions() {
        let dir = tempdir().unwrap();
        let instructions = load_instructions(dir.path()).await;
        assert!(instructions.is_none());
    }

    #[tokio::test]
    async fn test_nested_instruction_file() {
        let dir = tempdir().unwrap();
        let claude_dir = dir.path().join(".claude");
        fs::create_dir(&claude_dir).await.unwrap();
        fs::write(claude_dir.join("instructions.md"), "nested instructions")
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await;
        assert!(instructions.is_some());
        assert!(instructions
            .unwrap()
            .source_path
            .to_string_lossy()
            .contains(".claude"));
    }

    #[tokio::test]
    async fn test_truncation() {
        let dir = tempdir().unwrap();
        // Create content larger than MAX_INSTRUCTION_SIZE
        let large_content = "x".repeat(MAX_INSTRUCTION_SIZE + 1000);
        fs::write(dir.path().join("CLAUDE.md"), &large_content)
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await;
        assert!(instructions.is_some());

        let inst = instructions.unwrap();
        assert!(inst.truncated);
        assert!(inst.content.len() <= MAX_INSTRUCTION_SIZE);
    }

    #[tokio::test]
    async fn test_format_for_system_prompt() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "Be helpful.")
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await.unwrap();
        let formatted = instructions.format_for_system_prompt();

        assert!(formatted.contains("Project-Specific Instructions"));
        assert!(formatted.contains("Be helpful."));
        assert!(formatted.contains("CLAUDE.md"));
    }

    #[tokio::test]
    async fn test_summary() {
        let dir = tempdir().unwrap();
        let content = "Line 1\nLine 2\nLine 3";
        fs::write(dir.path().join("CLAUDE.md"), content)
            .await
            .unwrap();

        let instructions = load_instructions(dir.path()).await.unwrap();
        let summary = instructions.summary();

        assert!(summary.contains("3 lines"));
        assert!(summary.contains("Line 1"));
    }

    #[tokio::test]
    async fn test_find_instructions() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("AGENT.md"), "content")
            .await
            .unwrap();

        let path = find_instructions(dir.path()).await;
        assert!(path.is_some());
        assert!(path.unwrap().ends_with("AGENT.md"));
    }
}
