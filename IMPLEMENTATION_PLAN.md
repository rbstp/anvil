# Anvil - Implementation Plan

> A DevOps and Platform Engineering AI agent built in Rust

## Project Overview

Anvil is a terminal-based AI coding agent specialized for DevOps and Platform Engineering workflows. It combines the power of Claude with deep integration into infrastructure tooling, providing a conversational interface for managing Kubernetes clusters, Terraform infrastructure, CI/CD pipelines, and day-to-day platform operations.

The name "Anvil" reflects the tool's purpose: a solid foundation where infrastructure is shaped and forged.

---

## Phase 1: Core Foundation

### 1.1 Project Structure

```
anvil/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── api/
│   │   ├── mod.rs
│   │   ├── client.rs          # Anthropic API with SSE streaming
│   │   └── types.rs           # Message, Tool, ContentBlock types
│   ├── agent/
│   │   ├── mod.rs
│   │   ├── loop_runner.rs     # Core agentic loop
│   │   ├── context.rs         # Context management and summarization
│   │   └── history.rs         # Conversation persistence
│   ├── tools/
│   │   ├── mod.rs
│   │   ├── registry.rs        # Tool registration and dispatch
│   │   ├── core/              # Core tools
│   │   │   ├── bash.rs
│   │   │   ├── read_file.rs
│   │   │   ├── write_file.rs
│   │   │   ├── str_replace.rs
│   │   │   ├── list_dir.rs
│   │   │   └── search.rs
│   │   ├── kubernetes/        # K8s tools
│   │   │   ├── mod.rs
│   │   │   ├── kubectl.rs
│   │   │   ├── helm.rs
│   │   │   └── context.rs
│   │   ├── terraform/         # IaC tools
│   │   │   ├── mod.rs
│   │   │   ├── plan.rs
│   │   │   └── state.rs
│   │   ├── git/               # Git tools
│   │   │   ├── mod.rs
│   │   │   ├── operations.rs
│   │   │   └── diff.rs
│   │   ├── docker/            # Container tools
│   │   │   ├── mod.rs
│   │   │   └── operations.rs
│   │   └── cloud/             # Cloud provider tools
│   │       ├── mod.rs
│   │       ├── azure.rs
│   │       ├── aws.rs
│   │       └── gcp.rs
│   ├── ui/
│   │   ├── mod.rs
│   │   ├── app.rs             # Main TUI application
│   │   ├── render.rs          # Widget rendering
│   │   ├── syntax.rs          # Syntax highlighting
│   │   ├── diff_view.rs       # Diff rendering
│   │   ├── themes.rs          # Color themes
│   │   └── components/
│   │       ├── mod.rs
│   │       ├── message_list.rs
│   │       ├── input_box.rs
│   │       ├── status_bar.rs
│   │       ├── confirmation.rs
│   │       └── file_preview.rs
│   ├── config/
│   │   ├── mod.rs
│   │   ├── settings.rs
│   │   └── profiles.rs        # Environment profiles
│   └── utils/
│       ├── mod.rs
│       ├── fs.rs              # File system utilities
│       └── process.rs         # Process management
├── tests/
│   ├── integration/
│   └── tools/
├── Cargo.toml
├── README.md
├── CLAUDE.md                  # Instructions for Claude Code
└── config.example.toml
```

### 1.2 Dependencies (Cargo.toml)

```toml
[package]
name = "anvil"
version = "0.1.0"
edition = "2021"
description = "DevOps-focused AI coding agent"
license = "MIT"

[dependencies]
# CLI & TUI
clap = { version = "4", features = ["derive", "env"] }
ratatui = "0.29"
crossterm = "0.28"
tui-textarea = "0.7"

# Async runtime
tokio = { version = "1", features = ["full"] }
tokio-stream = "0.1"
futures = "0.3"

# HTTP & SSE
reqwest = { version = "0.12", features = ["stream", "json", "rustls-tls"], default-features = false }
reqwest-eventsource = "0.6"

# Serialization
serde = { version = "1", features = ["derive"] }
serde_json = "1"
serde_yaml = "0.9"
toml = "0.8"

# Error handling
anyhow = "1"
thiserror = "2"

# Syntax highlighting & diffs
syntect = "5"
similar = "2"

# Utilities
async-trait = "0.1"
chrono = { version = "0.4", features = ["serde"] }
dirs = "6"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
uuid = { version = "1", features = ["v4"] }
shellexpand = "3"
which = "7"
once_cell = "1"
regex = "1"
glob = "0.3"
tempfile = "3"
sha2 = "0.10"

# For conversation persistence
rusqlite = { version = "0.32", features = ["bundled"] }

[dev-dependencies]
tokio-test = "0.4"
assert_cmd = "2"
predicates = "3"
```

