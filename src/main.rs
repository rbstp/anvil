mod agent;
mod api;
mod config;
mod tools;
mod ui;

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[derive(Parser)]
#[command(name = "anvil", about = "DevOps-focused AI coding agent")]
struct Cli {
    /// Working directory (defaults to current)
    #[arg(short, long)]
    directory: Option<PathBuf>,

    /// Initial prompt (skips interactive mode if provided with --yes)
    #[arg(short, long)]
    prompt: Option<String>,

    /// Auto-accept tool executions (dangerous!)
    #[arg(short, long, default_value_t = false)]
    yes: bool,

    /// Model to use
    #[arg(short, long, default_value = "claude-sonnet-4-20250514")]
    model: String,

    /// Enable debug logging
    #[arg(long, default_value_t = false)]
    debug: bool,

    /// Disable conversation history persistence
    #[arg(long, default_value_t = false)]
    no_history: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Initialize tracing
    let filter = if cli.debug {
        EnvFilter::new("anvil=debug,reqwest=debug")
    } else {
        EnvFilter::new("anvil=info")
    };

    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .init();

    // Load config
    let config = config::Config::load()?;
    let api_key = config
        .api_key
        .or_else(|| std::env::var("ANTHROPIC_API_KEY").ok())
        .ok_or_else(|| anyhow::anyhow!("ANTHROPIC_API_KEY not set"))?;

    // Set working directory
    let work_dir = cli
        .directory
        .unwrap_or_else(|| std::env::current_dir().unwrap());
    std::env::set_current_dir(&work_dir)?;

    // Build the agent
    let client = api::AnthropicClient::new(&api_key, &cli.model);
    let tool_registry = Arc::new(tools::ToolRegistry::new_with_defaults());
    let mut agent = agent::Agent::new(client, Arc::clone(&tool_registry), cli.yes);

    // Initialize conversation database unless disabled
    if !cli.no_history {
        if let Some(data_dir) = dirs::data_local_dir() {
            let anvil_dir = data_dir.join("anvil");
            std::fs::create_dir_all(&anvil_dir)?;
            let db_path = anvil_dir.join("history.db");
            if let Err(e) = agent.init_db(&db_path) {
                info!("Could not initialize history database: {e}");
            }
        }
    }

    // Detect project type
    agent.detect_project(&work_dir).await;
    if let Some(info) = agent.project_info() {
        info!("Detected project: {:?}", info.project_type);
    }

    // Run in appropriate mode
    if let Some(prompt) = cli.prompt {
        if cli.yes {
            // Non-interactive: run once and exit
            agent.run_once(&prompt).await?;
        } else {
            // Start TUI with initial prompt
            ui::run_tui(agent, Some(prompt)).await?;
        }
    } else {
        // Interactive TUI mode
        ui::run_tui(agent, None).await?;
    }

    Ok(())
}
