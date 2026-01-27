use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use tokio::fs;

use super::write_file::generate_diff;
use super::{ToolImpl, ToolResult};

pub struct StrReplaceTool;

#[derive(Deserialize)]
struct StrReplaceInput {
    path: String,
    old_str: String,
    new_str: String,
    #[serde(default)]
    expected_count: Option<usize>,
}

#[async_trait]
impl ToolImpl for StrReplaceTool {
    fn name(&self) -> &'static str {
        "str_replace"
    }

    fn description(&self) -> &'static str {
        "Perform surgical text replacement in a file. The old_str must appear exactly once \
         in the file (or expected_count times if specified). Use this for precise edits \
         rather than rewriting entire files. Shows a diff of the change."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["path", "old_str", "new_str"],
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to modify"
                },
                "old_str": {
                    "type": "string",
                    "description": "The exact string to find and replace (must be unique unless expected_count is set)"
                },
                "new_str": {
                    "type": "string",
                    "description": "The string to replace old_str with"
                },
                "expected_count": {
                    "type": "integer",
                    "description": "Expected number of occurrences to replace (default: 1)",
                    "minimum": 1
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: StrReplaceInput = serde_json::from_value(input)?;
        let path = Path::new(&input.path);

        // Read the file
        if !path.exists() {
            return Ok(ToolResult::error(format!("File not found: {}", input.path)));
        }

        let old_content = fs::read_to_string(path).await?;

        // Count occurrences of old_str
        let count = old_content.matches(&input.old_str).count();
        let expected = input.expected_count.unwrap_or(1);

        if count == 0 {
            return Ok(ToolResult::error(format!(
                "String not found in file: {:?}\n\nSearched for:\n{}\n\nFile: {}",
                input.old_str.chars().take(100).collect::<String>(),
                show_context(&input.old_str),
                input.path
            )));
        }

        if count != expected {
            return Ok(ToolResult::error(format!(
                "Found {} occurrence(s) of the string, but expected {}.\n\
                 Use expected_count={} to replace all occurrences, or provide more context to make the match unique.\n\n\
                 Searched for:\n{}",
                count, expected, count,
                show_context(&input.old_str)
            )));
        }

        // Perform the replacement
        let new_content = if expected == 1 {
            old_content.replacen(&input.old_str, &input.new_str, 1)
        } else {
            old_content.replace(&input.old_str, &input.new_str)
        };

        // Write the file
        fs::write(path, &new_content).await?;

        // Generate output with diff
        let mut output = format!(
            "Successfully replaced {} occurrence(s) in {}\n\n",
            expected, input.path
        );

        output.push_str("--- Changes ---\n");
        output.push_str(&generate_diff(&old_content, &new_content));

        Ok(ToolResult::success(output))
    }

    fn requires_confirmation(&self) -> bool {
        true // Modifying files needs confirmation
    }
}

/// Show the string with visible whitespace for debugging
fn show_context(s: &str) -> String {
    let preview: String = s
        .chars()
        .take(500)
        .map(|c| match c {
            '\n' => '↵',
            '\t' => '→',
            '\r' => '←',
            ' ' => '·',
            c => c,
        })
        .collect();

    if s.len() > 500 {
        format!("{}... ({} total chars)", preview, s.len())
    } else {
        preview
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_str_replace_success() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");

        // Create test file
        fs::write(&file_path, "Hello World!\nGoodbye World!\n")
            .await
            .unwrap();

        let tool = StrReplaceTool;
        let input = json!({
            "path": file_path.to_str().unwrap(),
            "old_str": "Hello World!",
            "new_str": "Hi Universe!"
        });

        let result = tool.execute(input).await.unwrap();
        assert!(!result.is_error);
        assert!(result.output.contains("Successfully replaced"));

        let content = fs::read_to_string(&file_path).await.unwrap();
        assert_eq!(content, "Hi Universe!\nGoodbye World!\n");
    }

    #[tokio::test]
    async fn test_str_replace_not_found() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");

        fs::write(&file_path, "Hello World!\n").await.unwrap();

        let tool = StrReplaceTool;
        let input = json!({
            "path": file_path.to_str().unwrap(),
            "old_str": "Nonexistent",
            "new_str": "Replacement"
        });

        let result = tool.execute(input).await.unwrap();
        assert!(result.is_error);
        assert!(result.output.contains("String not found"));
    }

    #[tokio::test]
    async fn test_str_replace_ambiguous() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");

        fs::write(&file_path, "foo bar foo baz foo\n")
            .await
            .unwrap();

        let tool = StrReplaceTool;
        let input = json!({
            "path": file_path.to_str().unwrap(),
            "old_str": "foo",
            "new_str": "qux"
        });

        let result = tool.execute(input).await.unwrap();
        assert!(result.is_error);
        assert!(result.output.contains("Found 3 occurrence(s)"));
        assert!(result.output.contains("expected 1"));
    }

    #[tokio::test]
    async fn test_str_replace_multiple_expected() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");

        fs::write(&file_path, "foo bar foo baz foo\n")
            .await
            .unwrap();

        let tool = StrReplaceTool;
        let input = json!({
            "path": file_path.to_str().unwrap(),
            "old_str": "foo",
            "new_str": "qux",
            "expected_count": 3
        });

        let result = tool.execute(input).await.unwrap();
        assert!(!result.is_error);
        assert!(result
            .output
            .contains("Successfully replaced 3 occurrence(s)"));

        let content = fs::read_to_string(&file_path).await.unwrap();
        assert_eq!(content, "qux bar qux baz qux\n");
    }

    #[tokio::test]
    async fn test_str_replace_file_not_found() {
        let tool = StrReplaceTool;
        let input = json!({
            "path": "/nonexistent/file.txt",
            "old_str": "foo",
            "new_str": "bar"
        });

        let result = tool.execute(input).await.unwrap();
        assert!(result.is_error);
        assert!(result.output.contains("File not found"));
    }
}
