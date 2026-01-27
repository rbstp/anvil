use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// API key (can also be set via ANTHROPIC_API_KEY env var)
    pub api_key: Option<String>,

    /// Default model to use
    #[serde(default = "default_model")]
    pub model: String,

    /// Auto-confirm tool executions
    #[serde(default)]
    pub auto_confirm: bool,

    /// Custom system prompt additions
    pub system_prompt_extra: Option<String>,

    /// Theme settings
    #[serde(default)]
    pub theme: ThemeConfig,
}

fn default_model() -> String {
    "claude-sonnet-4-20250514".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ThemeConfig {
    #[serde(default = "default_accent")]
    pub accent_color: String,
    #[serde(default)]
    pub syntax_theme: String,
}

fn default_accent() -> String {
    "#7c3aed".to_string() // Purple
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            accent_color: default_accent(),
            syntax_theme: "base16-ocean.dark".to_string(),
        }
    }
}

impl Config {
    /// Load config from default location (~/.config/anvil/config.toml)
    pub fn load() -> Result<Self> {
        let path = Self::default_path();

        if !path.exists() {
            return Ok(Self::default());
        }

        let content = std::fs::read_to_string(&path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Save config to default location
    #[allow(dead_code)] // Will be used for config persistence
    pub fn save(&self) -> Result<()> {
        let path = Self::default_path();

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("anvil")
            .join("config.toml")
    }
}
