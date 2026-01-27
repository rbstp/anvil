//! Command palette - slash commands for the agent
//!
//! Provides commands like /help, /save, /load, /undo, etc.

#![allow(dead_code)] // Some commands not yet fully implemented

use anyhow::{bail, Result};
use std::path::PathBuf;

/// A parsed command from user input
#[derive(Debug, Clone)]
pub enum Command {
    /// Show help information
    Help,
    /// Clear conversation history
    Clear,
    /// Undo last file operation(s)
    Undo { count: usize },
    /// Save conversation
    Save { name: Option<String> },
    /// Load conversation
    Load { name: String },
    /// List saved conversations
    History,
    /// Delete a saved conversation
    Delete { name: String },
    /// Show current context (files, tokens)
    Context,
    /// Switch model
    Model { name: Option<String> },
    /// Switch or list themes
    Theme { name: Option<String> },
    /// Show or reload project instructions
    Instructions { reload: bool },
    /// Plan mode commands
    Plan { action: PlanAction },
    /// Execute an approved plan
    Execute,
    /// Summarize and compact history
    Compact,
    /// Export conversation
    Export { format: ExportFormat },
    /// Show/edit configuration
    Config,
    /// Change working directory
    Cd { path: PathBuf },
    /// Set environment variable
    Env { key: String, value: String },
    /// Show file operation history
    Operations,
    /// Show project information
    Project,
    /// Quit the application
    Quit,
    /// Not a command - regular message
    Message(String),
}

/// Actions for the /plan command
#[derive(Debug, Clone)]
pub enum PlanAction {
    /// Enable plan mode (generate plan for next request)
    Enable,
    /// Show current plan
    Show,
    /// Cancel current plan
    Cancel,
    /// Show plan mode help
    Help,
}

/// Export format for conversations
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Markdown,
}

impl std::fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportFormat::Json => write!(f, "json"),
            ExportFormat::Markdown => write!(f, "markdown"),
        }
    }
}

/// Command parser and help system
pub struct CommandPalette;

impl CommandPalette {
    /// Parse user input into a command
    pub fn parse(input: &str) -> Result<Command> {
        let input = input.trim();

        // Check if it's a command (starts with /)
        if !input.starts_with('/') {
            return Ok(Command::Message(input.to_string()));
        }

        // Split into command and arguments
        let parts: Vec<&str> = input[1..].splitn(2, ' ').collect();
        let cmd = parts[0].to_lowercase();
        let args = parts.get(1).map(|s| s.trim()).unwrap_or("");

        match cmd.as_str() {
            "help" | "h" | "?" => Ok(Command::Help),

            "clear" | "cls" => Ok(Command::Clear),

            "undo" | "u" => {
                let count = if args.is_empty() {
                    1
                } else {
                    args.parse().unwrap_or(1)
                };
                Ok(Command::Undo { count })
            }

            "save" | "s" => {
                let name = if args.is_empty() {
                    None
                } else {
                    Some(args.to_string())
                };
                Ok(Command::Save { name })
            }

            "load" | "l" => {
                if args.is_empty() {
                    bail!("Usage: /load <name>");
                }
                Ok(Command::Load {
                    name: args.to_string(),
                })
            }

            "history" | "hist" => Ok(Command::History),

            "delete" | "del" | "rm" => {
                if args.is_empty() {
                    bail!("Usage: /delete <name>");
                }
                Ok(Command::Delete {
                    name: args.to_string(),
                })
            }

            "context" | "ctx" => Ok(Command::Context),

            "model" | "m" => {
                let name = if args.is_empty() {
                    None
                } else {
                    Some(args.to_string())
                };
                Ok(Command::Model { name })
            }

            "theme" | "t" => {
                let name = if args.is_empty() {
                    None
                } else {
                    Some(args.to_string())
                };
                Ok(Command::Theme { name })
            }

            "instructions" | "inst" => {
                let reload = args.to_lowercase() == "reload";
                Ok(Command::Instructions { reload })
            }

            "plan" => {
                let action = match args.to_lowercase().as_str() {
                    "" | "on" | "enable" => PlanAction::Enable,
                    "show" | "status" => PlanAction::Show,
                    "cancel" | "off" | "disable" => PlanAction::Cancel,
                    "help" | "?" => PlanAction::Help,
                    _ => bail!("Unknown plan action: {args}. Use: enable, show, cancel, help"),
                };
                Ok(Command::Plan { action })
            }

            "execute" | "exec" | "run" => Ok(Command::Execute),

            "compact" => Ok(Command::Compact),

            "export" | "exp" => {
                let format = match args.to_lowercase().as_str() {
                    "json" | "j" => ExportFormat::Json,
                    "markdown" | "md" | "" => ExportFormat::Markdown,
                    _ => bail!("Unknown export format: {args}. Use 'json' or 'markdown'"),
                };
                Ok(Command::Export { format })
            }

            "config" | "cfg" => Ok(Command::Config),

            "cd" => {
                if args.is_empty() {
                    bail!("Usage: /cd <path>");
                }
                let path = shellexpand::tilde(args);
                Ok(Command::Cd {
                    path: PathBuf::from(path.as_ref()),
                })
            }

            "env" => {
                if args.is_empty() {
                    bail!("Usage: /env <key>=<value>");
                }
                let parts: Vec<&str> = args.splitn(2, '=').collect();
                if parts.len() != 2 {
                    bail!("Usage: /env <key>=<value>");
                }
                Ok(Command::Env {
                    key: parts[0].trim().to_string(),
                    value: parts[1].trim().to_string(),
                })
            }

            "operations" | "ops" => Ok(Command::Operations),

            "project" | "proj" => Ok(Command::Project),

            "quit" | "exit" | "q" => Ok(Command::Quit),

            _ => bail!("Unknown command: /{cmd}. Type /help for available commands."),
        }
    }

