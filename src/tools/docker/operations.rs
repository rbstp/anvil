use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;

use crate::tools::{ToolImpl, ToolResult};

pub struct DockerTool;

/// Commands that are read-only and safe
#[allow(dead_code)]
const SAFE_COMMANDS: &[&str] = &[
    "ps",
    "images",
    "logs",
    "inspect",
    "stats",
    "top",
    "port",
    "diff",
    "history",
    "version",
    "info",
    "events",
    "search",
    "network ls",
    "volume ls",
];

/// Commands that modify state and require confirmation
const DESTRUCTIVE_COMMANDS: &[&str] = &[
    "rm",
    "rmi",
    "stop",
    "kill",
    "restart",
    "pause",
    "unpause",
    "prune",
    "build",
    "push",
    "tag",
    "create",
    "run",
    "start",
    "exec",
    "cp",
    "commit",
    "network rm",
    "volume rm",
];

/// Patterns that are especially dangerous
const DANGEROUS_PATTERNS: &[&str] = &[
    "system prune",
    "image prune",
    "container prune",
    "volume prune",
    "network prune",
    "rm -f",
    "rmi -f",
    "--force",
];

#[derive(Deserialize)]
struct DockerInput {
    /// The docker subcommand (ps, images, run, build, etc.)
    command: String,

    /// Container name or ID (for container-specific commands)
    #[serde(default)]
    container: Option<String>,

    /// Image name or ID (for image-specific commands)
    #[serde(default)]
    image: Option<String>,

    /// Additional arguments for the command
    #[serde(default)]
    args: Option<Vec<String>>,

    /// Follow logs (for logs command) - currently not supported in sync mode
    #[serde(default)]
    #[allow(dead_code)]
    follow: bool,

    /// Number of tail lines (for logs command)
    #[serde(default)]
    tail: Option<String>,
}

