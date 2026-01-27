use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;

use crate::tools::{ToolImpl, ToolResult};

pub struct TerraformTool;

/// Commands that are read-only and safe
#[allow(dead_code)]
const SAFE_COMMANDS: &[&str] = &[
    "init",
    "plan",
    "validate",
    "fmt",
    "version",
    "providers",
    "output",
    "show",
    "state list",
    "state show",
    "graph",
    "workspace list",
    "workspace show",
];

/// Commands that modify state and require confirmation
const DESTRUCTIVE_COMMANDS: &[&str] = &[
    "apply",
    "destroy",
    "import",
    "taint",
    "untaint",
    "state mv",
    "state rm",
    "state push",
    "state replace-provider",
    "workspace new",
    "workspace delete",
    "workspace select",
    "force-unlock",
];

/// Patterns that are especially dangerous
const DANGEROUS_PATTERNS: &[&str] = &["destroy", "-auto-approve", "state rm", "force-unlock"];

#[derive(Deserialize)]
struct TerraformInput {
    /// The terraform subcommand (init, plan, apply, destroy, etc.)
    command: String,

    /// Working directory containing terraform files
    #[serde(default)]
    working_dir: Option<String>,

    /// Path to tfvars file (-var-file flag)
    #[serde(default)]
    var_file: Option<String>,

    /// Variable definitions (-var flag)
    #[serde(default)]
    vars: Option<Vec<String>>,

    /// Target specific resources (-target flag)
    #[serde(default)]
    target: Option<Vec<String>>,

    /// Auto-approve for apply/destroy (DANGEROUS - defaults to false)
    #[serde(default)]
    auto_approve: bool,

    /// Additional raw arguments
    #[serde(default)]
    args: Option<Vec<String>>,

    /// Terraform workspace to use
    #[serde(default)]
    workspace: Option<String>,
}

