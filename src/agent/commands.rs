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
    /// Hammer (subagent) commands
    Hammer { action: HammerAction },
    /// Task list commands
    Task { action: TaskAction },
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
    /// Toggle split view mode
    Split,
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

/// Actions for the /hammer command
#[derive(Debug, Clone)]
pub enum HammerAction {
    /// List all hammers
    List,
    /// Create a new hammer
    New { name: String, task: String, task_id: Option<String> },
    /// Start a hammer (execute it in background)
    Start { name: String },
    /// View a specific hammer's output
    View { name: String },
    /// Show hammer output in preview panel (split view)
    Preview { name: String },
    /// Approve a pending tool execution
    Approve { name: String },
    /// Reject a pending tool execution
    Reject { name: String },
    /// Cancel a hammer
    Cancel { name: String },
    /// Pause a running hammer
    Pause { name: String },
    /// Resume a paused hammer
    Resume { name: String },
    /// Remove a completed/failed hammer
    Remove { name: String },
    /// Link a hammer to a task
    Link { name: String, task_id: String },
    /// Show hammer help
    Help,
}

/// Actions for the /task command
#[derive(Debug, Clone)]
pub enum TaskAction {
    /// List all tasks
    List,
    /// Add a new task
    Add { title: String, priority: Option<String> },
    /// View a specific task
    View { id: String },
    /// Mark task as done
    Done { id: String },
    /// Start working on a task
    Start { id: String },
    /// Block a task
    Block { id: String, reason: String },
    /// Assign task to a hammer
    Assign { id: String, hammer: String },
    /// Delete a task
    Delete { id: String },
    /// Show task help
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