### 1.3 Core API Client

Implement in `src/api/`:

- **Streaming SSE client** for real-time responses
- **Retry logic** with exponential backoff
- **Rate limit handling**
- **Token counting** for context management
- Support for **tool_use** content blocks
- Support for **thinking** blocks (extended thinking)

Key types:
```rust
pub enum ContentBlock {
    Text { text: String },
    ToolUse { id: String, name: String, input: Value },
    ToolResult { tool_use_id: String, content: String, is_error: bool },
    Thinking { thinking: String },  // For extended thinking
}
```

### 1.4 Agent Loop

Implement in `src/agent/loop_runner.rs`:

```
User Input
    │
    ▼
┌─────────────────┐
│  Build Context  │ ◄── System prompt + history + file context
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│   API Request   │ ◄── Stream response
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│ Parse Response  │
└────────┬────────┘
         │
    ┌────┴────┐
    │         │
    ▼         ▼
 Text     Tool Use
    │         │
    │    ┌────┴────┐
    │    │         │
    │    ▼         ▼
    │  Safe    Dangerous
    │    │         │
    │    │    ┌────┴────┐
    │    │    │         │
    │    ▼    ▼         ▼
    │  Auto  Confirm   Reject
    │    │     │         │
    │    └──┬──┘         │
    │       │            │
    │       ▼            │
    │   Execute          │
    │       │            │
    │       ▼            │
    │  Tool Result       │
    │       │            │
    └───┬───┴────────────┘
        │
        ▼
   Continue Loop?
        │
   ┌────┴────┐
   │         │
   ▼         ▼
  Yes       No
   │         │
   │         ▼
   │      Done
   │
   └──► Loop back to API Request
```

---

## Phase 2: Core Tools

### 2.1 bash

Execute shell commands with:
- Configurable timeout (default 120s)
- Working directory support
- Environment variable passthrough
- Output truncation for large results
- Exit code handling
- stderr/stdout separation

```rust
struct BashInput {
    command: String,
    working_dir: Option<String>,
    timeout_seconds: u64,
    env: Option<HashMap<String, String>>,
}
```

### 2.2 read_file

Read files with:
- Line number display
- Line range selection (start_line, end_line)
- Binary file detection
- Encoding detection (UTF-8, UTF-16, Latin-1)
- Large file handling with chunking
- Syntax detection from extension/shebang

### 2.3 write_file

Write files with:
- Automatic backup creation
- Diff generation before write
- Parent directory creation
- Permission preservation
- Atomic writes (write to temp, then rename)

### 2.4 str_replace (NEW - Critical for surgical edits)

Surgical text replacement:
```rust
struct StrReplaceInput {
    path: String,
    old_str: String,      // Must be unique in file
    new_str: String,
    expected_count: Option<usize>,  // Verify replacement count
}
```

Features:
- Verify old_str appears exactly once (or expected_count times)
- Show context around replacement
- Generate unified diff of change
- Fail safely if string not found or ambiguous

### 2.5 list_dir

Directory listing with:
- Tree format output
- Configurable depth
- Hidden file toggle
- gitignore respect
- File size display
- Directory-first sorting
- Skip common uninteresting dirs (node_modules, .git, target, etc.)

### 2.6 search

Code search using ripgrep:
- Regex pattern support
- File type filtering (-g glob patterns)
- Case sensitivity toggle
- Context lines
- Max results limit
- Fallback to grep if rg unavailable

---

## Phase 3: DevOps Tools