#[async_trait]
impl ToolImpl for TerraformTool {
    fn name(&self) -> &'static str {
        "terraform"
    }

    fn description(&self) -> &'static str {
        "Execute terraform commands for infrastructure as code management. \
         Supports init, plan, apply, destroy, state operations, and more. \
         Safety features: apply/destroy require confirmation, \
         auto-approve is disabled by default, destroy triggers extra warnings."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The terraform subcommand (init, plan, apply, destroy, etc.)",
                    "enum": [
                        "init", "plan", "apply", "destroy", "validate", "fmt",
                        "version", "providers", "output", "show", "refresh",
                        "state", "import", "taint", "untaint", "graph",
                        "workspace", "force-unlock", "login", "logout"
                    ]
                },
                "working_dir": {
                    "type": "string",
                    "description": "Working directory containing terraform configuration files"
                },
                "var_file": {
                    "type": "string",
                    "description": "Path to terraform.tfvars file (-var-file flag)"
                },
                "vars": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Variable definitions in 'key=value' format (-var flag)"
                },
                "target": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Target specific resources (-target flag)"
                },
                "auto_approve": {
                    "type": "boolean",
                    "description": "Skip interactive approval for apply/destroy (DANGEROUS, default: false)",
                    "default": false
                },
                "args": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Additional arguments for the command"
                },
                "workspace": {
                    "type": "string",
                    "description": "Terraform workspace to use"
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: TerraformInput = serde_json::from_value(input)?;

        // Check if terraform is available
        if which::which("terraform").is_err() {
            return Ok(ToolResult::error(
                "terraform is not installed or not in PATH. Please install Terraform first.",
            ));
        }

        // Handle workspace selection first if specified
        if let Some(ref workspace) = input.workspace {
            let workspace_result = select_workspace(workspace, input.working_dir.as_deref()).await;
            if let Err(e) = workspace_result {
                return Ok(ToolResult::error(format!(
                    "Failed to select workspace '{workspace}': {e}"
                )));
            }
        }

        // Build the command
        let mut cmd = Command::new("terraform");
        cmd.arg(&input.command);

        // Set working directory if provided
        if let Some(ref working_dir) = input.working_dir {
            cmd.current_dir(working_dir);
        }

        // Add var file
        if let Some(ref var_file) = input.var_file {
            cmd.args(["-var-file", var_file]);
        }

        // Add variable definitions
        if let Some(ref vars) = input.vars {
            for var in vars {
                cmd.args(["-var", var]);
            }
        }

        // Add target resources
        if let Some(ref targets) = input.target {
            for target in targets {
                cmd.args(["-target", target]);
            }
        }

        // Handle auto-approve (with extra warnings)
        let command_lower = input.command.to_lowercase();
        if (command_lower == "apply" || command_lower == "destroy") && input.auto_approve {
            cmd.arg("-auto-approve");
        }

        // Add color=always for better output
        if !input.command.starts_with("state") && input.command != "version" {
            cmd.arg("-no-color"); // Use no-color for better parsing in terminal
        }

        // Add additional arguments
        if let Some(ref args) = input.args {
            for arg in args {
                cmd.arg(arg);
            }
        }

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // Check for dangerous patterns
        let full_command = build_full_command(&input);
        let warnings = check_dangerous_patterns(&full_command, &input);

        let output = cmd.output().await?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Build result message
        let mut result = String::new();

        // Add warnings if any
        if !warnings.is_empty() {
            for warning in &warnings {
                result.push_str(&format!("⚠️  {warning}\n"));
            }
            result.push('\n');
        }

        // Add current workspace info
        if let Ok(workspace) = get_current_workspace(input.working_dir.as_deref()).await {
            result.push_str(&format!("📍 Workspace: {}\n\n", workspace.trim()));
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
                "terraform {} failed with exit code {}\n\n",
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
fn build_full_command(input: &TerraformInput) -> String {
    let mut cmd = format!("terraform {}", input.command);
    if let Some(ref args) = input.args {
        for arg in args {
            cmd.push(' ');
            cmd.push_str(arg);
        }
    }
    if input.auto_approve {
        cmd.push_str(" -auto-approve");
    }
    cmd
}

/// Check for dangerous patterns and return warnings
fn check_dangerous_patterns(command: &str, input: &TerraformInput) -> Vec<String> {
    let mut warnings = Vec::new();
    let cmd_lower = command.to_lowercase();

    for pattern in DANGEROUS_PATTERNS {
        if cmd_lower.contains(&pattern.to_lowercase()) {
            warnings.push(format!(
                "DANGEROUS: Command contains '{pattern}' which may cause infrastructure changes!"
            ));
        }
    }

    // Specific warnings
    if cmd_lower.contains("destroy") {
        warnings.push(
            "⛔ DESTROY will permanently remove infrastructure! This cannot be easily undone!"
                .to_string(),
        );
    }

    if input.auto_approve {
        warnings.push(
            "AUTO-APPROVE enabled: Changes will be applied without interactive confirmation!"
                .to_string(),
        );
    }

    if cmd_lower.contains("state rm") {
        warnings.push(
            "State remove will delete resources from Terraform state without destroying them!"
                .to_string(),
        );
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

/// Get the current terraform workspace
async fn get_current_workspace(working_dir: Option<&str>) -> Result<String> {
    let mut cmd = Command::new("terraform");
    cmd.args(["workspace", "show"]);

    if let Some(dir) = working_dir {
        cmd.current_dir(dir);
    }

    let output = cmd.output().await?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Select a terraform workspace
async fn select_workspace(workspace: &str, working_dir: Option<&str>) -> Result<()> {
    let mut cmd = Command::new("terraform");
    cmd.args(["workspace", "select", workspace]);

    if let Some(dir) = working_dir {
        cmd.current_dir(dir);
    }

    let output = cmd.output().await?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("{stderr}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_dangerous_patterns() {
        let input = TerraformInput {
            command: "destroy".to_string(),
            working_dir: None,
            var_file: None,
            vars: None,
            target: None,
            auto_approve: true,
            args: None,
            workspace: None,
        };
        let warnings = check_dangerous_patterns("terraform destroy -auto-approve", &input);
        assert!(!warnings.is_empty());
        assert!(warnings.iter().any(|w| w.contains("DESTROY")));
        assert!(warnings.iter().any(|w| w.contains("AUTO-APPROVE")));
    }

    #[test]
    fn test_is_destructive_command() {
        assert!(is_destructive_command("apply"));
        assert!(is_destructive_command("destroy"));
        assert!(is_destructive_command("import"));
        assert!(!is_destructive_command("plan"));
        assert!(!is_destructive_command("init"));
    }

    #[test]
    fn test_build_full_command() {
        let input = TerraformInput {
            command: "apply".to_string(),
            working_dir: None,
            var_file: None,
            vars: None,
            target: Some(vec!["aws_instance.web".to_string()]),
            auto_approve: false,
            args: Some(vec!["-parallelism=10".to_string()]),
            workspace: None,
        };
        let full = build_full_command(&input);
        assert!(full.contains("terraform apply"));
        assert!(full.contains("-parallelism=10"));
    }
}
