use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde_json::Value;

use super::{
    AzureTool, BashTool, DockerTool, GitTool, KubectlTool, ListDirTool, ReadFileTool, SearchTool,
    StrReplaceTool, TerraformTool, ToolImpl, ToolResult, WriteFileTool,
};
use crate::api::Tool;

pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn ToolImpl>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
        }
    }

    /// Create registry with default DevOps-focused tools
    pub fn new_with_defaults() -> Self {
        let mut registry = Self::new();

        registry.register(BashTool);
        registry.register(ReadFileTool);
        registry.register(WriteFileTool);
        registry.register(StrReplaceTool);
        registry.register(ListDirTool);
        registry.register(SearchTool);

        // DevOps tools
        registry.register(KubectlTool);
        registry.register(GitTool);
        registry.register(DockerTool);
        registry.register(TerraformTool);
        registry.register(AzureTool);

        registry
    }

    pub fn register<T: ToolImpl + 'static>(&mut self, tool: T) {
        self.tools.insert(tool.name().to_string(), Arc::new(tool));
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn ToolImpl>> {
        self.tools.get(name).cloned()
    }

    pub fn list(&self) -> Vec<Tool> {
        self.tools.values().map(|t| t.to_api_tool()).collect()
    }

    pub async fn execute(&self, name: &str, input: Value) -> Result<ToolResult> {
        let tool = self.get(name).context(format!("Unknown tool: {name}"))?;

        tool.execute(input).await
    }

    pub fn requires_confirmation(&self, name: &str) -> bool {
        self.get(name)
            .map(|t| t.requires_confirmation())
            .unwrap_or(true)
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new_with_defaults()
    }
}
