use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use tokio::fs;

use super::{ToolImpl, ToolResult};

pub struct ReadFileTool;

#[derive(Deserialize)]
struct ReadFileInput {
    path: String,
    #[serde(default)]
    start_line: Option<usize>,
    #[serde(default)]
    end_line: Option<usize>,
}

#[async_trait]
impl ToolImpl for ReadFileTool {
    fn name(&self) -> &'static str {
        "read_file"
    }

    fn description(&self) -> &'static str {
        "Read the contents of a file. Supports reading entire files or specific line ranges. \
         Returns the file content with line numbers for easy reference. Use for examining \
         source code, configuration files, logs, manifests, etc."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["path"],
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to read (relative or absolute)"
                },
                "start_line": {
                    "type": "integer",
                    "description": "Start line number (1-indexed, optional)"
                },
                "end_line": {
                    "type": "integer",
                    "description": "End line number (1-indexed, inclusive, optional)"
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: ReadFileInput = serde_json::from_value(input)?;
        let path = Path::new(&input.path);

        // Check if file exists
        if !path.exists() {
            return Ok(ToolResult::error(format!("File not found: {}", input.path)));
        }

        // Check if it's a file
        if !path.is_file() {
            return Ok(ToolResult::error(format!("Not a file: {}", input.path)));
        }

        // Read file content
        let content = match fs::read_to_string(path).await {
            Ok(c) => c,
            Err(e) => {
                // Try reading as bytes for binary detection
                if let Ok(bytes) = fs::read(path).await {
                    if bytes.iter().take(8192).any(|&b| b == 0) {
                        return Ok(ToolResult::error(format!(
                            "Binary file detected: {} ({} bytes)",
                            input.path,
                            bytes.len()
                        )));
                    }
                }
                return Ok(ToolResult::error(format!("Failed to read file: {e}")));
            }
        };

        let lines: Vec<&str> = content.lines().collect();
        let total_lines = lines.len();

        // Apply line range if specified
        let start = input.start_line.map(|n| n.saturating_sub(1)).unwrap_or(0);
        let end = input
            .end_line
            .map(|n| n.min(total_lines))
            .unwrap_or(total_lines);

        if start >= total_lines {
            return Ok(ToolResult::error(format!(
                "Start line {} exceeds file length ({} lines)",
                start + 1,
                total_lines
            )));
        }

        // Build output with line numbers
        let mut output = String::new();

        // Add file info header
        output.push_str(&format!(
            "File: {} ({} lines total)\n",
            input.path, total_lines
        ));
        if input.start_line.is_some() || input.end_line.is_some() {
            output.push_str(&format!("Showing lines {}-{}\n", start + 1, end));
        }
        output.push_str("---\n");

        // Calculate padding for line numbers
        let max_line_num = end;
        let padding = max_line_num.to_string().len();

        for (idx, line) in lines[start..end].iter().enumerate() {
            let line_num = start + idx + 1;
            output.push_str(&format!("{line_num:>padding$} | {line}\n"));
        }

        // Truncate if too long
        if output.len() > 100000 {
            output.truncate(100000);
            output.push_str("\n... (content truncated, use line ranges to read specific sections)");
        }

        Ok(ToolResult::success(output))
    }

    fn requires_confirmation(&self) -> bool {
        false // Reading files is safe
    }
}
