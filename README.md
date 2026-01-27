# Anvil

A DevOps-focused AI coding agent built in Rust, inspired by Claude Code.

## Features

- **TUI Interface**: Full terminal UI with syntax highlighting, diff views, and streaming responses
- **Tool System**: Extensible tools for bash execution, file operations, and search
- **DevOps Focus**: Optimized for kubectl, terraform, docker, git, and infrastructure work
- **Streaming**: Real-time streaming of Claude responses
- **Confirmation Flow**: Review and approve potentially destructive operations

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

## Keyboard Shortcuts

| Key | Action |
|-----|--------|
| `Enter` | Send message |
| `Ctrl+C` | Quit |
| `PageUp/Down` | Scroll messages |
| `Ctrl+↑/↓` | Scroll one line |
| `/clear` | Clear conversation |

### During Confirmation

| Key | Action |
|-----|--------|
| `y` | Confirm execution |
| `n` / `Esc` | Reject |

## Built-in Tools

- **bash**: Execute shell commands with timeout support
- **read_file**: Read files with line numbers and range selection
- **write_file**: Write files with automatic diff generation
- **list_dir**: Tree view of directory contents
- **search**: Ripgrep-powered code search

## Architecture

```
anvil/
├── src/
│   ├── main.rs           # CLI entry point
│   ├── api/              # Anthropic API client
│   │   ├── client.rs     # SSE streaming client
│   │   └── types.rs      # Request/response types
│   ├── agent/            # Agent loop
│   │   └── loop_runner.rs
│   ├── tools/            # Tool implementations
│   │   ├── bash.rs
│   │   ├── read_file.rs
│   │   ├── write_file.rs
│   │   ├── list_dir.rs
│   │   └── search.rs
│   ├── ui/               # TUI components
│   │   ├── app.rs        # Main event loop
│   │   ├── render.rs     # Widget rendering
│   │   ├── syntax.rs     # Syntax highlighting
│   │   └── diff_view.rs  # Diff rendering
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

## DevOps-Specific Ideas

Future tools to consider:

- **kubectl**: Wrapper with namespace awareness and safety checks
- **terraform**: Plan/apply with state inspection
- **helm**: Chart management
- **aws/az/gcloud**: Cloud CLI wrappers
- **docker**: Container and image management
- **git**: Enhanced git operations

## License

MIT