### 3.1 Kubernetes Tools

#### kubectl wrapper

```rust
struct KubectlInput {
    command: String,           // get, describe, logs, apply, delete, etc.
    resource: Option<String>,  // pods, deployments, services, etc.
    name: Option<String>,
    namespace: Option<String>,
    context: Option<String>,
    output: Option<String>,    // json, yaml, wide
    selector: Option<String>,  // -l label selector
    all_namespaces: bool,
    raw_args: Option<String>,  // Escape hatch for complex commands
}
```

Safety features:
- **Production namespace protection**: Require explicit confirmation for prod namespaces
- **Destructive operation warnings**: delete, drain, cordon require confirmation
- **Context awareness**: Show current context prominently
- **Dry-run by default** for apply/delete with `--dry-run=client`
- **Output parsing**: Parse JSON output for structured responses

#### helm wrapper

```rust
struct HelmInput {
    command: String,           // list, install, upgrade, rollback, status
    release: Option<String>,
    chart: Option<String>,
    namespace: Option<String>,
    values: Option<String>,    // -f values file
    set: Option<Vec<String>>,  // --set key=value
    version: Option<String>,
    dry_run: bool,
}
```

#### context manager

```rust
struct K8sContextInput {
    action: String,            // list, use, current, rename
    context_name: Option<String>,
}
```

### 3.2 Terraform Tools

#### terraform plan viewer

```rust
struct TerraformInput {
    command: String,           // init, plan, apply, destroy, state, output
    working_dir: Option<String>,
    var_file: Option<String>,
    target: Option<String>,
    auto_approve: bool,        // DANGEROUS - require explicit flag
}
```

Features:
- **Plan parsing**: Extract and summarize resource changes
- **State inspection**: List resources, show specific resource state
- **Output retrieval**: Get terraform outputs
- **Lock handling**: Detect and warn about state locks

Safety:
- Never auto-approve applies
- Show full plan diff before any apply
- Warn about destroy operations
- Detect drift

#### terraform state inspector

```rust
struct TfStateInput {
    action: String,            // list, show, mv, rm
    resource: Option<String>,
    working_dir: Option<String>,
}
```

### 3.3 Git Tools

#### git operations

```rust
struct GitInput {
    command: String,           // status, diff, log, branch, checkout, commit, push, pull
    args: Option<Vec<String>>,
    working_dir: Option<String>,
}
```

Enhanced features:
- **Smart diff**: Syntax-highlighted diffs
- **Log formatting**: Pretty commit history
- **Branch visualization**: ASCII branch graph
- **Conflict detection**: Highlight merge conflicts
- **Staged/unstaged separation**: Clear status display

#### git diff viewer

Specialized diff tool:
- Side-by-side or unified view
- Syntax highlighting per language
- Inline change highlighting
- Chunk navigation
- Stats summary (files changed, insertions, deletions)

### 3.4 Docker Tools

```rust
struct DockerInput {
    command: String,           // ps, images, logs, exec, build, run, stop, rm
    container: Option<String>,
    image: Option<String>,
    args: Option<Vec<String>>,
}
```

Features:
- **Container listing**: Formatted table output
- **Log streaming**: Follow logs with filtering
- **Image management**: List, pull, remove images
- **Build output**: Stream build progress

### 3.5 Cloud Provider Tools

#### Azure CLI wrapper

```rust
struct AzInput {
    command: String,           // The full az command (e.g., "aks list")
    subscription: Option<String>,
    resource_group: Option<String>,
    output: Option<String>,    // json, table, yaml
}
```

Focus areas:
- AKS cluster management
- Resource group operations
- Storage account access
- Key Vault secret retrieval (with masking!)

#### AWS CLI wrapper

```rust
struct AwsInput {
    command: String,
    profile: Option<String>,
    region: Option<String>,
    output: Option<String>,
}
```

Focus areas:
- EKS management
- S3 operations
- IAM inspection
- CloudWatch logs

#### GCP CLI wrapper

```rust
struct GcloudInput {
    command: String,
    project: Option<String>,
    region: Option<String>,
}
```

---

## Phase 4: Agent Enhancements

