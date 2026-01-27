use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

use crate::api::{
    AnthropicClient, ContentBlock, Message, StopReason, StreamingEvent, ToolResultBlock,
};
use crate::tools::ToolRegistry;

use super::context::ContextManager;
use super::hammer::HammerManager;
use super::history::ConversationDb;
use super::instructions::{self, ProjectInstructions};
use super::models::{Model, ModelRegistry};
use super::plan::PlanMode;
use super::project::{ProjectDetector, ProjectInfo};
use super::tasks::TaskList;
use super::undo::OperationHistory;

#[allow(dead_code)] // Will be used for enhanced context in system prompt
const SYSTEM_PROMPT: &str = r#"You are Anvil, a DevOps and Platform Engineering focused AI assistant running in a terminal.

## Core Capabilities
- Execute shell commands (bash, kubectl, terraform, docker, git, etc.)
- Read, write, and search files
- Navigate and explore codebases
- Debug infrastructure issues
- Write and modify code, configs, manifests

## Guidelines
1. Be direct and concise - this is a terminal environment
2. Use tools proactively - don't ask permission for safe read operations
3. For destructive operations (write, delete, apply), explain what you'll do first
4. When debugging, gather information systematically before suggesting fixes
5. Prefer showing actual output over describing what would happen
6. If a command fails, analyze the error and suggest next steps

## DevOps Context
You're working in a real infrastructure environment. Be careful with:
- kubectl apply/delete commands
- terraform apply/destroy
- Production namespaces and resources
- Secrets and sensitive data (never echo them)

Always confirm before destructive operations on production resources.

## Response Style
- Short, actionable responses
- Show relevant command outputs
- Use code blocks for commands and file contents
- Explain your reasoning when debugging
"#;

/// Events emitted by the agent for UI consumption
#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// Streaming text from the model
    Text(String),
    /// Tool use starting
    ToolStart { name: String, input: String },
    /// Tool execution completed
    ToolResult {
        name: String,
        output: String,
        is_error: bool,
    },
    /// Waiting for user confirmation
    ConfirmationNeeded { tool_name: String, input: String },
    /// Agent turn completed
    TurnComplete,
    /// Error occurred
    Error(String),
    /// Usage stats
    Usage {
        input_tokens: u32,
        output_tokens: u32,
    },
}

pub struct Agent {
    client: AnthropicClient,
    tools: Arc<ToolRegistry>,
    messages: Vec<Message>,
    auto_confirm: bool,
    /// Context manager for token tracking
    context: ContextManager,
    /// Operation history for undo functionality
    operations: Arc<Mutex<OperationHistory>>,
    /// Conversation database (optional - created lazily)
    conversation_db: Option<ConversationDb>,
    /// Current conversation ID (if persisting)
    current_conversation_id: Option<String>,
    /// Detected project info
    project_info: Option<ProjectInfo>,
    /// Model registry for available models
    model_registry: ModelRegistry,
    /// Project-specific instructions (from CLAUDE.md/AGENT.md)
    project_instructions: Option<ProjectInstructions>,
    /// Plan mode state
    plan_mode: PlanMode,
    /// Hammer (subagent) manager
    hammers: HammerManager,
    /// Task list
    tasks: TaskList,
}

impl Agent {
    pub fn new(client: AnthropicClient, tools: Arc<ToolRegistry>, auto_confirm: bool) -> Self {
        // Claude's context window is 200k tokens, reserve 8k for response
        let context = ContextManager::new(200_000, 8192, 1500);
        let operations = Arc::new(Mutex::new(OperationHistory::with_max_history(50)));
        let model_registry = ModelRegistry::new();
        
        // Load task list from default path, or create empty if not available
        let tasks = TaskList::load_default().unwrap_or_default();

        Self {
            client,
            tools,
            messages: Vec::new(),
            auto_confirm,
            context,
            operations,
            conversation_db: None,
            current_conversation_id: None,
            project_info: None,
            model_registry,
            project_instructions: None,
            plan_mode: PlanMode::default(),
            hammers: HammerManager::new(),
            tasks,
        }
    }

