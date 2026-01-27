use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;

use crate::tools::{ToolImpl, ToolResult};

pub struct KubectlTool;

/// Commands that are read-only and safe to execute without confirmation
#[allow(dead_code)] // Will be used for auto-approval feature
const SAFE_COMMANDS: &[&str] = &[
    "get",
    "describe",
    "logs",
    "explain",
    "api-resources",
    "api-versions",
    "cluster-info",
    "top",
    "version",
    "config",
    "auth",
];

/// Commands that modify resources and require confirmation
const DESTRUCTIVE_COMMANDS: &[&str] = &[
    "delete", "drain", "cordon", "uncordon", "taint", "label", "annotate", "patch", "replace",
    "apply", "create", "edit", "scale", "rollout", "set", "expose", "run",
];

/// Namespaces that are considered production and require extra confirmation
const DEFAULT_PROD_NAMESPACES: &[&str] = &["prod", "production", "prd", "live"];

#[derive(Deserialize)]
struct KubectlInput {
    /// The kubectl subcommand (get, describe, apply, delete, etc.)
    command: String,

    /// Resource type (pods, deployments, services, etc.)
    #[serde(default)]
    resource: Option<String>,

    /// Resource name
    #[serde(default)]
    name: Option<String>,

    /// Namespace (-n flag)
    #[serde(default)]
    namespace: Option<String>,

    /// Kubernetes context (--context flag)
    #[serde(default)]
    context: Option<String>,

    /// Output format (-o flag: json, yaml, wide, name, etc.)
    #[serde(default)]
    output: Option<String>,

    /// Label selector (-l flag)
    #[serde(default)]
    selector: Option<String>,

    /// Field selector (--field-selector flag)
    #[serde(default)]
    field_selector: Option<String>,

    /// Use all namespaces (-A flag)
    #[serde(default)]
    all_namespaces: bool,

    /// Additional raw arguments for complex commands
    #[serde(default)]
    raw_args: Option<String>,

    /// For apply/delete: enable dry-run mode (defaults to true for safety)
    #[serde(default = "default_dry_run")]
    dry_run: bool,

    /// Input content for apply command (YAML/JSON manifest)
    #[serde(default)]
    stdin: Option<String>,
}

fn default_dry_run() -> bool {
    true
}