#[async_trait]
impl ToolImpl for DockerTool {
    fn name(&self) -> &'static str {
        "docker"
    }

    fn description(&self) -> &'static str {
        "Execute docker commands for container management. \
         Supports ps, images, logs, run, build, stop, rm, and more. \
         Safety features: destructive commands require confirmation, \
         prune commands trigger extra warnings."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The docker subcommand (ps, images, logs, run, build, etc.)",
                    "enum": [
                        "ps", "images", "logs", "inspect", "stats", "top", "port",
                        "diff", "history", "version", "info", "events", "search",
                        "run", "build", "pull", "push", "tag",
                        "start", "stop", "restart", "kill", "pause", "unpause",
                        "rm", "rmi", "create", "exec", "cp", "commit",
                        "network", "volume", "system", "image", "container"
                    ]
                },
                "container": {
                    "type": "string",
                    "description": "Container name or ID (for container-specific commands)"
                },
                "image": {
                    "type": "string",
                    "description": "Image name or ID (for image-specific commands)"
                },
                "args": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Additional arguments for the command"
                },
                "follow": {
                    "type": "boolean",
                    "description": "Follow logs in real-time (for logs command)",
                    "default": false
                },
                "tail": {
                    "type": "string",
                    "description": "Number of lines to show from the end of logs (e.g., '100', 'all')"
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: DockerInput = serde_json::from_value(input)?;

        // Check if docker is available
        if which::which("docker").is_err() {
            return Ok(ToolResult::error(
                "docker is not installed or not in PATH. Please install Docker first.",
            ));
        }

        // Build the command
        let mut cmd = Command::new("docker");
        cmd.arg(&input.command);

        // Handle command-specific logic
        match input.command.as_str() {
            "logs" => {
                if let Some(ref container) = input.container {
                    if let Some(ref tail) = input.tail {
                        cmd.args(["--tail", tail]);
                    }
                    // Note: follow (-f) is intentionally not supported in non-streaming mode
                    // as it would hang indefinitely
                    cmd.arg(container);
                } else {
                    return Ok(ToolResult::error(
                        "Container name or ID is required for 'logs' command",
                    ));
                }
            }
            "inspect" | "stop" | "start" | "restart" | "kill" | "rm" | "pause" | "unpause" => {
                if let Some(ref container) = input.container {
                    cmd.arg(container);
                } else if input.args.is_none() {
                    return Ok(ToolResult::error(format!(
                        "Container name or ID is required for '{}' command",
                        input.command
                    )));
                }
            }
            "rmi" | "history" | "tag" | "push" => {
                if let Some(ref image) = input.image {
                    cmd.arg(image);
                } else if input.args.is_none() {
                    return Ok(ToolResult::error(format!(
                        "Image name or ID is required for '{}' command",
                        input.command
                    )));
                }
            }
            "run" => {
                if input.image.is_none() && input.args.as_ref().is_none_or(|a| a.is_empty()) {
                    return Ok(ToolResult::error(
                        "Image name is required for 'run' command",
                    ));
                }
            }
            "ps" | "images" => {
                // Add -a flag by default to show all containers/images
                if !input
                    .args
                    .as_ref()
                    .is_some_and(|a| a.iter().any(|arg| arg == "-a" || arg == "--all"))
                {
                    cmd.arg("-a");
                }
            }
            _ => {}
        }

        // Add additional arguments
        if let Some(ref args) = input.args {
            for arg in args {
                cmd.arg(arg);
            }
        }

        // Add image for run command (must be last before command args)
        if input.command == "run" {
            if let Some(ref image) = input.image {
                cmd.arg(image);
            }
        }

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // Check for dangerous patterns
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

        if output.status.success() {
            result.push_str(&stdout);
            if !stderr.is_empty() && !stderr.trim().is_empty() {
                result.push_str("\n--- stderr ---\n");
                result.push_str(&stderr);
            }
            Ok(ToolResult::success(result))
        } else {
            result.push_str(&format!(
                "docker {} failed with exit code {}\n\n",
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
        true
    }
}

/// Build the full command string for pattern matching
fn build_full_command(input: &DockerInput) -> String {
    let mut cmd = format!("docker {}", input.command);
    if let Some(ref container) = input.container {
        cmd.push(' ');
        cmd.push_str(container);
    }
    if let Some(ref image) = input.image {
        cmd.push(' ');
        cmd.push_str(image);
    }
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
                "DANGEROUS: Command contains '{pattern}' which may cause data loss!"
            ));
        }
    }

    // Additional specific warnings
    if cmd_lower.contains("prune") {
        warnings.push("Prune commands will permanently delete unused Docker objects!".to_string());
    }

    if cmd_lower.contains("rm") && cmd_lower.contains("-f") {
        warnings.push("Force remove will not wait for graceful shutdown!".to_string());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_dangerous_patterns() {
        let warnings = check_dangerous_patterns("docker system prune -a");
        assert!(!warnings.is_empty());
        assert!(warnings.iter().any(|w| w.contains("DANGEROUS")));
        assert!(warnings.iter().any(|w| w.contains("Prune")));

        let warnings = check_dangerous_patterns("docker rm -f container1");
        assert!(!warnings.is_empty());

        let warnings = check_dangerous_patterns("docker ps");
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_is_destructive_command() {
        assert!(is_destructive_command("rm"));
        assert!(is_destructive_command("rmi"));
        assert!(is_destructive_command("stop"));
        assert!(is_destructive_command("prune"));
        assert!(!is_destructive_command("ps"));
        assert!(!is_destructive_command("images"));
    }

    #[test]
    fn test_build_full_command() {
        let input = DockerInput {
            command: "run".to_string(),
            container: None,
            image: Some("nginx:latest".to_string()),
            args: Some(vec![
                "-d".to_string(),
                "-p".to_string(),
                "80:80".to_string(),
            ]),
            follow: false,
            tail: None,
        };
        let full = build_full_command(&input);
        assert!(full.contains("docker run"));
        assert!(full.contains("nginx:latest"));
        assert!(full.contains("-d"));
    }
}
