use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;

use crate::tools::{ToolImpl, ToolResult};

pub struct GitTool;

/// Commands that are read-only and safe
#[allow(dead_code)]
const SAFE_COMMANDS: &[&str] = &[
    "status",
    "diff",
    "log",
    "show",
    "branch",
    "tag",
    "remote",
    "stash list",
    "blame",
    "shortlog",
    "describe",
    "rev-parse",
    "ls-files",
    "ls-tree",
    "cat-file",
];

/// Commands that are destructive and require confirmation
const DESTRUCTIVE_COMMANDS: &[&str] = &[
    "push",
    "reset",
    "rebase",
    "merge",
    "commit",
    "checkout",
    "clean",
    "stash drop",
    "stash clear",
    "branch -d",
    "branch -D",
    "tag -d",
    "remote remove",
    "revert",
    "cherry-pick",
];

/// Commands that are especially dangerous
const DANGEROUS_PATTERNS: &[&str] = &[
    "push --force",
    "push -f",
    "reset --hard",
    "clean -fd",
    "clean -fx",
    "branch -D",
];

#[derive(Deserialize)]
struct GitInput {
    /// The git subcommand (status, diff, log, commit, push, etc.)
    command: String,

    /// Additional arguments for the command
    #[serde(default)]
    args: Option<Vec<String>>,

    /// Working directory (defaults to current directory)
    #[serde(default)]
    working_dir: Option<String>,
}

#[async_trait]
impl ToolImpl for GitTool {
    fn name(&self) -> &'static str {
        "git"
    }

    fn description(&self) -> &'static str {
        "Execute git commands for version control operations. \
         Supports status, diff, log, commit, push, pull, branch, and more. \
         Safety features: destructive commands require confirmation, \
         force push and hard reset trigger extra warnings."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The git subcommand (status, diff, log, commit, push, etc.)"
                },
                "args": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Additional arguments for the command"
                },
                "working_dir": {
                    "type": "string",
                    "description": "Working directory to run git command in (defaults to current directory)"
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: GitInput = serde_json::from_value(input)?;

        // Check if git is available
        if which::which("git").is_err() {
            return Ok(ToolResult::error(
                "git is not installed or not in PATH. Please install git first.",
            ));
        }

        // Build the command
        let mut cmd = Command::new("git");
        cmd.arg(&input.command);

        // Add additional arguments
        if let Some(ref args) = input.args {
            for arg in args {
                cmd.arg(arg);
            }
        }

        // Set working directory if provided
        if let Some(ref working_dir) = input.working_dir {
            cmd.current_dir(working_dir);
        }

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // Check for dangerous patterns and add warnings
        let full_command = build_full_command(&input);
        let warnings = check_dangerous_patterns(&full_command);

        let output = cmd.output().await?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Build result message
        let mut result = String::new();

        // Add warnings if any
        if !warnings.is_empty() {
            for warning in warnings {
                result.push_str(&format!("⚠️  {warning}\n"));
            }
            result.push('\n');
        }

        // Add current branch info for context
        if let Ok(branch) = get_current_branch(input.working_dir.as_deref()).await {
            result.push_str(&format!("📍 Branch: {}\n\n", branch.trim()));
        }

        if output.status.success() {
            result.push_str(&stdout);
            if !stderr.is_empty() && !stderr.trim().is_empty() {
                result.push_str("\n--- stderr ---\n");
                result.push_str(&stderr);
            }
            Ok(ToolResult::success(result))
        } else {
            result.push_str(&format!(
                "git {} failed with exit code {}\n\n",
                input.command,
                output.status.code().unwrap_or(-1)
            ));
            if !stdout.is_empty() {
                result.push_str("--- stdout ---\n");
                result.push_str(&stdout);
                result.push('\n');
            }
            if !stderr.is_empty() {
                result.push_str("--- stderr ---\n");
                result.push_str(&stderr);
            }
            Ok(ToolResult::error(result))
        }
    }

    fn requires_confirmation(&self) -> bool {
        // All git commands require confirmation for safety
        // Could be refined to auto-approve read-only commands
        true
    }
}

/// Build the full command string for pattern matching
fn build_full_command(input: &GitInput) -> String {
    let mut cmd = format!("git {}", input.command);
    if let Some(ref args) = input.args {
        for arg in args {
            cmd.push(' ');
            cmd.push_str(arg);
        }
    }
    cmd
}

/// Check for dangerous patterns and return warnings
fn check_dangerous_patterns(command: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let cmd_lower = command.to_lowercase();

    for pattern in DANGEROUS_PATTERNS {
        if cmd_lower.contains(&pattern.to_lowercase()) {
            warnings.push(format!(
                "DANGEROUS: Command contains '{pattern}' which can cause data loss!"
            ));
        }
    }

    // Additional specific warnings
    if cmd_lower.contains("push") && cmd_lower.contains("--force") {
        warnings.push(
            "Force push will overwrite remote history. This cannot be easily undone!".to_string(),
        );
    }

    if cmd_lower.contains("reset --hard") {
        warnings.push("Hard reset will discard all uncommitted changes permanently!".to_string());
    }

    if cmd_lower.contains("clean") && (cmd_lower.contains("-f") || cmd_lower.contains("-d")) {
        warnings.push("Git clean will permanently delete untracked files!".to_string());
    }

    warnings
}

/// Check if a command is destructive
#[allow(dead_code)]
fn is_destructive_command(command: &str) -> bool {
    let cmd_lower = command.to_lowercase();
    DESTRUCTIVE_COMMANDS
        .iter()
        .any(|&c| cmd_lower.starts_with(&c.to_lowercase()))
}

/// Get the current git branch
async fn get_current_branch(working_dir: Option<&str>) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.args(["branch", "--show-current"]);

    if let Some(dir) = working_dir {
        cmd.current_dir(dir);
    }

    let output = cmd.output().await?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_dangerous_patterns() {
        let warnings = check_dangerous_patterns("git push --force origin main");
        assert!(!warnings.is_empty());
        assert!(warnings.iter().any(|w| w.contains("DANGEROUS")));
        assert!(warnings.iter().any(|w| w.contains("Force push")));

        let warnings = check_dangerous_patterns("git reset --hard HEAD~1");
        assert!(!warnings.is_empty());
        assert!(warnings.iter().any(|w| w.contains("Hard reset")));

        let warnings = check_dangerous_patterns("git status");
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_is_destructive_command() {
        assert!(is_destructive_command("push"));
        assert!(is_destructive_command("commit"));
        assert!(is_destructive_command("reset"));
        assert!(is_destructive_command("rebase"));
        assert!(!is_destructive_command("status"));
        assert!(!is_destructive_command("log"));
    }

    #[test]
    fn test_build_full_command() {
        let input = GitInput {
            command: "push".to_string(),
            args: Some(vec![
                "--force".to_string(),
                "origin".to_string(),
                "main".to_string(),
            ]),
            working_dir: None,
        };
        let full = build_full_command(&input);
        assert_eq!(full, "git push --force origin main");
    }
}
