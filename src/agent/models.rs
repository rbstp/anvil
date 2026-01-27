//! Model definitions and picker for Anvil
//!
//! Provides information about available Claude models and their capabilities.

use serde::{Deserialize, Serialize};

/// A Claude model available for use
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    /// Model identifier (e.g., "claude-sonnet-4-20250514")
    pub id: String,
    /// Display name (e.g., "Sonnet")
    pub name: String,
    /// Short alias for quick switching (e.g., "sonnet")
    pub alias: String,
    /// Description of the model
    pub description: String,
    /// Context window size in tokens
    pub context_window: u32,
    /// Maximum output tokens
    pub max_output: u32,
    /// Relative cost tier (1 = cheapest, 3 = most expensive)
    pub cost_tier: u8,
    /// Best for these use cases
    pub best_for: Vec<String>,
}

/// Builder for creating Model instances
pub struct ModelBuilder {
    model: Model,
}

impl ModelBuilder {
    pub fn new(id: impl Into<String>, name: impl Into<String>, alias: impl Into<String>) -> Self {
        Self {
            model: Model {
                id: id.into(),
                name: name.into(),
                alias: alias.into(),
                description: String::new(),
                context_window: 200_000,
                max_output: 8192,
                cost_tier: 2,
                best_for: Vec::new(),
            },
        }
    }

    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.model.description = desc.into();
        self
    }

    #[allow(dead_code)] // Will be used when models have different context sizes
    pub fn context_window(mut self, tokens: u32) -> Self {
        self.model.context_window = tokens;
        self
    }

    #[allow(dead_code)] // Will be used when models have different output limits
    pub fn max_output(mut self, tokens: u32) -> Self {
        self.model.max_output = tokens;
        self
    }

    pub fn cost_tier(mut self, tier: u8) -> Self {
        self.model.cost_tier = tier;
        self
    }

    pub fn best_for(mut self, uses: Vec<&str>) -> Self {
        self.model.best_for = uses.into_iter().map(String::from).collect();
        self
    }

    pub fn build(self) -> Model {
        self.model
    }
}

impl Model {
    /// Get a short display string for the status bar
    pub fn short_display(&self) -> String {
        self.name.clone()
    }
}

/// Available models for Anvil
pub struct ModelRegistry {
    models: Vec<Model>,
}

impl Default for ModelRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelRegistry {
    /// Create a new model registry with default Claude models
    pub fn new() -> Self {
        let models = vec![
            ModelBuilder::new("claude-sonnet-4-20250514", "Sonnet", "sonnet")
                .description("Best balance of intelligence and speed. Recommended for most tasks.")
                .cost_tier(2)
                .best_for(vec!["coding", "analysis", "general tasks", "DevOps"])
                .build(),
            ModelBuilder::new("claude-opus-4-20250514", "Opus", "opus")
                .description("Most capable model. Best for complex reasoning and difficult tasks.")
                .cost_tier(3)
                .best_for(vec![
                    "complex analysis",
                    "research",
                    "difficult debugging",
                    "architecture",
                ])
                .build(),
            ModelBuilder::new("claude-3-5-haiku-20241022", "Haiku", "haiku")
                .description("Fastest and most cost-effective. Good for simple tasks.")
                .cost_tier(1)
                .best_for(vec!["quick lookups", "simple queries", "high-volume tasks"])
                .build(),
        ];

        Self { models }
    }

    /// Get all available models
    #[allow(dead_code)] // Will be used by model picker UI
    pub fn list(&self) -> &[Model] {
        &self.models
    }

    /// Get the default model
    #[allow(dead_code)] // Will be used for initialization
    pub fn default_model(&self) -> &Model {
        &self.models[0] // Sonnet is default
    }

    /// Find a model by ID, name, or alias (case-insensitive)
    pub fn find(&self, query: &str) -> Option<&Model> {
        let query_lower = query.to_lowercase();
        self.models.iter().find(|m| {
            m.id.to_lowercase() == query_lower
                || m.name.to_lowercase() == query_lower
                || m.alias.to_lowercase() == query_lower
        })
    }

    /// Get model by exact ID
    pub fn by_id(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Format a help message showing all available models
    pub fn format_help(&self, current_model_id: &str) -> String {
        let mut lines = vec!["Available Models:".to_string(), String::new()];

        for model in &self.models {
            let marker = if model.id == current_model_id {
                "→"
            } else {
                " "
            };
            let cost = "$".repeat(model.cost_tier as usize);
            lines.push(format!(
                "{} {} ({}) - {} [{}]",
                marker, model.name, model.alias, model.description, cost
            ));
            lines.push(format!("    Best for: {}", model.best_for.join(", ")));
        }

        lines.push(String::new());
        lines.push("Usage: /model <name|alias>".to_string());
        lines.push("Examples: /model opus, /model sonnet, /model haiku".to_string());

        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_registry() {
        let registry = ModelRegistry::new();
        assert!(!registry.list().is_empty());
        assert_eq!(registry.default_model().alias, "sonnet");
    }

    #[test]
    fn test_find_by_alias() {
        let registry = ModelRegistry::new();

        let sonnet = registry.find("sonnet");
        assert!(sonnet.is_some());
        assert_eq!(sonnet.unwrap().name, "Sonnet");

        let opus = registry.find("opus");
        assert!(opus.is_some());
        assert_eq!(opus.unwrap().name, "Opus");

        let haiku = registry.find("haiku");
        assert!(haiku.is_some());
        assert_eq!(haiku.unwrap().name, "Haiku");
    }

    #[test]
    fn test_find_by_name() {
        let registry = ModelRegistry::new();

        let model = registry.find("Sonnet");
        assert!(model.is_some());
        assert_eq!(model.unwrap().alias, "sonnet");
    }

    #[test]
    fn test_find_case_insensitive() {
        let registry = ModelRegistry::new();

        assert!(registry.find("SONNET").is_some());
        assert!(registry.find("Opus").is_some());
        assert!(registry.find("HAIKU").is_some());
    }

    #[test]
    fn test_find_not_found() {
        let registry = ModelRegistry::new();
        assert!(registry.find("gpt-4").is_none());
    }

    #[test]
    fn test_format_help() {
        let registry = ModelRegistry::new();
        let help = registry.format_help("claude-sonnet-4-20250514");

        assert!(help.contains("Available Models"));
        assert!(help.contains("Sonnet"));
        assert!(help.contains("Opus"));
        assert!(help.contains("Haiku"));
        assert!(help.contains("→")); // Current model marker
    }
}
