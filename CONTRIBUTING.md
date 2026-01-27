# Contributing to Anvil

Thank you for your interest in contributing to Anvil! This document provides guidelines and instructions for contributing.

## Getting Started

### Prerequisites

- Rust 1.75 or later
- Git

### Development Setup

```bash
# Clone the repository
git clone https://github.com/rbstp/anvil.git
cd anvil

# Build the project
cargo build

# Run tests
cargo test

# Run with debug logging
RUST_LOG=anvil=debug cargo run
```

## Development Workflow

### Before Making Changes

1. Check existing issues and PRs to avoid duplicate work
2. For significant changes, open an issue first to discuss the approach
3. Create a feature branch from `master`

### Code Quality

All code must pass these checks before merging:

```bash
# Format code
cargo fmt

# Run linter (no warnings allowed)
cargo clippy -- -D warnings

# Run tests
cargo test
```

### Commit Messages

Use clear, descriptive commit messages:

- Start with a verb (Add, Fix, Update, Remove, Refactor)
- Keep the first line under 72 characters
- Reference issues when applicable

Examples:
```
Add kubectl port-forward support
Fix streaming response parsing for empty deltas
Update anthropic API to use new tool_use format
```

## Code Guidelines

### Error Handling

- Use `anyhow::Result` for application code
- Use `thiserror` for library/tool errors with specific variants
- Always add context to errors with `.context()`

```rust
use anyhow::{Result, Context};

fn load_config() -> Result<Config> {
    let content = std::fs::read_to_string(path)
        .context("Failed to read config file")?;
    Ok(config)
}
```

### Logging

Use `tracing` macros, not `println!`:

```rust
use tracing::{debug, info, warn, error};

debug!(tool = "kubectl", namespace = %ns, "Executing command");
info!("Agent loop completed");
warn!("Context approaching token limit");
error!(err = %e, "API request failed");
```

### Adding New Tools

1. Create the tool in `src/tools/` following the `ToolImpl` trait
2. Implement `requires_confirmation()` returning `true` for destructive operations
3. Add tests for input parsing and edge cases
4. Register the tool in the registry

See `src/tools/core/bash.rs` for a reference implementation.

### Testing

- Unit tests for parsing and logic
- Integration tests for tool execution (use temp directories)
- Mock the API client for agent tests

```rust
#[tokio::test]
async fn test_tool_execution() {
    let tool = MyTool;
    let input = json!({"param": "value"});
    let result = tool.execute(input).await.unwrap();
    assert!(!result.is_error);
}
```

## Pull Requests

1. Ensure all checks pass (`cargo fmt`, `cargo clippy`, `cargo test`)
2. Update documentation if adding new features
3. Add tests for new functionality
4. Keep PRs focused - one feature or fix per PR
5. Respond to review feedback promptly

## Project Structure

```
src/
├── api/           # Anthropic API client
├── agent/         # Core agent loop and context
├── tools/         # Tool implementations
│   ├── core/      # bash, read_file, write_file, etc.
│   ├── kubernetes/# kubectl
│   ├── terraform/ # terraform
│   ├── docker/    # docker
│   ├── git/       # git
│   └── azure/     # az CLI
├── ui/            # TUI components
└── config/        # Configuration
```

## Getting Help

- Open an issue for bugs or feature requests
- Check CLAUDE.md for detailed development guidelines
- Review existing code for patterns and conventions

## License

By contributing, you agree that your contributions will be licensed under the MIT License.
