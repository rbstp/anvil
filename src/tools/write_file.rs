use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use similar::{ChangeTag, TextDiff};
use std::path::Path;
use tokio::fs;

use super::{ToolImpl, ToolResult};

pub struct WriteFileTool;

#[derive(Deserialize)]
struct WriteFileInput {
    path: String,
    content: String,
    #[serde(default)]
    create_dirs: bool,
}

#[async_trait]
impl ToolImpl for WriteFileTool {
    fn name(&self) -> &'static str {
        "write_file"
    }

    fn description(&self) -> &'static str {
        "Write content to a file. Creates the file if it doesn't exist, overwrites if it does. \
         Use for creating or modifying source code, configs, scripts, manifests, etc. \
         Set create_dirs=true to create parent directories if needed."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["path", "content"],
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to write"
                },
                "content": {
                    "type": "string",
                    "description": "Content to write to the file"
                },
                "create_dirs": {
                    "type": "boolean",
                    "description": "Create parent directories if they don't exist",
                    "default": false
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: WriteFileInput = serde_json::from_value(input)?;
        let path = Path::new(&input.path);

        // Create parent directories if requested
        if input.create_dirs {
            if let Some(parent) = path.parent() {
                if !parent.exists() {
                    fs::create_dir_all(parent).await?;
                }
            }
        }

        // Read existing content for diff (if file exists)
        let old_content = if path.exists() {
            fs::read_to_string(path).await.ok()
        } else {
            None
        };

        // Write the file
        fs::write(path, &input.content).await?;

        // Generate output with diff if applicable
        let mut output = format!("Successfully wrote {} bytes to {}\n", input.content.len(), input.path);

        if let Some(old) = old_content {
            output.push_str("\n--- Changes ---\n");
            output.push_str(&generate_diff(&old, &input.content));
        } else {
            output.push_str("(new file created)");
        }

        Ok(ToolResult::success(output))
    }

    fn requires_confirmation(&self) -> bool {
        true // Writing files needs confirmation
    }
}

/// Generate a unified diff between old and new content
pub fn generate_diff(old: &str, new: &str) -> String {
    let diff = TextDiff::from_lines(old, new);
    let mut output = String::new();

    for (idx, group) in diff.grouped_ops(3).iter().enumerate() {
        if idx > 0 {
            output.push_str("...\n");
        }

        for op in group {
            for change in diff.iter_inline_changes(op) {
                let sign = match change.tag() {
                    ChangeTag::Delete => "-",
                    ChangeTag::Insert => "+",
                    ChangeTag::Equal => " ",
                };

                output.push_str(sign);
                for (emphasized, value) in change.iter_strings_lossy() {
                    if emphasized {
                        // Could add ANSI codes here for TUI
                        output.push_str(&value);
                    } else {
                        output.push_str(&value);
                    }
                }
                if change.missing_newline() {
                    output.push_str("\n\\ No newline at end of file\n");
                }
            }
        }
    }

    output
}