    /// Get the API key (for initializing subagents)
    pub fn api_key(&self) -> &str {
        self.client.api_key()
    }

    /// Get the current model ID
    pub fn model_id(&self) -> &str {
        self.client.model()
    }

    /// Get the tool registry (for sharing with subagents)
    pub fn tool_registry(&self) -> Arc<ToolRegistry> {
        Arc::clone(&self.tools)
    }

    /// Build the full system prompt including project instructions
    fn build_system_prompt(&self) -> String {
        let mut prompt = SYSTEM_PROMPT.to_string();

        // Append project instructions if available
        if let Some(instructions) = &self.project_instructions {
            prompt.push_str(&instructions.format_for_system_prompt());
        }

        prompt
    }

    /// Load project instructions from a directory
    #[allow(dead_code)] // Direct load method for testing/future use
    pub async fn load_instructions(&mut self, path: &std::path::Path) {
        self.project_instructions = instructions::load_instructions(path).await;
    }

    /// Get current project instructions
    pub fn project_instructions(&self) -> Option<&ProjectInstructions> {
        self.project_instructions.as_ref()
    }

    /// Reload project instructions from the current project root
    pub async fn reload_instructions(&mut self) {
        if let Some(info) = &self.project_info {
            self.project_instructions = instructions::load_instructions(&info.root).await;
        }
    }

    /// Get the current plan mode state
    #[allow(dead_code)] // Will be used for full plan execution
    pub fn plan_mode(&self) -> &PlanMode {
        &self.plan_mode
    }

    /// Get mutable reference to plan mode
    #[allow(dead_code)] // Will be used for full plan execution
    pub fn plan_mode_mut(&mut self) -> &mut PlanMode {
        &mut self.plan_mode
    }

    /// Check if plan mode is active
    pub fn is_plan_mode(&self) -> bool {
        self.plan_mode.is_active()
    }

    /// Enable plan mode
    pub fn enable_plan_mode(&mut self) {
        self.plan_mode = PlanMode::Generating {
            request: String::new(),
        };
    }

    /// Cancel plan mode
    pub fn cancel_plan_mode(&mut self) {
        self.plan_mode.cancel();
    }

    /// Get the current plan if any
    pub fn current_plan(&self) -> Option<&super::plan::Plan> {
        self.plan_mode.current_plan()
    }

    /// Get the hammer manager
    pub fn hammers(&self) -> &HammerManager {
        &self.hammers
    }

    /// Get mutable reference to hammer manager
    pub fn hammers_mut(&mut self) -> &mut HammerManager {
        &mut self.hammers
    }

    /// Get the task list
    pub fn tasks(&self) -> &TaskList {
        &self.tasks
    }

    /// Get mutable reference to task list
    pub fn tasks_mut(&mut self) -> &mut TaskList {
        &mut self.tasks
    }

    /// Save the task list to disk
    pub fn save_tasks(&self) -> Result<()> {
        self.tasks.save().map_err(|e| anyhow::anyhow!("Failed to save tasks: {e}"))
    }

    /// Get the current model ID
    #[allow(dead_code)] // Will be used by consumers
    pub fn current_model_id(&self) -> &str {
        self.client.model()
    }

    /// Get the current model info
    pub fn current_model(&self) -> Option<&Model> {
        self.model_registry.by_id(self.client.model())
    }

    /// Get the model registry
    #[allow(dead_code)] // Will be used by consumers
    pub fn model_registry(&self) -> &ModelRegistry {
        &self.model_registry
    }

