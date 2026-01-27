use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;
use tokio::io::AsyncReadExt;

use super::{ToolImpl, ToolResult};

pub struct BashTool;

#[derive(Deserialize)]
struct BashInput {
    command: String,
    #[serde(default)]
    working_dir: Option<String>,
    #[serde(default = "default_timeout")]
    timeout_seconds: u64,
}

fn default_timeout() -> u64 {
    120
}

#[async_trait]
impl ToolImpl for BashTool {
    fn name(&self) -> &'static str {
        "bash"
    }

    fn description(&self) -> &'static str {
        "Execute a bash command. Use for running shell commands, scripts, kubectl, terraform, \
         git, docker, and other CLI tools. Commands run in the current working directory unless \
         working_dir is specified. Supports pipes, redirects, and shell features."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The bash command to execute"
                },
                "working_dir": {
                    "type": "string",
                    "description": "Working directory for the command (optional)"
                },
                "timeout_seconds": {
                    "type": "integer",
                    "description": "Timeout in seconds (default: 120)",
                    "default": 120
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: BashInput = serde_json::from_value(input)?;

        let mut cmd = Command::new("bash");
        cmd.arg("-c").arg(&input.command);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        if let Some(dir) = &input.working_dir {
            cmd.current_dir(dir);
        }

        // Inherit important env vars for DevOps tools
        cmd.env("TERM", "xterm-256color");
        
        let timeout = tokio::time::Duration::from_secs(input.timeout_seconds);
        
        let result = tokio::time::timeout(timeout, async {
            let mut child = cmd.spawn()?;
            
            let mut stdout = String::new();
            let mut stderr = String::new();

            if let Some(mut out) = child.stdout.take() {
                out.read_to_string(&mut stdout).await?;
            }
            if let Some(mut err) = child.stderr.take() {
                err.read_to_string(&mut stderr).await?;
            }

            let status = child.wait().await?;
            Ok::<_, anyhow::Error>((status, stdout, stderr))
        })
        .await;

        match result {
            Ok(Ok((status, stdout, stderr))) => {
                let mut output = String::new();
                
                if !stdout.is_empty() {
                    output.push_str(&stdout);
                }
                if !stderr.is_empty() {
                    if !output.is_empty() {
                        output.push_str("\n--- stderr ---\n");
                    }
                    output.push_str(&stderr);
                }
                
                if output.is_empty() {
                    output = "(no output)".to_string();
                }

                // Truncate very long outputs
                if output.len() > 50000 {
                    output.truncate(50000);
                    output.push_str("\n... (output truncated)");
                }

                if status.success() {
                    Ok(ToolResult::success(output))
                } else {
                    let code = status.code().unwrap_or(-1);
                    Ok(ToolResult::error(format!(
                        "Command failed with exit code {}\n{}",
                        code, output
                    )))
                }
            }
            Ok(Err(e)) => Ok(ToolResult::error(format!("Failed to execute: {}", e))),
            Err(_) => Ok(ToolResult::error(format!(
                "Command timed out after {} seconds",
                input.timeout_seconds
            ))),
        }
    }

    fn requires_confirmation(&self) -> bool {
        true // Always confirm bash commands
    }
}
