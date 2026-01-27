use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::process::Command;
use tokio::io::AsyncReadExt;

use super::{ToolImpl, ToolResult};

pub struct SearchTool;

#[derive(Deserialize)]
struct SearchInput {
    pattern: String,
    #[serde(default = "default_path")]
    path: String,
    #[serde(default)]
    case_sensitive: bool,
    #[serde(default)]
    file_pattern: Option<String>,
    #[serde(default = "default_max_results")]
    max_results: usize,
}

fn default_path() -> String {
    ".".to_string()
}

fn default_max_results() -> usize {
    50
}

#[async_trait]
impl ToolImpl for SearchTool {
    fn name(&self) -> &'static str {
        "search"
    }

    fn description(&self) -> &'static str {
        "Search for text patterns in files using ripgrep (rg). Fast regex search across codebases. \
         Use for finding function definitions, usages, configuration values, error messages, etc. \
         Supports regex patterns and file type filtering."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["pattern"],
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Search pattern (regex supported)"
                },
                "path": {
                    "type": "string",
                    "description": "Directory or file to search in (default: current directory)",
                    "default": "."
                },
                "case_sensitive": {
                    "type": "boolean",
                    "description": "Case sensitive search",
                    "default": false
                },
                "file_pattern": {
                    "type": "string",
                    "description": "Glob pattern to filter files (e.g., '*.rs', '*.yaml')"
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of results to return",
                    "default": 50
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: SearchInput = serde_json::from_value(input)?;

        // Check if ripgrep is available, fall back to grep if not
        let use_rg = which::which("rg").is_ok();

        let mut cmd = if use_rg {
            let mut c = Command::new("rg");
            c.arg("--line-number")
                .arg("--color=never")
                .arg("--no-heading")
                .arg("--with-filename")
                .arg("-m")
                .arg(input.max_results.to_string());

            if !input.case_sensitive {
                c.arg("-i");
            }

            if let Some(pattern) = &input.file_pattern {
                c.arg("-g").arg(pattern);
            }

            c.arg(&input.pattern).arg(&input.path);
            c
        } else {
            // Fallback to grep
            let mut c = Command::new("grep");
            c.arg("-r")
                .arg("-n")
                .arg("--color=never");

            if !input.case_sensitive {
                c.arg("-i");
            }

            c.arg(&input.pattern).arg(&input.path);
            c
        };

        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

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

        // ripgrep returns 1 when no matches found, which is not an error
        if stdout.is_empty() && (status.code() == Some(1) || status.success()) {
            return Ok(ToolResult::success(format!(
                "No matches found for pattern: {}",
                input.pattern
            )));
        }

        if !status.success() && status.code() != Some(1) {
            return Ok(ToolResult::error(format!(
                "Search failed: {}",
                if stderr.is_empty() {
                    "unknown error"
                } else {
                    &stderr
                }
            )));
        }

        // Format output
        let lines: Vec<&str> = stdout.lines().collect();
        let truncated = lines.len() > input.max_results;
        let lines: Vec<&str> = lines.into_iter().take(input.max_results).collect();

        let mut output = format!(
            "Found {} matches for '{}'\n---\n",
            lines.len(),
            input.pattern
        );

        for line in lines {
            output.push_str(line);
            output.push('\n');
        }

        if truncated {
            output.push_str(&format!(
                "\n... (results truncated at {} matches)",
                input.max_results
            ));
        }

        Ok(ToolResult::success(output))
    }

    fn requires_confirmation(&self) -> bool {
        false // Searching is safe
    }
}
