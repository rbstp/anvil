# Anvil - Implementation Plan

> A DevOps and Platform Engineering AI agent built in Rust

## Project Overview

Anvil is a terminal-based AI coding agent specialized for DevOps and Platform Engineering workflows. It combines the power of Claude with deep integration into infrastructure tooling, providing a conversational interface for managing Kubernetes clusters, Terraform infrastructure, CI/CD pipelines, and day-to-day platform operations.

The name "Anvil" reflects the tool's purpose: a solid foundation where infrastructure is shaped and forged.

---

## Progress Summary

| Sprint | Status | Completion |
|--------|--------|------------|
| Sprint 1: Core Foundation | ✅ Complete | 100% |
| Sprint 2: DevOps Tools | ✅ Complete | 100% |
| Sprint 3: Agent Intelligence | ✅ Complete | 100% |
| Sprint 4: TUI Polish | ✅ Complete | 90% (split view pending) |
| Sprint 5: Cloud & Model Features | ✅ Complete | 90% (AWS/GCP pending) |
| Sprint 6: Advanced Features | ✅ Complete | 95% (background execution pending) |

**Total Tests**: 111 passing | **Clippy**: Clean

---

## Phase 1: Core Foundation ✅ COMPLETE

### 1.1 Project Structure ✅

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
│   │   ├── context.rs         # Context management and summarization ✅
│   │   ├── history.rs         # Conversation persistence (SQLite) ✅
│   │   ├── undo.rs            # File operation undo system ✅
│   │   ├── project.rs         # Project detection ✅
│   │   └── commands.rs        # Command palette ✅
│   ├── tools/
│   │   ├── mod.rs
│   │   ├── registry.rs        # Tool registration and dispatch
│   │   ├── core/              # Core tools
│   │   │   ├── bash.rs        ✅
│   │   │   ├── read_file.rs   ✅
│   │   │   ├── write_file.rs  ✅
│   │   │   ├── str_replace.rs ✅
│   │   │   ├── list_dir.rs    ✅
│   │   │   └── search.rs      ✅
│   │   ├── kubernetes/        # K8s tools
│   │   │   ├── mod.rs
│   │   │   └── kubectl.rs     ✅
│   │   ├── terraform/         # IaC tools
│   │   │   ├── mod.rs
│   │   │   └── operations.rs  ✅
│   │   ├── git/               # Git tools
│   │   │   ├── mod.rs
│   │   │   └── operations.rs  ✅
│   │   ├── docker/            # Container tools
│   │   │   ├── mod.rs
│   │   │   └── operations.rs  ✅
│   │   └── azure/             # Azure CLI tools
│   │       ├── mod.rs         ✅
│   │       └── operations.rs  ✅
│   ├── ui/
│   │   ├── mod.rs
│   │   ├── app.rs             # Main TUI application ✅
│   │   ├── render.rs          # Widget rendering ✅
│   │   ├── syntax.rs          # Syntax highlighting ✅
│   │   ├── diff_view.rs       # Diff rendering ✅
│   │   ├── themes.rs          # Color themes ✅
│   │   ├── input_history.rs   # Input history ✅
│   │   └── keybindings.rs     # Keybinding config ✅
│   ├── config/
│   │   ├── mod.rs
│   │   ├── settings.rs
│   │   └── profiles.rs        # Environment profiles
│   └── utils/
│       ├── mod.rs
│       ├── fs.rs              # File system utilities
│       └── process.rs         # Process management
├── Cargo.toml
├── README.md
├── CLAUDE.md                  # Instructions for Claude Code
└── config.example.toml
```

### 1.2 Dependencies (Cargo.toml) ✅

All dependencies configured and working.

### 1.3 Core API Client ✅

- **Streaming SSE client** for real-time responses
- **Retry logic** with exponential backoff
- **Rate limit handling**
- **Token counting** for context management
- Support for **tool_use** content blocks
- Support for **thinking** blocks (extended thinking)

### 1.4 Agent Loop ✅

Core loop implemented with:
- Context building
- Streaming API calls
- Tool execution with confirmation
- Turn management

---

## Phase 2: Core Tools ✅ COMPLETE

### 2.1 bash ✅
### 2.2 read_file ✅
### 2.3 write_file ✅
### 2.4 str_replace ✅
### 2.5 list_dir ✅
### 2.6 search ✅

---

## Phase 3: DevOps Tools ✅ COMPLETE

### 3.1 Kubernetes Tools ✅

- kubectl wrapper with safety features
- Production namespace protection
- Destructive operation warnings

### 3.2 Terraform Tools ✅

- Plan/apply/destroy with warnings
- State inspection

### 3.3 Git Tools ✅

- Status, diff, commit, push
- Dangerous pattern detection

### 3.4 Docker Tools ✅

- Container management
- Image operations

### 3.5 Cloud Provider Tools ⏳ PARTIAL

Azure CLI wrapper complete. AWS and GCP pending.

---

## Phase 4: Agent Enhancements ✅ COMPLETE

### 4.1 Conversation Persistence ✅

SQLite storage at `~/.local/share/anvil/history.db`:
- Conversations table
- Messages table
- Tool executions table

Commands implemented:
- `/save [name]` ✅
- `/load [name]` ✅
- `/history` ✅
- `/delete [name]` ✅
- `/export [format]` ✅

### 4.2 Context Management ✅

- Token counting and tracking
- File context management
- Context status warnings

### 4.3 Undo System ✅

- File operation tracking
- `/undo [n]` command
- `/operations` to view history

### 4.4 Project Context ✅

Auto-detection for:
- Rust (Cargo.toml)
- Node (package.json)
- Python (pyproject.toml)
- Go (go.mod)
- Terraform (*.tf)
- Kubernetes (kustomization.yaml)
- Docker (Dockerfile)

### 4.5 Command Palette ✅

| Command | Status |
|---------|--------|
| `/help` | ✅ |
| `/clear` | ✅ |
| `/undo [n]` | ✅ |
| `/save [name]` | ✅ |
| `/load [name]` | ✅ |
| `/history` | ✅ |
| `/delete [name]` | ✅ |
| `/context` | ✅ |
| `/theme [name]` | ✅ |
| `/model [name]` | ✅ |
| `/compact` | ✅ |
| `/export [format]` | ✅ |
| `/config` | ⏳ Pending |
| `/cd [path]` | ✅ |
| `/env [key=val]` | ✅ |
| `/project` | ✅ |
| `/operations` | ✅ |
| `/quit` | ✅ |

---

## Phase 5: TUI Enhancements ✅ 90% COMPLETE

### 5.1 Theme System ✅

8 built-in themes:
- `anvil` (default) - Dark purple accent
- `nord` - Arctic, bluish palette
- `dracula` - Purple/pink accents
- `solarized-dark` - Solarized colors
- `monokai` - Vibrant colors
- `gruvbox-dark` - Retro, warm colors
- `one-dark` - Atom-inspired
- `tokyo-night` - Modern dark theme

Custom themes via serialization/deserialization.

### 5.2 Input Improvements ✅

- **Multi-line input**: Shift+Enter for newline, Enter to send
- **Dynamic height**: Input area grows with content (3-10 lines)
- **Visual indicator**: Title shows multi-line mode
- **Command history**: Up/Down arrow navigation
- **Persistent history**: Saved to `~/.local/share/anvil/input_history`

### 5.3 Keybindings ✅

Configurable via `~/.config/anvil/keybindings.toml`:

| Key | Action |
|-----|--------|
| `Enter` | Send message |
| `Shift+Enter` | New line in input |
| `Ctrl+C` | Quit |
| `Ctrl+L` | Clear |
| `PageUp/Down` | Scroll messages |
| `Ctrl+↑/↓` | Scroll one line |
| `Up/Down` | History navigation |
| `Ctrl+U` | Clear input |
| `F1` | Help |
| `Esc` | Cancel |

### 5.4 Layout Modes

- **Default** (single column): ✅
- **Split** (messages + preview): ⏳ Pending

---

## Phase 6: Configuration ⏳ PARTIAL

### 6.1 Config File Structure ⏳

Basic structure defined, full implementation pending.

### 6.2 Environment Profiles ⏳

Pending.

---

## Phase 7: Testing & Quality ✅ ONGOING

- **100 tests** passing
- **Clippy** clean (no warnings)
- **cargo fmt** compliant

---

## Sprint 5: Cloud & Model Features ✅ 80% COMPLETE

### 5.1 Model Picker ✅

Switch between Claude models during a session:

```rust
enum Model {
    Sonnet,     // claude-sonnet-4-20250514 (default, fast)
    Opus,       // claude-opus-4-20250514 (most capable)
}
```

Features:
- `/model` command to show current and switch
- `/model sonnet` or `/model opus`
- Status bar shows current model
- Model selection persisted in config
- Keyboard shortcut (e.g., `F3`) for quick toggle

### 5.2 Project Instructions (CLAUDE.md / AGENT.md) ✅

Auto-load project-specific instructions on startup:

```rust
struct ProjectInstructions {
    content: String,
    source: InstructionSource,
}

