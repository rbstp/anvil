mod commands;
mod context;
mod hammer;
mod hammer_runner;
mod history;
mod instructions;
mod loop_runner;
mod models;
mod plan;
mod project;
mod tasks;
mod undo;

pub use commands::{Command, CommandPalette, ExportFormat, HammerAction, PlanAction, TaskAction};
pub use context::ContextStatus;
pub use loop_runner::{Agent, AgentEvent};

// Re-export CompactResult for /compact command
#[allow(unused_imports)]
pub use loop_runner::CompactResult;
pub use project::ProjectDetector;

// Re-export plan types (will be used for full plan execution)
#[allow(unused_imports)]
pub use plan::{Plan, PlanMode, PlanStep, StepStatus};

// Re-export hammer types
#[allow(unused_imports)]
pub use hammer::{Hammer, HammerManager, HammerOutput, HammerOutputType, HammerStatus};

// Re-export hammer runner types
#[allow(unused_imports)]
pub use hammer_runner::{HammerEvent, HammerRunner};

// Re-export task types
#[allow(unused_imports)]
pub use tasks::{Priority, Task, TaskList, TaskStatus};

// Re-export types for external use
#[allow(unused_imports)]
pub use instructions::ProjectInstructions;
#[allow(unused_imports)]
pub use models::{Model, ModelRegistry};

// Re-export types that may be used by consumers of this module
#[allow(unused_imports)]
pub use context::{ContextManager, FileContext, TokenStats};
#[allow(unused_imports)]
pub use history::{ConversationDb, ConversationMeta, StoredMessage, StoredToolExecution};
#[allow(unused_imports)]
pub use project::{ProjectInfo, ProjectType};
#[allow(unused_imports)]
pub use undo::{FileOperation, OperationHistory, UndoResult};
