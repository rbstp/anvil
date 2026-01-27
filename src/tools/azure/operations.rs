use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;

use crate::tools::{ToolImpl, ToolResult};

pub struct AzureTool;

/// Commands that are read-only and safe
#[allow(dead_code)]
const SAFE_COMMANDS: &[&str] = &[
    "account",
    "group list",
    "resource list",
    "vm list",
    "webapp list",
    "aks list",
    "acr list",
    "storage account list",
    "keyvault list",
    "network vnet list",
    "network nsg list",
    "ad user list",
    "ad group list",
    "role assignment list",
    "monitor",
    "advisor",
    "graph",
    "version",
    "configure",
];

/// Commands that modify state and require confirmation
const DESTRUCTIVE_COMMANDS: &[&str] = &[
    "delete",
    "remove",
    "stop",
    "deallocate",
    "restart",
    "redeploy",
    "create",
    "update",
    "set",
    "start",
    "apply",
    "purge",
    "restore",
    "scale",
];

/// Patterns that are especially dangerous
const DANGEROUS_PATTERNS: &[&str] = &[
    "delete",
    "purge",
    "--force",
    "--yes",
    "-y",
    "group delete",
    "vm delete",
    "aks delete",
    "webapp delete",
    "storage account delete",
    "keyvault delete",
    "keyvault purge",
];

/// Resource groups that are typically production
const PROD_RESOURCE_GROUPS: &[&str] = &["prod", "production", "prd", "live", "main"];

#[derive(Deserialize)]
struct AzureInput {
    /// The az command group (vm, aks, acr, webapp, group, storage, keyvault, network, etc.)
    group: String,

    /// The subcommand within the group (list, show, create, delete, start, stop, etc.)
    command: String,

    /// Resource group name (-g or --resource-group)
    #[serde(default)]
    resource_group: Option<String>,

    /// Resource name (-n or --name)
    #[serde(default)]
    name: Option<String>,

    /// Subscription ID or name (--subscription)
    #[serde(default)]
    subscription: Option<String>,

    /// Output format (-o flag: json, table, tsv, yaml, jsonc, none)
    #[serde(default = "default_output")]
    output: String,

    /// Additional arguments for complex commands
    #[serde(default)]
    args: Option<Vec<String>>,

    /// Query string for filtering output (--query)
    #[serde(default)]
    query: Option<String>,

    /// Skip confirmation for destructive operations (--yes/-y) - defaults to false for safety
    #[serde(default)]
    yes: bool,
}

fn default_output() -> String {
    "json".to_string()
}