    /// Get help text for all commands
    pub fn help() -> &'static str {
        r#"Available Commands:

Navigation & Control
  /help, /h, /?          Show this help message
  /quit, /exit, /q       Quit the application
  /clear, /cls           Clear conversation history
  /cd <path>             Change working directory
  /env <key>=<value>     Set environment variable

Conversation Management
  /save [name]           Save current conversation
  /load <name>           Load a saved conversation
  /history, /hist        List saved conversations
  /delete <name>         Delete a saved conversation
  /export [format]       Export conversation (json/markdown)
  /compact               Summarize and compact history

Context & Model
  /context, /ctx         Show current context (files, tokens)
  /model [name]          Show or switch model
  /theme [name]          Show or switch theme
  /project, /proj        Show detected project information
  /instructions, /inst   Show loaded project instructions
  /instructions reload   Reload instructions from file

Plan Mode
  /plan                  Enable plan mode for next request
  /plan show             Show current plan
  /plan cancel           Cancel current plan
  /execute, /exec        Execute an approved plan

File Operations
  /undo [n]              Undo last n file operations (default: 1)
  /operations, /ops      Show file operation history

Configuration
  /config, /cfg          Show current configuration

Examples:
  /save kubernetes-debug    Save conversation as "kubernetes-debug"
  /load terraform-setup     Load "terraform-setup" conversation
  /undo 3                   Undo last 3 file operations
  /export markdown          Export as markdown
  /cd ~/projects/myapp      Change to project directory
  /env AWS_PROFILE=prod     Set AWS profile
  /theme dracula            Switch to dracula theme
  /model opus               Switch to Opus model
  /plan                     Enable plan mode before complex task
"#
    }

    /// Get a list of all command names for autocomplete
    pub fn command_names() -> Vec<&'static str> {
        vec![
            "/help",
            "/clear",
            "/undo",
            "/save",
            "/load",
            "/history",
            "/delete",
            "/context",
            "/model",
            "/theme",
            "/instructions",
            "/plan",
            "/execute",
            "/compact",
            "/export",
            "/config",
            "/cd",
            "/env",
            "/operations",
            "/project",
            "/quit",
        ]
    }

    /// Check if input starts with a command prefix
    pub fn is_command(input: &str) -> bool {
        input.trim().starts_with('/')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_help() {
        assert!(matches!(
            CommandPalette::parse("/help").unwrap(),
            Command::Help
        ));
        assert!(matches!(
            CommandPalette::parse("/h").unwrap(),
            Command::Help
        ));
        assert!(matches!(
            CommandPalette::parse("/?").unwrap(),
            Command::Help
        ));
    }

    #[test]
    fn test_parse_undo() {
        match CommandPalette::parse("/undo").unwrap() {
            Command::Undo { count } => assert_eq!(count, 1),
            _ => panic!("Expected Undo command"),
        }

        match CommandPalette::parse("/undo 5").unwrap() {
            Command::Undo { count } => assert_eq!(count, 5),
            _ => panic!("Expected Undo command"),
        }
    }

    #[test]
    fn test_parse_save_load() {
        match CommandPalette::parse("/save my-session").unwrap() {
            Command::Save { name } => assert_eq!(name, Some("my-session".to_string())),
            _ => panic!("Expected Save command"),
        }

        match CommandPalette::parse("/load my-session").unwrap() {
            Command::Load { name } => assert_eq!(name, "my-session"),
            _ => panic!("Expected Load command"),
        }
    }

    #[test]
    fn test_parse_export() {
        match CommandPalette::parse("/export json").unwrap() {
            Command::Export { format } => assert_eq!(format, ExportFormat::Json),
            _ => panic!("Expected Export command"),
        }

        match CommandPalette::parse("/export markdown").unwrap() {
            Command::Export { format } => assert_eq!(format, ExportFormat::Markdown),
            _ => panic!("Expected Export command"),
        }
    }

    #[test]
    fn test_parse_env() {
        match CommandPalette::parse("/env AWS_PROFILE=production").unwrap() {
            Command::Env { key, value } => {
                assert_eq!(key, "AWS_PROFILE");
                assert_eq!(value, "production");
            }
            _ => panic!("Expected Env command"),
        }
    }

    #[test]
    fn test_parse_regular_message() {
        match CommandPalette::parse("Hello, world!").unwrap() {
            Command::Message(msg) => assert_eq!(msg, "Hello, world!"),
            _ => panic!("Expected Message"),
        }
    }

    #[test]
    fn test_unknown_command() {
        assert!(CommandPalette::parse("/unknown").is_err());
    }

    #[test]
    fn test_is_command() {
        assert!(CommandPalette::is_command("/help"));
        assert!(CommandPalette::is_command("  /save test"));
        assert!(!CommandPalette::is_command("hello"));
        assert!(!CommandPalette::is_command("not /a command"));
    }
}