    /// Switch to a different model by name, alias, or ID
    pub fn switch_model(&mut self, query: &str) -> Result<&Model> {
        let model = self
            .model_registry
            .find(query)
            .ok_or_else(|| anyhow::anyhow!("Unknown model: {query}"))?;

        self.client.set_model(&model.id);

        // Return the model (need to look it up again due to borrow checker)
        Ok(self.model_registry.by_id(&model.id).unwrap())
    }

    /// Get help text for available models
    pub fn model_help(&self) -> String {
        self.model_registry.format_help(self.client.model())
    }

    /// Initialize conversation database (call once on startup)
    pub fn init_db(&mut self, db_path: &std::path::Path) -> Result<()> {
        let db = ConversationDb::open(db_path)?;
        self.conversation_db = Some(db);
        Ok(())
    }

    /// Detect project type in directory and load instructions
    pub async fn detect_project(&mut self, path: &std::path::Path) {
        let info = ProjectDetector::detect(path).await;
        // Load instructions from project root
        self.project_instructions = instructions::load_instructions(&info.root).await;
        self.project_info = Some(info);
    }

    /// Get project info
    pub fn project_info(&self) -> Option<&ProjectInfo> {
        self.project_info.as_ref()
    }

    /// Get operation history (for undo)
    pub fn operations(&self) -> Arc<Mutex<OperationHistory>> {
        Arc::clone(&self.operations)
    }

    /// Get context manager stats
    pub fn context_stats(&self) -> super::context::TokenStats {
        self.context.get_stats(&self.messages)
    }

    /// Get context status
    pub fn context_status(&self) -> super::context::ContextStatus {
        self.context.check_status(&self.messages)
    }

    /// Get conversation database
    pub fn conversation_db(&self) -> Option<&ConversationDb> {
        self.conversation_db.as_ref()
    }

    /// Save current conversation
    pub fn save_conversation(&mut self, title: Option<&str>) -> Result<String> {
        let db = self
            .conversation_db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Database not initialized"))?;

        let conv_id = if let Some(id) = &self.current_conversation_id {
            // Update existing conversation
            if let Some(t) = title {
                db.update_conversation_title(id, t)?;
            }
            id.clone()
        } else {
            // Create new conversation
            let id = uuid::Uuid::new_v4().to_string();
            db.create_conversation(&id, title, None)?;
            self.current_conversation_id = Some(id.clone());
            id
        };

        // Save messages
        for (i, msg) in self.messages.iter().enumerate() {
            let msg_id = format!("{conv_id}-{i}");
            db.add_message(&conv_id, &msg_id, msg.role.as_str(), &msg.content, None)?;
        }

        Ok(conv_id)
    }

    /// Load a conversation
    pub fn load_conversation(&mut self, conv_id: &str) -> Result<()> {
        let db = self
            .conversation_db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Database not initialized"))?;

        let stored_messages = db.get_messages(conv_id)?;
        let mut messages = Vec::new();

        for stored in stored_messages {
            let role = match stored.role.as_str() {
                "user" => crate::api::Role::User,
                "assistant" => crate::api::Role::Assistant,
                _ => crate::api::Role::User, // Default to user
            };
            messages.push(Message {
                role,
                content: stored.content,
            });
        }

        self.messages = messages;
        self.current_conversation_id = Some(conv_id.to_string());
        Ok(())
    }

    /// List saved conversations
    pub fn list_conversations(&self) -> Result<Vec<super::history::ConversationMeta>> {
        let db = self
            .conversation_db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Database not initialized"))?;
        db.list_conversations(None)
    }

    /// Delete a conversation
    pub fn delete_conversation(&self, conv_id: &str) -> Result<()> {
        let db = self
            .conversation_db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Database not initialized"))?;
        db.delete_conversation(conv_id)?;
        Ok(())
    }

    /// Record a file operation for undo
    #[allow(dead_code)] // Will be called from tools when they modify files
    pub async fn record_file_write(
        &self,
        path: PathBuf,
        old_content: Option<String>,
        new_content: String,
        description: &str,
    ) {
        let mut ops = self.operations.lock().await;
        ops.record_write(path, old_content, new_content, description);
    }

