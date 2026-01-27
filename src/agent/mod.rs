mod commands;
mod context;
mod history;
mod instructions;
mod loop_runner;
mod models;
mod project;
mod undo;

pub use commands::{Command, CommandPalette, ExportFormat};
pub use context::ContextStatus;
pub use loop_runner::{Agent, AgentEvent};
pub use project::ProjectDetector;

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