enum InstructionSource {
    ClaudeMd,  // CLAUDE.md (preferred)
    AgentMd,   // AGENT.md (fallback)
    None,
}
```

Behavior:
1. On startup or `/cd`, look for `CLAUDE.md` in working directory
2. If not found, look for `AGENT.md`
3. If found, prepend to system prompt
4. Show indicator in status bar when project instructions are active
5. `/instructions` command to view current instructions

### 5.3 Cloud Provider Tools ⏳ PARTIAL

Azure CLI wrapper complete with:
- Support for all major Azure resource types (VMs, AKS, ACR, Storage, KeyVault, etc.)
- Production resource group warnings
- Dangerous pattern detection
- JMESPath query support

AWS and GCP CLI wrappers pending.

---

## Sprint 6: Advanced Features ✅ 90% COMPLETE

### 6.1 Plan Mode ✅

A mode where the agent plans before executing, showing the full plan for user approval:

```rust
enum AgentMode {
    Normal,     // Execute tools as needed
    Plan,       // Generate plan, wait for approval, then execute
}

struct Plan {
    steps: Vec<PlanStep>,
    rationale: String,
    estimated_changes: Vec<FileChange>,
}

struct PlanStep {
    description: String,
    tool: String,
    input_preview: String,
    risk_level: RiskLevel,
}

