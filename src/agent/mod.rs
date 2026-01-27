mod commands;
mod context;
mod history;
mod loop_runner;
mod project;
mod undo;

// These modules are newly implemented and will be integrated in the UI layer
#[allow(unused_imports)]
pub use commands::{Command, CommandPalette, ExportFormat};
#[allow(unused_imports)]
pub use context::{ContextManager, ContextStatus, FileContext, TokenStats};
#[allow(unused_imports)]
pub use history::{ConversationDb, ConversationMeta, StoredMessage, StoredToolExecution};
pub use loop_runner::{Agent, AgentEvent};
#[allow(unused_imports)]
pub use project::{ProjectDetector, ProjectInfo, ProjectType};
#[allow(unused_imports)]
pub use undo::{FileOperation, OperationHistory, UndoResult};