### 4.1 Conversation Persistence

Store conversations in SQLite:

```sql
CREATE TABLE conversations (
    id TEXT PRIMARY KEY,
    title TEXT,
    created_at TIMESTAMP,
    updated_at TIMESTAMP,
    working_dir TEXT,
    metadata JSON
);

CREATE TABLE messages (
    id TEXT PRIMARY KEY,
    conversation_id TEXT REFERENCES conversations(id),
    role TEXT,              -- user, assistant
    content JSON,           -- Array of content blocks
    created_at TIMESTAMP,
    token_count INTEGER
);

CREATE TABLE tool_executions (
    id TEXT PRIMARY KEY,
    message_id TEXT REFERENCES messages(id),
    tool_name TEXT,
    input JSON,
    output TEXT,
    is_error BOOLEAN,
    duration_ms INTEGER,
    created_at TIMESTAMP
);
```

Commands:
- `/save [name]` - Save current conversation
- `/load [name]` - Load a conversation
- `/history` - List saved conversations
- `/delete [name]` - Delete a conversation
- `/export [format]` - Export as markdown/json

### 4.2 Context Management

Implement smart context handling:

```rust
struct ContextManager {
    max_tokens: usize,              // Model's context limit
    reserved_for_response: usize,   // Leave room for response
    messages: Vec<Message>,
    file_context: HashMap<String, FileContext>,
}

struct FileContext {
    path: String,
    content: String,
    last_accessed: Instant,
    token_count: usize,
}
```

Features:
- **Automatic summarization**: When context is full, summarize older messages
- **File context tracking**: Remember which files are "open"
- **Smart truncation**: Keep recent + important messages
- **Token counting**: Track usage and warn when approaching limits

### 4.3 Undo System

Track file operations for undo:

```rust
struct OperationHistory {
    operations: Vec<FileOperation>,
    max_history: usize,
}

enum FileOperation {
    Write {
        path: PathBuf,
        old_content: Option<String>,  // None if new file
        new_content: String,
        timestamp: Instant,
    },
    Delete {
        path: PathBuf,
        content: String,
        timestamp: Instant,
    },
    Rename {
        old_path: PathBuf,
        new_path: PathBuf,
        timestamp: Instant,
    },
}
```

Commands:
- `/undo` - Undo last file operation
- `/undo [n]` - Undo last n operations
- `/history` - Show operation history

### 4.4 Project Context

Automatically detect and load project context:

```rust
struct ProjectDetector {
    markers: Vec<ProjectMarker>,
}

struct ProjectMarker {
    files: Vec<&'static str>,       // Files that indicate this project type
    project_type: ProjectType,
    context_files: Vec<&'static str>, // Files to auto-load for context
}

enum ProjectType {
    Rust,           // Cargo.toml
    Node,           // package.json
    Python,         // pyproject.toml, setup.py
    Go,             // go.mod
    Terraform,      // *.tf
    Kubernetes,     // kustomization.yaml, helm/
    Docker,         // Dockerfile, docker-compose.yml
    Generic,
}
```

Auto-load relevant files:
- Rust: Cargo.toml, src/lib.rs or src/main.rs
- K8s: kustomization.yaml, key manifests
- Terraform: main.tf, variables.tf, outputs.tf
- Docker: Dockerfile, docker-compose.yml

### 4.5 Command Palette

Implement `/` commands:

| Command | Description |
|---------|-------------|
| `/help` | Show available commands |
| `/clear` | Clear conversation history |
| `/undo` | Undo last file operation |
| `/save [name]` | Save conversation |
| `/load [name]` | Load conversation |
| `/context` | Show current context (files, tokens) |
| `/model [name]` | Switch model |
| `/compact` | Summarize and compact history |
| `/export [format]` | Export conversation |
| `/config` | Show/edit configuration |
| `/cd [path]` | Change working directory |
| `/env [key=val]` | Set environment variable |

---

## Phase 5: TUI Enhancements

### 5.1 Theme System