enum RiskLevel {
    Safe,       // Read-only operations
    Moderate,   // File modifications
    High,       // Destructive operations
}
```

Commands:
- `/plan` - Enter plan mode
- `/execute` or `/run` - Execute approved plan
- `/normal` - Return to normal mode

UI:
- Show plan in collapsible tree view
- Color-code by risk level
- Allow editing/removing steps before execution

### 6.2 Hammers (Subagents) ✅

Named subagents ("Hammers") that can work on tasks independently:

```rust
struct Hammer {
    id: String,
    name: String,
    task: String,
    task_id: Option<String>,  // Link to task list
    status: HammerStatus,
    model: Model,
    context: Vec<Message>,
    output: Vec<String>,
}

enum HammerStatus {
    Pending,
    Running,
    WaitingApproval { tool: String, input: Value },
    Completed { summary: String },
    Failed { error: String },
}
```

Features:
- `/hammer new <name> <task>` - Create new hammer
- `/hammer new <name> --task <id> <task>` - Create hammer linked to a task
- `/hammer list` - Show all hammers
- `/hammer <name>` - View hammer output
- `/hammer approve <name>` - Approve pending action
- `/hammer cancel <name>` - Cancel hammer
- `/hammer link <name> <task_id>` - Link hammer to task

Hammer-Task Integration:
- Hammers can be linked to tasks from the task list
- When linked, task status updates to 'in progress (hammer_name)'
- Display linked task info in hammer output

Hammers can:
- Run in background (async)
- Use their own context
- Request approval for dangerous operations
- Report back when complete

Use cases:
- "Run tests and fix any failures"
- "Review this PR and summarize issues"
- "Update all dependencies"

### 6.3 Task List (Persistent Todo) ✅

A persistent task list that can be worked on by hammers:

```rust
struct TaskList {
    tasks: Vec<Task>,
    path: PathBuf,  // ~/.local/share/anvil/tasks.json
}

