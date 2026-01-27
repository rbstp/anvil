# CLAUDE.md - Anvil Development Guide

## What is Anvil?

Anvil is a DevOps-focused AI coding agent built in Rust. Think "Claude Code for infrastructure engineers." It provides a terminal UI for conversational interaction with Claude, specialized for Kubernetes, Terraform, Docker, Git, and cloud operations.

## Project Philosophy

1. **Safety over speed** - Destructive operations (delete, apply, push --force) always require confirmation
2. **Stream everything** - Users see responses as they generate, never wait for completion
3. **Context is king** - Track open files, recent operations, enable undo
4. **DevOps-native** - First-class support for kubectl, terraform, helm, docker, git

## Architecture Overview

```
src/
├── api/           # Anthropic API client (SSE streaming, tool_use support)
├── agent/         # Core loop: prompt → API → tool execution → response
├── tools/         # Stateless tool implementations
│   ├── core/      # bash, read_file, write_file, str_replace, list_dir, search
│   ├── kubernetes/# kubectl, helm, context management
│   ├── terraform/ # plan, apply, state inspection
│   ├── git/       # status, diff, commit, push with safety
│   ├── docker/    # container and image management
│   └── cloud/     # az, aws, gcloud wrappers
├── ui/            # ratatui TUI with syntax highlighting
└── config/        # TOML configuration and profiles
```

## Code Conventions

### Error Handling
```rust
// Application code: use anyhow
use anyhow::{Result, Context};

fn do_thing() -> Result<()> {
    let data = read_file().context("Failed to read config")?;
    Ok(())
}

// Library/tool errors: use thiserror
#[derive(thiserror::Error, Debug)]
pub enum ToolError {
    #[error("Command failed with exit code {0}")]
    ExitCode(i32),
    #[error("Timeout after {0} seconds")]
    Timeout(u64),
}
```

### Async Patterns
```rust
// Prefer async for I/O operations
async fn execute_command(cmd: &str) -> Result<String> {
    let output = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .output()
        .await?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
```

### Logging
```rust
// Use tracing, not println!
use tracing::{debug, info, warn, error};

debug!(tool = "kubectl", namespace = %ns, "Executing get pods");
info!("Agent loop completed");
warn!("Context approaching token limit");
error!(err = %e, "API request failed");
```

### Tool Implementation Pattern
```rust
#[async_trait]
impl ToolImpl for MyTool {
    fn name(&self) -> &'static str { "my_tool" }
    
    fn description(&self) -> &'static str {
        "Clear description of what the tool does and when to use it"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["required_field"],
            "properties": {
                "required_field": {
                    "type": "string",
                    "description": "What this field is for"
                }
            }
        })
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let input: MyToolInput = serde_json::from_value(input)?;
        // Implementation
        Ok(ToolResult::success("output"))
    }

    fn requires_confirmation(&self) -> bool {
        false // true for destructive operations
    }
}
```

## Key Implementation Details

### API Streaming
The Anthropic client must handle SSE streaming:
- Parse `event: message_start`, `content_block_delta`, `message_stop`
- Accumulate tool input JSON across multiple deltas
- Emit events through a channel for UI consumption

### Agent Loop
```
User Input → Build Context → API Call → Parse Response
                                             ↓
                                    ┌────────┴────────┐
                                    ↓                 ↓
                                  Text            Tool Use
                                    ↓                 ↓
                                  Done         Execute Tool
                                                     ↓
                                              Tool Result
                                                     ↓
                                              Loop Again
```

### Safety Confirmation
Tools declare `requires_confirmation()`. The agent:
1. Pauses before execution
2. Shows tool name and full input
3. Waits for user [y/n]
4. Only executes on explicit confirmation

Additional safety patterns in config:
```toml
confirm_patterns = ["kubectl delete", "terraform apply", "rm -rf"]
```

### Context Management
Track token usage to avoid context overflow:
- Count tokens in messages (estimate: chars / 4)
- When approaching limit, summarize older messages
- Keep most recent messages + any referenced files

## Common Development Tasks

```bash
# Run with debug output
RUST_LOG=anvil=debug cargo run

# Run specific test
cargo test tools::bash::tests

# Check formatting
cargo fmt --check

# Run linter
cargo clippy -- -D warnings

# Build release
cargo build --release
```

## Testing Guidelines

1. **Unit tests** for tool input parsing and output formatting
2. **Integration tests** for tool execution (use temp directories)
3. **Mock API** for agent loop tests (don't hit real API)
4. **TUI tests** using ratatui's TestBackend

Example tool test:
```rust
#[tokio::test]
async fn test_bash_tool_success() {
    let tool = BashTool;
    let input = json!({"command": "echo hello"});
    let result = tool.execute(input).await.unwrap();
    assert!(!result.is_error);
    assert!(result.output.contains("hello"));
}
```

## UI Components

Key ratatui widgets:
- `Paragraph` with `Wrap` for messages
- `Block` with `Borders` for containers
- Custom diff rendering with `Line` and `Span`
- `Scrollbar` for navigation

Syntax highlighting uses `syntect`:
```rust
let highlighted = highlight_code(code, "rust");
// Returns Vec<Line<'static>> with styled spans
```

## Files to Reference

When working on specific areas:
- **API Client**: Look at `reqwest-eventsource` examples
- **TUI**: Reference `ratatui` examples repo
- **Syntax**: Check `syntect` theme and syntax loading
- **Diffs**: Use `similar` crate's `TextDiff`

## Definition of Done

A feature is complete when:
1. Implementation compiles without warnings
2. Unit tests pass
3. Manual testing confirms expected behavior
4. Error cases are handled gracefully
5. Code is formatted (`cargo fmt`)
6. No clippy warnings (`cargo clippy`)