```rust
struct Theme {
    name: String,
    colors: ThemeColors,
    syntax_theme: String,  // syntect theme name
}

struct ThemeColors {
    bg: Color,
    fg: Color,
    accent: Color,
    success: Color,
    error: Color,
    warning: Color,
    info: Color,
    muted: Color,
    border: Color,
    selection: Color,
    
    // Message-specific
    user_name: Color,
    assistant_name: Color,
    tool_name: Color,
    
    // Diff colors
    diff_add: Color,
    diff_remove: Color,
    diff_context: Color,
}
```

Built-in themes:
- `default` - Dark purple accent
- `nord` - Nord color palette
- `dracula` - Dracula theme
- `solarized-dark`
- `monokai`

### 5.2 Input Improvements

**Multi-line input**:
- `Shift+Enter` for newline
- `Enter` to send
- Visual indicator for multi-line mode

**Command history**:
- `Up/Down` arrows to navigate history
- Persistent history across sessions
- History search with `Ctrl+R`

**Autocomplete**:
- `/` commands
- File paths (Tab completion)
- Tool names

### 5.3 Message Display

**Code blocks**:
- Syntax highlighting (syntect)
- Line numbers
- Copy button indicator
- Language label

**Diffs**:
- Colored unified diff
- Side-by-side option
- Inline change highlighting

**Tool calls**:
- Collapsible tool input/output
- Execution time display
- Status indicator (running/success/error)

**Streaming**:
- Cursor indicator during streaming
- Partial markdown rendering
- Smooth scrolling

### 5.4 Layout Modes

**Default**: Single column with messages and input

```
┌─────────────────────────────────┐
│            Messages             │
│                                 │
│                                 │
├─────────────────────────────────┤
│           Status Bar            │
├─────────────────────────────────┤
│             Input               │
└─────────────────────────────────┘
```

**Split**: Messages + file preview

```
┌──────────────────┬──────────────┐
│     Messages     │    Preview   │
│                  │              │
│                  │              │
├──────────────────┴──────────────┤
│           Status Bar            │
├─────────────────────────────────┤
│             Input               │
└─────────────────────────────────┘
```

**Focus**: Full-screen file viewer

### 5.5 Keybindings

| Key | Action |
|-----|--------|
| `Enter` | Send message |
| `Shift+Enter` | New line in input |
| `Ctrl+C` | Cancel/Quit |
| `Ctrl+L` | Clear screen |
| `Ctrl+R` | Search history |
| `Ctrl+U` | Clear input |
| `PageUp/Down` | Scroll messages |
| `Ctrl+↑/↓` | Scroll one line |
| `Tab` | Autocomplete |
| `Esc` | Cancel current operation |
| `F1` | Help |
| `F2` | Toggle file preview |

Configurable in `~/.config/anvil/keybindings.toml`

---

## Phase 6: Configuration

### 6.1 Config File Structure

`~/.config/anvil/config.toml`:

```toml
[api]
# API key (prefer ANTHROPIC_API_KEY env var)
# api_key = "sk-ant-..."
model = "claude-sonnet-4-20250514"
max_tokens = 8192
timeout_seconds = 300

[agent]
auto_confirm = false
confirm_patterns = [
    "kubectl delete",
    "kubectl apply",
    "terraform apply",
    "terraform destroy",
    "rm -rf",
    "git push --force",
]
safe_patterns = [
    "kubectl get",
    "kubectl describe",
    "terraform plan",
    "git status",
    "git log",
]

[context]
max_context_tokens = 100000
auto_load_files = true
file_extensions = ["rs", "go", "py", "ts", "yaml", "tf", "sh"]

[ui]
theme = "default"
syntax_theme = "base16-ocean.dark"
show_line_numbers = true
show_token_count = true
scroll_margin = 3

[history]
max_conversations = 100
auto_save = true
history_file = "~/.local/share/anvil/history.db"

[tools.kubectl]
default_namespace = "default"
production_namespaces = ["prod", "production"]
require_context_confirm = true

[tools.terraform]
auto_init = true
plan_before_apply = true

[tools.git]
sign_commits = false
default_branch = "main"

[keybindings]
send = "Enter"
newline = "Shift+Enter"
quit = "Ctrl+C"
clear = "Ctrl+L"
scroll_up = "PageUp"
scroll_down = "PageDown"
```