struct Task {
    id: String,
    title: String,
    description: Option<String>,
    status: TaskStatus,
    priority: Priority,
    assigned_hammer: Option<String>,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    subtasks: Vec<Task>,
}

enum TaskStatus {
    Pending,
    InProgress { hammer: String },
    Blocked { reason: String },
    Completed,
    Cancelled,
}

enum Priority {
    Low,
    Medium,
    High,
    Critical,
}
```

Commands:
- `/tasks` or `/todo` - Show task list
- `/task add <title>` - Add new task
- `/task <id> done` - Mark complete
- `/task <id> assign <hammer>` - Assign to hammer
- `/task <id> delete` - Delete task

Features:
- Tasks persisted to `~/.local/share/anvil/tasks.json`
- Hierarchical subtasks
- Priority levels
- Can assign tasks to Hammers for autonomous work
- Integration with Plan mode (plan generates tasks)

### 6.4 Conversation Compaction ✅

The `/compact` command summarizes older messages to save context window space:
- Keeps recent messages intact (default: last 8 messages)
- Summarizes older messages into a context block
- Shows token savings and message count reduction

### 6.5 Background Execution ⏳ PENDING

Full background hammer execution deferred to future sprint.

---

## Implementation Order (Updated)

### Sprint 1: Core ✅ COMPLETE
### Sprint 2: DevOps Tools ✅ COMPLETE
### Sprint 3: Agent Intelligence ✅ COMPLETE
### Sprint 4: TUI Polish ✅ 90% COMPLETE
### Sprint 5: Cloud & Model Features ✅ 90% COMPLETE

Completed:
1. Model picker (Sonnet/Opus) ✅
2. Project instructions (CLAUDE.md/AGENT.md) ✅
3. Azure CLI wrapper ✅

Pending:
4. AWS CLI wrapper
5. GCP CLI wrapper
6. Environment profiles

### Sprint 6: Autonomous Agents ✅ 95% COMPLETE

Completed:
1. Plan mode ✅
2. Hammers (subagents) foundation ✅
3. Task list persistence ✅
4. Conversation compaction ✅
5. Hammer-Task bidirectional linking ✅

Pending:
6. Background hammer execution
7. Multi-hammer orchestration

### Sprint 7: Polish & Release (Week 13-14)
1. Split view mode
2. Autocomplete
3. History search (Ctrl+R)
4. Documentation
5. Testing & bug fixes
6. Release preparation

---

## Architecture: Hammers

```
┌─────────────────────────────────────────────────────────────┐
│                        Main Agent                            │
│  (User interaction, orchestration)                          │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│   ┌─────────────┐   ┌─────────────┐   ┌─────────────┐     │
│   │  Hammer 1   │   │  Hammer 2   │   │  Hammer 3   │     │
│   │  "tester"   │   │  "reviewer" │   │  "updater"  │     │
│   │             │   │             │   │             │     │
│   │ Task: Run   │   │ Task: Code  │   │ Task: Deps  │     │
│   │ tests       │   │ review      │   │ update      │     │
│   └──────┬──────┘   └──────┬──────┘   └──────┬──────┘     │
│          │                 │                 │             │
│          ▼                 ▼                 ▼             │
│   ┌─────────────────────────────────────────────────┐     │
│   │              Shared Tool Registry               │     │
│   │  (bash, read_file, write_file, kubectl, etc.)  │     │
│   └─────────────────────────────────────────────────┘     │
│                                                             │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
                    ┌─────────────────┐
                    │   Task List     │
                    │ (persistent)    │
                    └─────────────────┘
```

---

## Success Criteria

1. **Functional**: Can execute full DevOps workflows conversationally ✅
2. **Safe**: Never executes dangerous operations without confirmation ✅
3. **Fast**: Responsive UI with streaming responses ✅
4. **Reliable**: Graceful error handling, no panics ✅
5. **Extensible**: Easy to add new tools ✅
6. **Beautiful**: Syntax highlighted, well-formatted output ✅
7. **Autonomous**: Hammers can work on tasks independently ✅ (foundation complete)
8. **Intelligent**: Plan mode for complex operations ✅