#[async_trait]
impl ToolImpl for KubectlTool {
    fn name(&self) -> &'static str {
        "kubectl"
    }

    fn description(&self) -> &'static str {
        "Execute kubectl commands for Kubernetes cluster management. \
         Supports get, describe, logs, apply, delete, and other kubectl operations. \
         Safety features: destructive commands require confirmation, \
         production namespaces trigger warnings, apply/delete use dry-run by default."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The kubectl subcommand (get, describe, apply, delete, logs, etc.)",
                    "enum": [
                        "get", "describe", "logs", "explain", "api-resources", "api-versions",
                        "cluster-info", "top", "version", "config", "auth",
                        "apply", "delete", "create", "patch", "replace", "edit",
                        "scale", "rollout", "set", "expose", "run", "exec",
                        "drain", "cordon", "uncordon", "taint", "label", "annotate",
                        "port-forward", "cp"
                    ]
                },
                "resource": {
                    "type": "string",
                    "description": "Resource type (pods, deployments, services, configmaps, secrets, nodes, etc.)"
                },
                "name": {
                    "type": "string",
                    "description": "Name of the specific resource"
                },
                "namespace": {
                    "type": "string",
                    "description": "Kubernetes namespace (-n flag)"
                },
                "context": {
                    "type": "string",
                    "description": "Kubernetes context to use (--context flag)"
                },
                "output": {
                    "type": "string",
                    "description": "Output format (-o flag)",
                    "enum": ["json", "yaml", "wide", "name", "custom-columns", "jsonpath"]
                },
                "selector": {
                    "type": "string",
                    "description": "Label selector (-l flag), e.g. 'app=nginx,env=prod'"
                },
                "field_selector": {
                    "type": "string",
                    "description": "Field selector (--field-selector flag), e.g. 'status.phase=Running'"
                },
                "all_namespaces": {
                    "type": "boolean",
                    "description": "Query across all namespaces (-A flag)",
                    "default": false
                },
                "raw_args": {
                    "type": "string",
                    "description": "Additional raw arguments for complex commands (use sparingly)"
                },
                "dry_run": {
                    "type": "boolean",
                    "description": "Enable dry-run mode for apply/delete (default: true for safety)",
                    "default": true
                },
                "stdin": {
                    "type": "string",
                    "description": "YAML/JSON content to pipe to kubectl (for apply -f -)"
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: KubectlInput = serde_json::from_value(input)?;

        // Check if kubectl is available
        if which::which("kubectl").is_err() {
            return Ok(ToolResult::error(
                "kubectl is not installed or not in PATH. Please install kubectl first.",
            ));
        }

        // Build the command
        let mut cmd = Command::new("kubectl");
        cmd.arg(&input.command);

        // Add resource type if provided
        if let Some(ref resource) = input.resource {
            cmd.arg(resource);
        }

        // Add resource name if provided
        if let Some(ref name) = input.name {
            cmd.arg(name);
        }

        // Add namespace
        if let Some(ref ns) = input.namespace {
            cmd.args(["-n", ns]);
        }

        // Add context
        if let Some(ref ctx) = input.context {
            cmd.args(["--context", ctx]);
        }

        // Add output format
        if let Some(ref output) = input.output {
            cmd.args(["-o", output]);
        }

        // Add label selector
        if let Some(ref selector) = input.selector {
            cmd.args(["-l", selector]);
        }

        // Add field selector
        if let Some(ref field_selector) = input.field_selector {
            cmd.args(["--field-selector", field_selector]);
        }

        // Add all-namespaces flag
        if input.all_namespaces {
            cmd.arg("-A");
        }

        // Add dry-run for apply/delete commands
        let command_lower = input.command.to_lowercase();
        if (command_lower == "apply" || command_lower == "delete" || command_lower == "create")
            && input.dry_run
        {
            cmd.args(["--dry-run=client"]);
        }

        // Handle stdin for apply command
        if let Some(ref _stdin_content) = input.stdin {
            if command_lower == "apply" || command_lower == "create" {
                cmd.args(["-f", "-"]);
                cmd.stdin(Stdio::piped());
            }
        }

        // Add raw arguments if provided
        if let Some(ref raw_args) = input.raw_args {
            // Split raw args safely
            let args: Vec<&str> = raw_args.split_whitespace().collect();
            for arg in args {
                cmd.arg(arg);
            }
        }

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // Execute the command
        let output = if let Some(stdin_content) = input.stdin {
            use tokio::io::AsyncWriteExt;

            let mut child = cmd.spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(stdin_content.as_bytes()).await?;
                stdin.shutdown().await?;
            }
            child.wait_with_output().await?
        } else {
            cmd.output().await?
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Build result message
        let mut result = String::new();

        // Add safety warnings
        if let Some(ref ns) = input.namespace {
            if is_production_namespace(ns) {
                result.push_str(&format!(
                    "⚠️  WARNING: Operating on production namespace '{ns}'\n\n"
                ));
            }
        }

        if input.dry_run && is_destructive_command(&input.command) {
            result.push_str(
                "ℹ️  DRY-RUN MODE: No changes were made. Set dry_run=false to execute.\n\n",
            );
        }

        // Add current context info for awareness
        if let Ok(context_output) = get_current_context().await {
            result.push_str(&format!("📍 Context: {}\n", context_output.trim()));
            if let Some(ref ns) = input.namespace {
                result.push_str(&format!("📁 Namespace: {ns}\n"));
            }
            result.push('\n');
        }

        if output.status.success() {
            result.push_str(&stdout);
            if !stderr.is_empty() {
                result.push_str("\n--- stderr ---\n");
                result.push_str(&stderr);
            }
            Ok(ToolResult::success(result))
        } else {
            result.push_str(&format!(
                "kubectl {} failed with exit code {}\n\n",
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
        // Always require confirmation - the agent will decide based on the command
        // Actually, we should check the input to determine this, but we don't have
        // access to it here. The registry handles this at a higher level.
        // For safety, we return true and let safe commands be auto-approved.
        true
    }
}

/// Check if a command is safe (read-only)
#[allow(dead_code)] // Will be used for auto-approval feature
fn is_safe_command(command: &str) -> bool {
    SAFE_COMMANDS
        .iter()
        .any(|&c| command.eq_ignore_ascii_case(c))
}

/// Check if a command is destructive
fn is_destructive_command(command: &str) -> bool {
    DESTRUCTIVE_COMMANDS
        .iter()
        .any(|&c| command.eq_ignore_ascii_case(c))
}

/// Check if a namespace is considered production
fn is_production_namespace(namespace: &str) -> bool {
    let ns_lower = namespace.to_lowercase();
    DEFAULT_PROD_NAMESPACES
        .iter()
        .any(|&p| ns_lower == p || ns_lower.contains(p))
}

/// Get the current kubectl context
async fn get_current_context() -> Result<String> {
    let output = Command::new("kubectl")
        .args(["config", "current-context"])
        .output()
        .await?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_safe_command() {
        assert!(is_safe_command("get"));
        assert!(is_safe_command("GET"));
        assert!(is_safe_command("describe"));
        assert!(is_safe_command("logs"));
        assert!(!is_safe_command("delete"));
        assert!(!is_safe_command("apply"));
    }

    #[test]
    fn test_is_destructive_command() {
        assert!(is_destructive_command("delete"));
        assert!(is_destructive_command("DELETE"));
        assert!(is_destructive_command("apply"));
        assert!(is_destructive_command("drain"));
        assert!(!is_destructive_command("get"));
        assert!(!is_destructive_command("describe"));
    }

    #[test]
    fn test_is_production_namespace() {
        assert!(is_production_namespace("prod"));
        assert!(is_production_namespace("production"));
        assert!(is_production_namespace("PRODUCTION"));
        assert!(is_production_namespace("my-prod-app"));
        assert!(!is_production_namespace("staging"));
        assert!(!is_production_namespace("dev"));
        assert!(!is_production_namespace("default"));
    }
}