### 6.2 Environment Profiles

Support multiple environments:

```toml
# ~/.config/anvil/profiles/prod.toml
[kubectl]
context = "prod-cluster"
namespace = "production"

[terraform]
workspace = "prod"
var_file = "environments/prod.tfvars"

[env]
AWS_PROFILE = "production"
KUBECONFIG = "~/.kube/prod-config"
```

Load with: `anvil --profile prod`

---

## Phase 7: Testing & Quality

### 7.1 Unit Tests

Test each tool in isolation:
- Input validation
- Output formatting
- Error handling
- Edge cases

### 7.2 Integration Tests

Test tool interactions:
- Bash execution
- File read/write cycles
- Search accuracy

### 7.3 TUI Tests

Use `ratatui`'s test backend:
- Widget rendering
- Event handling
- State management

### 7.4 CI Pipeline

```yaml
# .github/workflows/ci.yml
- cargo fmt --check
- cargo clippy -- -D warnings
- cargo test
- cargo build --release
```

---

## Implementation Order

### Sprint 1: Core (Week 1-2)
1. Project setup with Cargo.toml
2. API client with streaming
3. Basic agent loop
4. Core tools (bash, read_file, write_file, list_dir, search)
5. Minimal TUI (messages + input)

### Sprint 2: DevOps Tools (Week 3-4)
1. str_replace tool
2. kubectl wrapper with safety
3. terraform tools
4. git tools
5. docker tools

### Sprint 3: Agent Intelligence (Week 5-6)
1. Conversation persistence (SQLite)
2. Context management
3. Undo system
4. Project detection
5. Command palette

### Sprint 4: TUI Polish (Week 7-8)
1. Theme system
2. Syntax highlighting improvements
3. Multi-line input
4. Command history
5. Keybinding configuration
6. Split view mode

### Sprint 5: Cloud & Polish (Week 9-10)
1. Azure CLI wrapper
2. AWS CLI wrapper
3. GCP CLI wrapper
4. Environment profiles
5. Documentation
6. Testing & bug fixes

---

## CLAUDE.md (Instructions for Claude Code)

```markdown
# Anvil - Development Guide

## Project Overview
Anvil is a DevOps-focused AI coding agent built in Rust. It provides a TUI interface
for interacting with Claude to manage infrastructure, write code, and automate tasks.

## Key Principles

1. **Safety First**: Any destructive operation (delete, apply, push --force) must
   require explicit confirmation. Never auto-execute dangerous commands.

2. **Streaming**: All API responses should stream to the UI in real-time.
   Users should see text as it's generated.

3. **Context Awareness**: Track which files are "open" and what operations have
   been performed. Provide undo capability for file operations.

4. **DevOps Focus**: Prioritize Kubernetes, Terraform, Docker, and Git workflows.
   Make common operations easy and safe.

## Code Style

- Use `anyhow::Result` for error handling in application code
- Use `thiserror` for library error types
- Prefer `async/await` over blocking operations
- Use `tracing` for logging, not `println!`
- Keep functions small and focused
- Document public APIs with rustdoc

## Testing

- Write unit tests for tool input/output
- Use `tokio::test` for async tests
- Mock the Anthropic API for integration tests
- Test TUI rendering with ratatui's test backend

## Common Commands

```bash
# Run in development
cargo run

# Run with debug logging
RUST_LOG=anvil=debug cargo run

# Run tests
cargo test

# Format code
cargo fmt

# Lint
cargo clippy
```

## Architecture Notes

- `api/` owns the Anthropic API interaction
- `agent/` owns the conversation loop and state
- `tools/` are stateless executors
- `ui/` owns rendering and input handling
- Tools communicate results via `ToolResult`, never print directly
```

---

## Success Criteria

1. **Functional**: Can execute full DevOps workflows conversationally
2. **Safe**: Never executes dangerous operations without confirmation
3. **Fast**: Responsive UI with streaming responses
4. **Reliable**: Graceful error handling, no panics
5. **Extensible**: Easy to add new tools
6. **Beautiful**: Syntax highlighted, well-formatted output
