mod bash;
mod list_dir;
mod read_file;
mod registry;
mod search;
mod str_replace;
mod write_file;

// DevOps tool modules
pub mod azure;
pub mod docker;
pub mod git;
pub mod kubernetes;
pub mod terraform;

pub use bash::BashTool;
pub use list_dir::ListDirTool;
pub use read_file::ReadFileTool;
pub use registry::ToolRegistry;
pub use search::SearchTool;
pub use str_replace::StrReplaceTool;
pub use write_file::WriteFileTool;

// DevOps tools
pub use azure::AzureTool;
pub use docker::DockerTool;
pub use git::GitTool;
pub use kubernetes::KubectlTool;
pub use terraform::TerraformTool;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;

use crate::api::Tool;

/// Result of a tool execution
#[derive(Debug, Clone)]
pub struct ToolResult {
    pub output: String,
    pub is_error: bool,
}

impl ToolResult {
    pub fn success(output: impl Into<String>) -> Self {
        Self {
            output: output.into(),
            is_error: false,
        }
    }

    pub fn error(output: impl Into<String>) -> Self {
        Self {
            output: output.into(),
            is_error: true,
        }
    }
}

/// Trait for implementing tools
#[async_trait]
pub trait ToolImpl: Send + Sync {
    /// Tool name (must be unique)
    fn name(&self) -> &'static str;

    /// Human-readable description
    fn description(&self) -> &'static str;

    /// JSON schema for input parameters
    fn input_schema(&self) -> Value;

    /// Execute the tool with given input
    async fn execute(&self, input: Value) -> Result<ToolResult>;

    /// Whether this tool requires confirmation before execution
    fn requires_confirmation(&self) -> bool {
        true
    }

    /// Convert to API tool definition
    fn to_api_tool(&self) -> Tool {
        Tool {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: self.input_schema(),
        }
    }
}