#[async_trait]
impl ToolImpl for AzureTool {
    fn name(&self) -> &'static str {
        "az"
    }

    fn description(&self) -> &'static str {
        "Execute Azure CLI (az) commands for Azure resource management. \
         Supports all Azure resource types: VMs, AKS clusters, App Services, Storage, \
         Key Vault, Networking, and more. \
         Safety features: destructive commands require confirmation, \
         production resource groups trigger warnings, delete commands require explicit --yes."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["group", "command"],
            "properties": {
                "group": {
                    "type": "string",
                    "description": "The az command group (vm, aks, acr, webapp, group, storage, keyvault, network, ad, etc.)",
                    "enum": [
                        "account", "group", "resource",
                        "vm", "vmss", "aks", "acr",
                        "webapp", "appservice", "functionapp",
                        "storage", "keyvault", "network",
                        "ad", "role", "identity",
                        "monitor", "log-analytics", "advisor",
                        "sql", "cosmosdb", "redis",
                        "servicebus", "eventhubs",
                        "container", "containerapp",
                        "apim", "cdn", "frontdoor",
                        "backup", "site-recovery",
                        "policy", "blueprint", "graph"
                    ]
                },
                "command": {
                    "type": "string",
                    "description": "The subcommand within the group (list, show, create, delete, start, stop, update, etc.)"
                },
                "resource_group": {
                    "type": "string",
                    "description": "Azure resource group name (-g/--resource-group)"
                },
                "name": {
                    "type": "string",
                    "description": "Resource name (-n/--name)"
                },
                "subscription": {
                    "type": "string",
                    "description": "Subscription ID or name (--subscription)"
                },
                "output": {
                    "type": "string",
                    "description": "Output format (-o flag)",
                    "enum": ["json", "table", "tsv", "yaml", "jsonc", "none"],
                    "default": "json"
                },
                "args": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Additional arguments (e.g., ['--location', 'eastus', '--sku', 'Standard'])"
                },
                "query": {
                    "type": "string",
                    "description": "JMESPath query string for filtering output (--query)"
                },
                "yes": {
                    "type": "boolean",
                    "description": "Skip confirmation for destructive operations (--yes). Default: false for safety.",
                    "default": false
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: AzureInput = serde_json::from_value(input)?;

        // Check if az CLI is available
        if which::which("az").is_err() {
            return Ok(ToolResult::error(
                "Azure CLI (az) is not installed or not in PATH.\n\
                 Install: https://docs.microsoft.com/en-us/cli/azure/install-azure-cli",
            ));
        }

        // Build the command
        let mut cmd = Command::new("az");
        cmd.arg(&input.group);
        cmd.arg(&input.command);

        // Add resource group
        if let Some(ref rg) = input.resource_group {
            cmd.args(["-g", rg]);
        }

        // Add name
        if let Some(ref name) = input.name {
            cmd.args(["-n", name]);
        }

        // Add subscription
        if let Some(ref sub) = input.subscription {
            cmd.args(["--subscription", sub]);
        }

        // Add output format
        cmd.args(["-o", &input.output]);

        // Add query if provided
        if let Some(ref query) = input.query {
            cmd.args(["--query", query]);
        }

        // Add --yes for destructive commands if explicitly requested
        if input.yes && is_destructive_command(&input.command) {
            cmd.arg("--yes");
        }

        // Add additional arguments
        if let Some(ref args) = input.args {
            for arg in args {
                cmd.arg(arg);
            }
        }

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // Check for dangerous patterns and build warnings
        let full_command = build_full_command(&input);
        let warnings = check_dangerous_patterns(&full_command, &input);

        let output = cmd.output().await?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Build result message
        let mut result = String::new();

        // Add current subscription info for awareness
        if let Ok(sub_info) = get_current_subscription().await {
            result.push_str(&format!("📍 Subscription: {}\n", sub_info.trim()));
            if let Some(ref rg) = input.resource_group {
                result.push_str(&format!("📁 Resource Group: {rg}\n"));
            }
            result.push('\n');
        }

        // Add warnings if any
        if !warnings.is_empty() {
            for warning in warnings {
                result.push_str(&format!("⚠️  {warning}\n"));
            }
            result.push('\n');
        }

        // Add dry-run note for destructive commands without --yes
        if is_destructive_command(&input.command)
            && !input.yes
            && (input.command.contains("delete") || input.command.contains("purge"))
        {
            result.push_str("ℹ️  Set yes=true to actually execute this destructive command.\n\n");
        }

        if output.status.success() {
            result.push_str(&stdout);
            if !stderr.is_empty() && !stderr.trim().is_empty() {
                // Azure CLI often outputs warnings/info to stderr even on success
                let stderr_lower = stderr.to_lowercase();
                if stderr_lower.contains("error") || stderr_lower.contains("failed") {
                    result.push_str("\n--- stderr ---\n");
                    result.push_str(&stderr);
                }
            }
            Ok(ToolResult::success(result))
        } else {
            result.push_str(&format!(
                "az {} {} failed with exit code {}\n\n",
                input.group,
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
        // Always require confirmation - the registry will handle this
        true
    }
}

/// Get the current Azure subscription
async fn get_current_subscription() -> Result<String> {
    let output = Command::new("az")
        .args(["account", "show", "--query", "name", "-o", "tsv"])
        .output()
        .await?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Build the full command string for pattern matching
fn build_full_command(input: &AzureInput) -> String {
    let mut cmd = format!("az {} {}", input.group, input.command);
    if let Some(ref rg) = input.resource_group {
        cmd.push_str(&format!(" -g {rg}"));
    }
    if let Some(ref name) = input.name {
        cmd.push_str(&format!(" -n {name}"));
    }
    if let Some(ref args) = input.args {
        for arg in args {
            cmd.push(' ');
            cmd.push_str(arg);
        }
    }
    if input.yes {
        cmd.push_str(" --yes");
    }
    cmd
}

/// Check for dangerous patterns and return warnings
fn check_dangerous_patterns(command: &str, input: &AzureInput) -> Vec<String> {
    let mut warnings = Vec::new();
    let cmd_lower = command.to_lowercase();

    for pattern in DANGEROUS_PATTERNS {
        if cmd_lower.contains(&pattern.to_lowercase()) {
            warnings.push(format!(
                "DANGEROUS: Command contains '{pattern}' which may cause permanent changes!"
            ));
        }
    }

    // Check for production resource group
    if let Some(ref rg) = input.resource_group {
        let rg_lower = rg.to_lowercase();
        for prod_pattern in PROD_RESOURCE_GROUPS {
            if rg_lower.contains(prod_pattern) {
                warnings.push(format!(
                    "WARNING: Operating on resource group '{rg}' which appears to be production!"
                ));
                break;
            }
        }
    }

    // Resource group deletion is especially dangerous
    if input.group == "group" && input.command == "delete" {
        warnings.push(
            "CRITICAL: Resource group deletion will delete ALL resources in the group!".to_string(),
        );
    }

    // Key Vault purge is irreversible
    if input.group == "keyvault" && cmd_lower.contains("purge") {
        warnings.push(
            "CRITICAL: Key Vault purge is IRREVERSIBLE and cannot be recovered!".to_string(),
        );
    }

    warnings
}

/// Check if a command is destructive
fn is_destructive_command(command: &str) -> bool {
    let cmd_lower = command.to_lowercase();
    DESTRUCTIVE_COMMANDS
        .iter()
        .any(|&c| cmd_lower.contains(&c.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_dangerous_patterns() {
        let input = AzureInput {
            group: "group".to_string(),
            command: "delete".to_string(),
            resource_group: Some("my-prod-rg".to_string()),
            name: None,
            subscription: None,
            output: "json".to_string(),
            args: None,
            query: None,
            yes: true,
        };
        let cmd = build_full_command(&input);
        let warnings = check_dangerous_patterns(&cmd, &input);

        assert!(!warnings.is_empty());
        assert!(warnings.iter().any(|w| w.contains("DANGEROUS")));
        assert!(warnings.iter().any(|w| w.contains("production")));
        assert!(warnings.iter().any(|w| w.contains("CRITICAL")));
    }

    #[test]
    fn test_safe_command_no_warnings() {
        let input = AzureInput {
            group: "vm".to_string(),
            command: "list".to_string(),
            resource_group: Some("my-dev-rg".to_string()),
            name: None,
            subscription: None,
            output: "table".to_string(),
            args: None,
            query: None,
            yes: false,
        };
        let cmd = build_full_command(&input);
        let warnings = check_dangerous_patterns(&cmd, &input);

        assert!(warnings.is_empty());
    }

    #[test]
    fn test_is_destructive_command() {
        assert!(is_destructive_command("delete"));
        assert!(is_destructive_command("create"));
        assert!(is_destructive_command("update"));
        assert!(is_destructive_command("stop"));
        assert!(!is_destructive_command("list"));
        assert!(!is_destructive_command("show"));
    }

    #[test]
    fn test_build_full_command() {
        let input = AzureInput {
            group: "vm".to_string(),
            command: "create".to_string(),
            resource_group: Some("my-rg".to_string()),
            name: Some("my-vm".to_string()),
            subscription: None,
            output: "json".to_string(),
            args: Some(vec![
                "--image".to_string(),
                "Ubuntu2204".to_string(),
                "--size".to_string(),
                "Standard_B2s".to_string(),
            ]),
            query: None,
            yes: false,
        };
        let full = build_full_command(&input);
        assert!(full.contains("az vm create"));
        assert!(full.contains("-g my-rg"));
        assert!(full.contains("-n my-vm"));
        assert!(full.contains("--image"));
        assert!(full.contains("Ubuntu2204"));
    }

    #[test]
    fn test_keyvault_purge_warning() {
        let input = AzureInput {
            group: "keyvault".to_string(),
            command: "purge".to_string(),
            resource_group: None,
            name: Some("my-kv".to_string()),
            subscription: None,
            output: "json".to_string(),
            args: None,
            query: None,
            yes: true,
        };
        let cmd = build_full_command(&input);
        let warnings = check_dangerous_patterns(&cmd, &input);

        assert!(warnings.iter().any(|w| w.contains("IRREVERSIBLE")));
    }
}