            "hammer" | "ham" => {
                let parts: Vec<&str> = args.splitn(2, ' ').collect();
                let subcommand = parts.first().map(|s| s.to_lowercase()).unwrap_or_default();
                let subargs = parts.get(1).map(|s| s.trim()).unwrap_or("");

                let action = match subcommand.as_str() {
                    "" | "list" | "ls" => HammerAction::List,
                    "new" | "create" => {
                        // Parse: /hammer new <name> [--task <id>] <task description>
                        // Check for --task flag
                        let (task_id, remaining) = if subargs.contains("--task") || subargs.contains("-t") {
                            // Extract task ID
                            let flag_pos = subargs.find("--task").or_else(|| subargs.find("-t"));
                            if let Some(pos) = flag_pos {
                                let after_flag = &subargs[pos..];
                                let words: Vec<&str> = after_flag.split_whitespace().collect();
                                if words.len() >= 2 {
                                    let task_id = words[1].to_string();
                                    // Reconstruct remaining string without the flag and task_id
                                    let before_flag = subargs[..pos].trim();
                                    let after_task_id = words[2..].join(" ");
                                    let remaining = format!("{before_flag} {after_task_id}").trim().to_string();
                                    (Some(task_id), remaining)
                                } else {
                                    bail!("Usage: /hammer new <name> --task <task_id> <description>");
                                }
                            } else {
                                (None, subargs.to_string())
                            }
                        } else {
                            (None, subargs.to_string())
                        };
                        
                        let task_parts: Vec<&str> = remaining.splitn(2, ' ').collect();
                        if task_parts.len() < 2 || task_parts[0].is_empty() || task_parts[1].is_empty() {
                            bail!("Usage: /hammer new <name> <task>\n       /hammer new <name> --task <task_id> <description>");
                        }
                        HammerAction::New {
                            name: task_parts[0].to_string(),
                            task: task_parts[1].to_string(),
                            task_id,
                        }
                    }
                    "view" | "show" | "output" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer view <name>");
                        }
                        HammerAction::View { name: subargs.to_string() }
                    }
                    "preview" | "watch" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer preview <name>");
                        }
                        HammerAction::Preview { name: subargs.to_string() }
                    }
                    "start" | "run" | "exec" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer start <name>");
                        }
                        HammerAction::Start { name: subargs.to_string() }
                    }
                    "approve" | "yes" | "y" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer approve <name>");
                        }
                        HammerAction::Approve { name: subargs.to_string() }
                    }
                    "reject" | "no" | "n" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer reject <name>");
                        }
                        HammerAction::Reject { name: subargs.to_string() }
                    }
                    "cancel" | "stop" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer cancel <name>");
                        }
                        HammerAction::Cancel { name: subargs.to_string() }
                    }
                    "pause" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer pause <name>");
                        }
                        HammerAction::Pause { name: subargs.to_string() }
                    }
                    "resume" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer resume <name>");
                        }
                        HammerAction::Resume { name: subargs.to_string() }
                    }
                    "remove" | "rm" | "delete" => {
                        if subargs.is_empty() {
                            bail!("Usage: /hammer remove <name>");
                        }
                        HammerAction::Remove { name: subargs.to_string() }
                    }
                    "link" => {
                        // Parse: /hammer link <name> <task_id>
                        let link_parts: Vec<&str> = subargs.splitn(2, ' ').collect();
                        if link_parts.len() < 2 || link_parts[0].is_empty() || link_parts[1].is_empty() {
                            bail!("Usage: /hammer link <name> <task_id>");
                        }
                        HammerAction::Link {
                            name: link_parts[0].to_string(),
                            task_id: link_parts[1].to_string(),
                        }
                    }
                    "help" | "?" => HammerAction::Help,
                    // If not a subcommand, treat as viewing a hammer
                    name => HammerAction::View { name: name.to_string() },
                };
                Ok(Command::Hammer { action })
            }

            "task" | "tasks" | "todo" => {
                let parts: Vec<&str> = args.splitn(2, ' ').collect();
                let subcommand = parts.first().map(|s| s.to_lowercase()).unwrap_or_default();
                let subargs = parts.get(1).map(|s| s.trim()).unwrap_or("");

                let action = match subcommand.as_str() {
                    "" | "list" | "ls" => TaskAction::List,
                    "add" | "new" | "create" => {
                        if subargs.is_empty() {
                            bail!("Usage: /task add <title> [--priority high]");
                        }
                        // Check for priority flag
                        let (title, priority) = if subargs.contains("--priority") || subargs.contains("-p") {
                            let flag_pos = subargs.find("--priority").or_else(|| subargs.find("-p"));
                            if let Some(pos) = flag_pos {
                                let title = subargs[..pos].trim().to_string();
                                let priority_part = &subargs[pos..];
                                let priority = priority_part
                                    .split_whitespace()
                                    .nth(1)
                                    .map(|s| s.to_string());
                                (title, priority)
                            } else {
                                (subargs.to_string(), None)
                            }
                        } else {
                            (subargs.to_string(), None)
                        };
                        TaskAction::Add { title, priority }
                    }
                    "view" | "show" => {
                        if subargs.is_empty() {
                            bail!("Usage: /task view <id>");
                        }
                        TaskAction::View { id: subargs.to_string() }
                    }
                    "done" | "complete" | "finish" => {
                        if subargs.is_empty() {
                            bail!("Usage: /task done <id>");
                        }
                        TaskAction::Done { id: subargs.to_string() }
                    }
                    "start" | "begin" => {
                        if subargs.is_empty() {
                            bail!("Usage: /task start <id>");
                        }
                        TaskAction::Start { id: subargs.to_string() }
                    }
                    "block" => {
                        // Parse: /task block <id> <reason>
                        let block_parts: Vec<&str> = subargs.splitn(2, ' ').collect();
                        if block_parts.len() < 2 {
                            bail!("Usage: /task block <id> <reason>");
                        }
                        TaskAction::Block {
                            id: block_parts[0].to_string(),
                            reason: block_parts[1].to_string(),
                        }
                    }
                    "assign" => {
                        // Parse: /task assign <id> <hammer>
                        let assign_parts: Vec<&str> = subargs.splitn(2, ' ').collect();
                        if assign_parts.len() < 2 {
                            bail!("Usage: /task assign <id> <hammer>");
                        }
                        TaskAction::Assign {
                            id: assign_parts[0].to_string(),
                            hammer: assign_parts[1].to_string(),
                        }
                    }
                    "delete" | "rm" | "remove" => {
                        if subargs.is_empty() {
                            bail!("Usage: /task delete <id>");
                        }
                        TaskAction::Delete { id: subargs.to_string() }
                    }
                    "help" | "?" => TaskAction::Help,
                    // If not a subcommand, treat as viewing a task by ID
                    id => TaskAction::View { id: id.to_string() },
                };
                Ok(Command::Task { action })
            }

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

            "split" => Ok(Command::Split),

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
  /split                 Toggle split view mode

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

Hammers (Subagents)
  /hammer                List all hammers
  /hammer new <n> <task> Create new hammer with name and task
  /hammer new <n> --task <id> <task>  Create hammer linked to a task
  /hammer start <name>   Start/run a hammer in background
  /hammer <name>         View hammer output
  /hammer preview <name> Show hammer in split preview panel
  /hammer approve <name> Approve pending tool execution
  /hammer reject <name>  Reject pending tool execution
  /hammer cancel <name>  Cancel a running hammer
  /hammer pause <name>   Pause a hammer
  /hammer resume <name>  Resume a paused hammer
  /hammer link <n> <id>  Link hammer to a task
  /hammer remove <name>  Remove a completed hammer

Tasks
  /tasks, /todo          List all tasks
  /task add <title>      Add a new task
  /task <id> done        Mark task as done
  /task <id>             View task details
  /task start <id>       Start working on a task
  /task assign <id> <h>  Assign task to hammer
  /task delete <id>      Delete a task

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
  /hammer new fixer "Fix all test failures"  Create hammer
  /hammer new fixer --task abc123 "Fix it"   Create linked hammer
  /hammer start fixer        Start the hammer running
  /hammer link fixer abc123   Link existing hammer to task
  /hammer fixer             View hammer output
  /task add "Review PR"     Create a task
  /task abc123 done         Mark task as done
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
            "/hammer",
            "/task",
            "/tasks",
            "/todo",
            "/compact",
            "/export",
            "/config",
            "/cd",
            "/env",
            "/operations",
            "/project",
            "/split",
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