    /// Undo file operations
    pub async fn undo_operations(&self, count: usize) -> Result<Vec<String>> {
        let mut ops = self.operations.lock().await;
        let results = ops.undo_multiple(count).await?;

        Ok(results
            .into_iter()
            .map(|r| {
                if r.success {
                    format!("Undone: {}", r.message)
                } else {
                    format!("Failed: {}", r.message)
                }
            })
            .collect())
    }

    /// Get the tool registry for UI to check confirmations
    #[allow(dead_code)] // Will be used for tool introspection
    pub fn tools(&self) -> &ToolRegistry {
        &self.tools
    }

    /// Run a single prompt without streaming (for non-interactive mode)
    pub async fn run_once(&mut self, prompt: &str) -> Result<String> {
        self.messages.push(Message::user(prompt));
        let system_prompt = self.build_system_prompt();

        loop {
            let response = self
                .client
                .request(&system_prompt, &self.messages, &self.tools.list())
                .await?;

            // Extract text content
            let text: String = response
                .content
                .iter()
                .filter_map(|block| {
                    if let ContentBlock::Text { text } = block {
                        Some(text.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("");

            // Check for tool use
            let tool_uses: Vec<_> = response
                .content
                .iter()
                .filter_map(|block| {
                    if let ContentBlock::ToolUse { id, name, input } = block {
                        Some((id.clone(), name.clone(), input.clone()))
                    } else {
                        None
                    }
                })
                .collect();

            if tool_uses.is_empty() {
                // No tools, done
                return Ok(text);
            }

            // Add assistant message
            self.messages.push(Message::assistant(response.content));

            // Execute tools
            let mut results = Vec::new();
            for (id, name, input) in tool_uses {
                println!("Executing tool: {name} with input: {input}");
                let result = self.tools.execute(&name, input).await?;
                println!("Result: {}", result.output);
                results.push(if result.is_error {
                    ToolResultBlock::error(id, result.output)
                } else {
                    ToolResultBlock::success(id, result.output)
                });
            }

            // Add tool results
            self.messages.push(Message::user_with_tool_results(results));

            // Check if we should stop
            if response.stop_reason == Some(StopReason::EndTurn) {
                return Ok(text);
            }
        }
    }

    /// Run with streaming, sending events through a channel
    pub async fn run_streaming(
        &mut self,
        prompt: &str,
        event_tx: mpsc::Sender<AgentEvent>,
    ) -> Result<()> {
        self.messages.push(Message::user(prompt));
        self.run_agent_loop(event_tx).await
    }

    /// Continue after user provides confirmation
    pub async fn continue_with_confirmation(
        &mut self,
        confirmed: bool,
        tool_id: &str,
        tool_name: &str,
        tool_input: serde_json::Value,
        event_tx: mpsc::Sender<AgentEvent>,
    ) -> Result<()> {
        if confirmed {
            // Execute the tool
            let result = self.tools.execute(tool_name, tool_input.clone()).await?;

            let _ = event_tx
                .send(AgentEvent::ToolResult {
                    name: tool_name.to_string(),
                    output: result.output.clone(),
                    is_error: result.is_error,
                })
                .await;

            // Add tool result to messages
            let tool_result = if result.is_error {
                ToolResultBlock::error(tool_id.to_string(), result.output)
            } else {
                ToolResultBlock::success(tool_id.to_string(), result.output)
            };

            self.messages
                .push(Message::user_with_tool_results(vec![tool_result]));

            // Continue the agent loop
            self.run_agent_loop(event_tx).await
        } else {
            // User rejected - send cancellation as tool result
            let tool_result =
                ToolResultBlock::error(tool_id.to_string(), "User rejected tool execution".into());

            self.messages
                .push(Message::user_with_tool_results(vec![tool_result]));

            // Continue to let model respond to rejection
            self.run_agent_loop(event_tx).await
        }
    }

    async fn run_agent_loop(&mut self, event_tx: mpsc::Sender<AgentEvent>) -> Result<()> {
        let system_prompt = self.build_system_prompt();

        loop {
            let mut stream = self
                .client
                .stream(&system_prompt, &self.messages, &self.tools.list())
                .await?;

            let mut current_content: Vec<ContentBlock> = Vec::new();
            let mut current_text = String::new();
            let mut current_tool: Option<(String, String, String)> = None; // (id, name, input_json)
            let mut pending_confirmation: Option<(String, String, serde_json::Value)> = None;

            while let Some(event) = stream.recv().await {
                match event {
                    StreamingEvent::Text(text) => {
                        current_text.push_str(&text);
                        let _ = event_tx.send(AgentEvent::Text(text)).await;
                    }
                    StreamingEvent::ToolStart { id, name } => {
                        // Finalize any pending text
                        if !current_text.is_empty() {
                            current_content.push(ContentBlock::Text {
                                text: std::mem::take(&mut current_text),
                            });
                        }
                        current_tool = Some((id, name, String::new()));
                    }
                    StreamingEvent::ToolInput(json) => {
                        if let Some((_, _, ref mut input)) = current_tool {
                            input.push_str(&json);
                        }
                    }
                    StreamingEvent::ToolEnd => {
                        if let Some((id, name, input_json)) = current_tool.take() {
                            let input: serde_json::Value =
                                serde_json::from_str(&input_json).unwrap_or_default();

                            let _ = event_tx
                                .send(AgentEvent::ToolStart {
                                    name: name.clone(),
                                    input: serde_json::to_string_pretty(&input)
                                        .unwrap_or(input_json.clone()),
                                })
                                .await;

                            // Add to content blocks
                            current_content.push(ContentBlock::ToolUse {
                                id: id.clone(),
                                name: name.clone(),
                                input: input.clone(),
                            });

                            // Check if confirmation needed
                            let needs_confirm =
                                !self.auto_confirm && self.tools.requires_confirmation(&name);

                            if needs_confirm {
                                pending_confirmation = Some((id, name, input));
                            } else {
                                // Execute immediately
                                let result = self.tools.execute(&name, input).await?;
                                let _ = event_tx
                                    .send(AgentEvent::ToolResult {
                                        name: name.clone(),
                                        output: result.output.clone(),
                                        is_error: result.is_error,
                                    })
                                    .await;

                                // Store for adding to messages after stream completes
                            }
                        }
                    }
                    StreamingEvent::Done(response) => {
                        let _ = event_tx
                            .send(AgentEvent::Usage {
                                input_tokens: response.usage.input_tokens,
                                output_tokens: response.usage.output_tokens,
                            })
                            .await;

                        // Finalize content
                        if !current_text.is_empty() {
                            current_content.push(ContentBlock::Text {
                                text: std::mem::take(&mut current_text),
                            });
                        }

                        // Add assistant message
                        if !current_content.is_empty() {
                            self.messages
                                .push(Message::assistant(std::mem::take(&mut current_content)));
                        }

                        // Handle pending confirmation
                        if let Some((_id, name, input)) = pending_confirmation.take() {
                            let _ = event_tx
                                .send(AgentEvent::ConfirmationNeeded {
                                    tool_name: name.clone(),
                                    input: serde_json::to_string_pretty(&input).unwrap_or_default(),
                                })
                                .await;
                            // Return - UI will call continue_with_confirmation
                            return Ok(());
                        }

                        // Check if we need to continue (tool results to process)
                        if response.stop_reason == Some(StopReason::ToolUse) {
                            // Execute pending tools and continue loop
                            let mut results = Vec::new();
                            for block in self.messages.last().map(|m| &m.content).unwrap_or(&vec![])
                            {
                                if let ContentBlock::ToolUse { id, name, input } = block {
                                    if !self.auto_confirm && self.tools.requires_confirmation(name)
                                    {
                                        // Already handled above
                                        continue;
                                    }
                                    let result = self.tools.execute(name, input.clone()).await?;
                                    results.push(if result.is_error {
                                        ToolResultBlock::error(id.clone(), result.output)
                                    } else {
                                        ToolResultBlock::success(id.clone(), result.output)
                                    });
                                }
                            }

                            if !results.is_empty() {
                                self.messages.push(Message::user_with_tool_results(results));
                                continue; // Continue the loop
                            }
                        }

                        // Done
                        let _ = event_tx.send(AgentEvent::TurnComplete).await;
                        return Ok(());
                    }
                    StreamingEvent::Error(e) => {
                        let _ = event_tx.send(AgentEvent::Error(e)).await;
                        return Ok(());
                    }
                }
            }
        }
    }

    /// Clear conversation history
    pub fn clear_history(&mut self) {
        self.messages.clear();
    }

    /// Get current message count
    pub fn message_count(&self) -> usize {
        self.messages.len()
    }

    /// Get current messages (for compaction)
    #[allow(dead_code)] // Will be used for external inspection
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// Compact history by summarizing older messages
    /// 
    /// This keeps the most recent `keep_recent` messages intact and replaces
    /// older messages with a summary. Returns a description of what was done.
    pub fn compact_history(&mut self, keep_recent: usize) -> CompactResult {
        if self.messages.len() <= keep_recent {
            return CompactResult {
                messages_before: self.messages.len(),
                messages_after: self.messages.len(),
                tokens_before: ContextManager::calculate_messages_tokens(&self.messages),
                tokens_after: ContextManager::calculate_messages_tokens(&self.messages),
                summary: None,
            };
        }

        let tokens_before = ContextManager::calculate_messages_tokens(&self.messages);
        let (to_summarize, to_keep) = self.context.partition_for_summary(&self.messages, keep_recent);

        // Build a text summary of the older messages
        let mut summary_parts = Vec::new();
        for msg in &to_summarize {
            let role = match msg.role {
                crate::api::Role::User => "User",
                crate::api::Role::Assistant => "Assistant",
            };
            
            for block in &msg.content {
                match block {
                    ContentBlock::Text { text } => {
                        // Truncate long text
                        let truncated = if text.len() > 200 {
                            format!("{}...", &text[..200])
                        } else {
                            text.clone()
                        };
                        summary_parts.push(format!("{role}: {truncated}"));
                    }
                    ContentBlock::ToolUse { name, .. } => {
                        summary_parts.push(format!("{role}: [Used tool: {name}]"));
                    }
                    ContentBlock::ToolResult(result) => {
                        let output_preview = if result.content.len() > 100 {
                            format!("{}...", &result.content[..100])
                        } else {
                            result.content.clone()
                        };
                        summary_parts.push(format!("Tool result: {output_preview}"));
                    }
                }
            }
        }

        let summary_text = format!(
            "[Conversation Summary - {} earlier messages compacted]\n\n{}",
            to_summarize.len(),
            summary_parts.join("\n")
        );

        // Create new message list: summary + recent messages
        let mut new_messages = vec![Message::user(format!(
            "[Context from earlier in conversation:]\n{summary_text}"
        ))];
        new_messages.extend(to_keep);

        let messages_before = self.messages.len();
        self.messages = new_messages;
        let tokens_after = ContextManager::calculate_messages_tokens(&self.messages);

        CompactResult {
            messages_before,
            messages_after: self.messages.len(),
            tokens_before,
            tokens_after,
            summary: Some(summary_text),
        }
    }
}

/// Result of compacting conversation history
#[derive(Debug)]
pub struct CompactResult {
    pub messages_before: usize,
    pub messages_after: usize,
    pub tokens_before: usize,
    pub tokens_after: usize,
    pub summary: Option<String>,
}
