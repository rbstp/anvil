# Anvil

[![CI](https://github.com/rbstp/anvil/actions/workflows/ci.yml/badge.svg)](https://github.com/rbstp/anvil/actions/workflows/ci.yml)
[![Security](https://github.com/rbstp/anvil/actions/workflows/security.yml/badge.svg)](https://github.com/rbstp/anvil/actions/workflows/security.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

A DevOps-focused AI coding agent built in Rust, inspired by Claude Code.

## Features

- **TUI Interface**: Full terminal UI with syntax highlighting, diff views, and streaming responses
- **Tool System**: Extensible tools for bash execution, file operations, and search
- **DevOps Focus**: Optimized for kubectl, terraform, docker, git, and infrastructure work
- **Streaming**: Real-time streaming of Claude responses
- **Confirmation Flow**: Review and approve potentially destructive operations
- **Model Switching**: Switch between Claude models during a session
- **Project Instructions**: Auto-loads CLAUDE.md/AGENT.md for project-specific context
- **Plan Mode**: Review execution plans before running complex operations
- **Hammers (Subagents)**: Named subagents for independent task execution
- **Task List**: Persistent todo management with priority levels
- **Conversation Persistence**: Save, load, and manage conversation history
- **Themes**: 8 built-in color themes with customization support

## Installation

```bash
# Clone and build
git clone <repo>
cd anvil
cargo build --release

# Install to PATH
cargo install --path .
```

## Usage

```bash
# Interactive mode
anvil

# With initial prompt
anvil -p "List all pods in the default namespace"

# Auto-confirm all operations (dangerous!)
anvil -p "Fix the failing deployment" --yes

# Specify working directory
anvil -d /path/to/project

# Use a different model
anvil -m claude-opus-4-20250514
```

## Commands

### Navigation & Control
| Command | Description |
|---------|-------------|
| `/help` | Show help message |
| `/quit` | Quit the application |
| `/clear` | Clear conversation history |
| `/cd <path>` | Change working directory |
| `/env <key>=<value>` | Set environment variable |

### Conversation Management
| Command | Description |
|---------|-------------|
| `/save [name]` | Save current conversation |
| `/load <name>` | Load a saved conversation |
| `/history` | List saved conversations |
| `/delete <name>` | Delete a saved conversation |
| `/export [format]` | Export conversation (json/markdown) |
| `/compact` | Summarize and compact history |

### Context & Model
| Command | Description |
|---------|-------------|
| `/context` | Show current context (files, tokens) |
| `/model [name]` | Show or switch model (sonnet/opus) |
| `/theme [name]` | Show or switch theme |
| `/project` | Show detected project information |
| `/instructions` | Show loaded project instructions |

### Plan Mode
| Command | Description |
|---------|-------------|
| `/plan` | Enable plan mode for next request |
| `/plan show` | Show current plan |
| `/plan cancel` | Cancel current plan |
| `/execute` | Execute an approved plan |

### Hammers (Subagents)
| Command | Description |
|---------|-------------|
| `/hammer` | List all hammers |
| `/hammer new <n> <task>` | Create new hammer with name and task |
| `/hammer new <n> --task <id> <task>` | Create hammer linked to a task |
| `/hammer <name>` | View hammer output |
| `/hammer approve <name>` | Approve pending tool execution |
| `/hammer cancel <name>` | Cancel a running hammer |
| `/hammer pause <name>` | Pause a hammer |
| `/hammer resume <name>` | Resume a paused hammer |
| `/hammer link <n> <id>` | Link hammer to a task |
| `/hammer remove <name>` | Remove a completed hammer |

### Tasks
| Command | Description |
|---------|-------------|
| `/tasks`, `/todo` | List all tasks |
| `/task add <title>` | Add a new task |
| `/task add <title> -p high` | Add task with priority |
| `/task <id>` | View task details |
| `/task done <id>` | Mark task as done |
| `/task start <id>` | Start working on a task |
| `/task assign <id> <hammer>` | Assign task to hammer |
| `/task delete <id>` | Delete a task |

### File Operations
| Command | Description |
|---------|-------------|
| `/undo [n]` | Undo last n file operations |
| `/operations` | Show file operation history |

## Keyboard Shortcuts

| Key | Action |
|-----|--------|
| `Enter` | Send message |
| `Shift+Enter` | New line in input |
| `Ctrl+C` | Quit |
| `Ctrl+L` | Clear |
| `PageUp/Down` | Scroll messages |
| `Ctrl+Up/Down` | Scroll one line |
| `Up/Down` | History navigation |
| `Ctrl+U` | Clear input |
| `F1` | Help |
| `Esc` | Cancel |

### During Confirmation

| Key | Action |
|-----|--------|
| `y` | Confirm execution |
| `n` / `Esc` | Reject |

## Configuration

Create `~/.config/anvil/config.toml`:

```toml
# API key (or set ANTHROPIC_API_KEY env var)
api_key = "sk-ant-..."

# Default model
model = "claude-sonnet-4-20250514"

# Auto-confirm tool executions (not recommended)
auto_confirm = false

# Theme settings
[theme]
accent_color = "#7c3aed"
syntax_theme = "base16-ocean.dark"
```

### Themes

8 built-in themes available:
- `anvil` (default) - Dark purple accent
- `nord` - Arctic, bluish palette
- `dracula` - Purple/pink accents
- `solarized-dark` - Solarized colors
- `monokai` - Vibrant colors
- `gruvbox-dark` - Retro, warm colors
- `one-dark` - Atom-inspired
- `tokyo-night` - Modern dark theme

Switch themes with `/theme <name>`.

### Keybindings

Configure custom keybindings in `~/.config/anvil/keybindings.toml`.

## Project Instructions

Anvil automatically loads project-specific instructions from:
1. `CLAUDE.md` (preferred)
2. `AGENT.md` (fallback)

These files are prepended to the system prompt, giving Claude context about your project's conventions, architecture, and requirements.

## Built-in Tools

### Core Tools
- **bash**: Execute shell commands with timeout support
- **read_file**: Read files with line numbers and range selection
- **write_file**: Write files with automatic diff generation
- **str_replace**: Edit files with precise string replacement
- **list_dir**: Tree view of directory contents
- **search**: Ripgrep-powered code search

### DevOps Tools
- **kubectl**: Kubernetes operations with production safety
- **terraform**: Plan/apply with state inspection
- **docker**: Container and image management
- **git**: Enhanced git operations with safety checks
- **az**: Azure CLI wrapper with resource management

## Architecture

```
anvil/
├── src/
│   ├── main.rs           # CLI entry point
│   ├── api/              # Anthropic API client
│   │   ├── client.rs     # SSE streaming client
│   │   └── types.rs      # Request/response types
│   ├── agent/            # Agent core
│   │   ├── loop_runner.rs    # Main agent loop
│   │   ├── context.rs        # Context management
│   │   ├── history.rs        # Conversation persistence
│   │   ├── commands.rs       # Command palette
│   │   ├── plan.rs           # Plan mode
│   │   ├── hammer.rs         # Subagents
│   │   ├── tasks.rs          # Task list
│   │   ├── instructions.rs   # Project instructions
│   │   ├── models.rs         # Model registry
│   │   ├── project.rs        # Project detection
│   │   └── undo.rs           # Undo system
│   ├── tools/            # Tool implementations
│   │   ├── core/         # bash, read_file, write_file, etc.
│   │   ├── kubernetes/   # kubectl
│   │   ├── terraform/    # terraform
│   │   ├── docker/       # docker
│   │   ├── git/          # git
│   │   └── azure/        # az (Azure CLI)
│   ├── ui/               # TUI components
│   │   ├── app.rs        # Main event loop
│   │   ├── render.rs     # Widget rendering
│   │   ├── syntax.rs     # Syntax highlighting
│   │   ├── themes.rs     # Color themes
│   │   ├── keybindings.rs    # Keybinding config
│   │   └── input_history.rs  # Input history
│   └── config/           # Configuration
└── Cargo.toml
```

## Extending

### Adding a New Tool

1. Create `src/tools/my_tool.rs`:

```rust
use async_trait::async_trait;
use serde_json::{json, Value};
use super::{ToolImpl, ToolResult};

pub struct MyTool;

#[async_trait]
impl ToolImpl for MyTool {
    fn name(&self) -> &'static str { "my_tool" }
    
    fn description(&self) -> &'static str {
        "Description of what the tool does"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["param1"],
            "properties": {
                "param1": { "type": "string" }
            }
        })
    }

    async fn execute(&self, input: Value) -> anyhow::Result<ToolResult> {
        // Implementation
        Ok(ToolResult::success("output"))
    }

    fn requires_confirmation(&self) -> bool { false }
}
```

2. Register in `src/tools/registry.rs`:

```rust
registry.register(MyTool);
```

## Development

```bash
# Run with debug output
RUST_LOG=anvil=debug cargo run

# Run tests
cargo test

# Check formatting
cargo fmt --check

# Run linter
cargo clippy -- -D warnings

# Build release
cargo build --release
```

## License

MIT
