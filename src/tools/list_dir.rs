use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use tokio::fs;

use super::{ToolImpl, ToolResult};

pub struct ListDirTool;

#[derive(Deserialize)]
struct ListDirInput {
    path: String,
    #[serde(default = "default_depth")]
    depth: usize,
    #[serde(default)]
    show_hidden: bool,
}

fn default_depth() -> usize {
    2
}

#[async_trait]
impl ToolImpl for ListDirTool {
    fn name(&self) -> &'static str {
        "list_dir"
    }

    fn description(&self) -> &'static str {
        "List directory contents in a tree format. Shows files and subdirectories with optional \
         depth control. Useful for understanding project structure, finding files, and exploring \
         codebases."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["path"],
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the directory to list"
                },
                "depth": {
                    "type": "integer",
                    "description": "Maximum depth to traverse (default: 2)",
                    "default": 2
                },
                "show_hidden": {
                    "type": "boolean",
                    "description": "Include hidden files (starting with .)",
                    "default": false
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: ListDirInput = serde_json::from_value(input)?;
        let path = Path::new(&input.path);

        if !path.exists() {
            return Ok(ToolResult::error(format!("Directory not found: {}", input.path)));
        }

        if !path.is_dir() {
            return Ok(ToolResult::error(format!("Not a directory: {}", input.path)));
        }

        let mut output = format!("{}/\n", input.path);
        list_recursive(path, "", input.depth, input.show_hidden, &mut output).await?;

        Ok(ToolResult::success(output))
    }

    fn requires_confirmation(&self) -> bool {
        false // Listing directories is safe
    }
}

async fn list_recursive(
    dir: &Path,
    prefix: &str,
    depth: usize,
    show_hidden: bool,
    output: &mut String,
) -> Result<()> {
    if depth == 0 {
        return Ok(());
    }

    let mut entries: Vec<_> = fs::read_dir(dir)
        .await?
        .filter_map(|e| async { e.ok() })
        .collect::<Vec<_>>()
        .await;

    // Sort entries: directories first, then alphabetically
    entries.sort_by(|a, b| {
        let a_is_dir = a.path().is_dir();
        let b_is_dir = b.path().is_dir();
        match (a_is_dir, b_is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.file_name().cmp(&b.file_name()),
        }
    });

    let entries: Vec<_> = entries
        .into_iter()
        .filter(|e| {
            if !show_hidden {
                !e.file_name().to_string_lossy().starts_with('.')
            } else {
                true
            }
        })
        .collect();

    let count = entries.len();
    for (idx, entry) in entries.into_iter().enumerate() {
        let is_last = idx == count - 1;
        let connector = if is_last { "└── " } else { "├── " };
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();

        if path.is_dir() {
            // Skip common uninteresting directories
            if matches!(
                name.as_str(),
                "node_modules" | ".git" | "__pycache__" | "target" | ".terraform" | "vendor"
            ) {
                output.push_str(&format!("{}{}{}/ (skipped)\n", prefix, connector, name));
                continue;
            }

            output.push_str(&format!("{}{}{}/\n", prefix, connector, name));
            let new_prefix = format!("{}{}   ", prefix, if is_last { " " } else { "│" });
            Box::pin(list_recursive(&path, &new_prefix, depth - 1, show_hidden, output)).await?;
        } else {
            // Add file size indicator
            let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            let size_str = format_size(size);
            output.push_str(&format!("{}{}{} ({})\n", prefix, connector, name, size_str));
        }
    }

    Ok(())
}

fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.1}G", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1}M", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1}K", bytes as f64 / KB as f64)
    } else {
        format!("{}B", bytes)
    }
}

// Helper to collect async iterator
use std::future::Future;
use std::pin::Pin;

trait AsyncIteratorExt: Sized {
    fn collect<B: Default + Extend<Self::Item>>(self) -> Pin<Box<dyn Future<Output = B> + Send>>
    where
        Self: futures::Stream + Send + 'static,
        Self::Item: Send;
}

impl<T> AsyncIteratorExt for T
where
    T: futures::Stream + Send + 'static,
    T::Item: Send,
{
    fn collect<B: Default + Extend<Self::Item>>(self) -> Pin<Box<dyn Future<Output = B> + Send>> {
        use futures::StreamExt;
        Box::pin(async move {
            let mut collection = B::default();
            futures::pin_mut!(self);
            while let Some(item) = self.next().await {
                collection.extend(std::iter::once(item));
            }
            collection
        })
    }
}
