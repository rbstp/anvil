//! Background hammer execution
//!
//! Runs hammers (subagents) in background tokio tasks with their own
//! API clients and tool execution capabilities.

// Allow dead code - this is new infrastructure that will be integrated
#![allow(dead_code)]
#![allow(unused_imports)]

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio::task::JoinHandle;

use crate::api::{AnthropicClient, ContentBlock, Message, StopReason, StreamingEvent, ToolResultBlock};
use crate::tools::ToolRegistry;

use super::hammer::{Hammer, HammerOutputType, HammerStatus};

/// Events emitted by a running hammer
#[derive(Debug, Clone)]
pub enum HammerEvent {
    /// Hammer started running
    Started { name: String },
    /// Text output from the hammer
    Text { name: String, text: String },
    /// Tool execution started
    ToolStart { name: String, tool: String, input: String },
    /// Tool execution completed
    ToolResult { name: String, tool: String, output: String, is_error: bool },
    /// Hammer needs approval for a tool
    ApprovalNeeded { name: String, tool: String, input: String },
    /// Hammer completed successfully
    Completed { name: String, summary: String },
    /// Hammer failed
    Failed { name: String, error: String },
    /// Hammer was cancelled
    Cancelled { name: String },
    /// Hammer status changed
    StatusChanged { name: String, status: String },
}

/// State for a running hammer
struct RunningHammer {
    /// The hammer data
    hammer: Arc<RwLock<Hammer>>,
    /// Task handle for the running agent
    handle: JoinHandle<()>,
    /// Channel to send control commands
    control_tx: mpsc::Sender<HammerControl>,
}

/// Control commands for a running hammer
#[derive(Debug)]
enum HammerControl {
    /// Approve a pending tool execution
    Approve,
    /// Reject a pending tool execution
    Reject,
    /// Pause execution
    Pause,
    /// Resume execution
    Resume,
    /// Cancel the hammer
    Cancel,
}

/// Manages background execution of hammers
pub struct HammerRunner {
    /// Running hammers by name
    running: HashMap<String, RunningHammer>,
    /// Event sender for UI updates
    event_tx: mpsc::Sender<HammerEvent>,
    /// API client factory (base URL and API key)
    api_key: String,
    /// Default model for hammers
    default_model: String,
    /// Tool registry
    tools: Arc<ToolRegistry>,
}

impl HammerRunner {
    /// Create a new hammer runner
    pub fn new(
        api_key: String,
        default_model: String,
        tools: Arc<ToolRegistry>,
        event_tx: mpsc::Sender<HammerEvent>,
    ) -> Self {
        Self {
            running: HashMap::new(),
            event_tx,
            api_key,
            default_model,
            tools,
        }
    }

    /// Start a hammer running in the background
    pub async fn start(&mut self, hammer: Hammer) -> Result<(), String> {
        let name = hammer.name.clone();
        
        if self.running.contains_key(&name) {
            return Err(format!("Hammer '{name}' is already running"));
        }

        // Create control channel
        let (control_tx, control_rx) = mpsc::channel::<HammerControl>(16);

        // Wrap hammer in Arc<RwLock> for shared access
        let hammer = Arc::new(RwLock::new(hammer));
        let hammer_clone = Arc::clone(&hammer);

        // Create API client for this hammer
        let model = {
            let h = hammer.read().await;
            h.model.clone().unwrap_or_else(|| self.default_model.clone())
        };
        let client = AnthropicClient::new(&self.api_key, &model);

        // Clone what we need for the task
        let event_tx = self.event_tx.clone();
        let tools = Arc::clone(&self.tools);
        let task_desc = {
            let h = hammer.read().await;
            h.task.clone()
        };
        let hammer_name = name.clone();

        // Spawn the background task
        let handle = tokio::spawn(async move {
            run_hammer_task(
                hammer_clone,
                client,
                tools,
                control_rx,
                event_tx,
                &hammer_name,
                &task_desc,
            )
            .await;
        });

        // Store the running hammer
        self.running.insert(name.clone(), RunningHammer {
            hammer,
            handle,
            control_tx,
        });

        // Send started event
        let _ = self.event_tx.send(HammerEvent::Started { name }).await;

        Ok(())
    }

    /// Approve a pending tool execution
    pub async fn approve(&self, name: &str) -> Result<(), String> {
        if let Some(running) = self.running.get(name) {
            running.control_tx.send(HammerControl::Approve).await
                .map_err(|_| format!("Failed to send approval to hammer '{name}'"))?;
            Ok(())
        } else {
            Err(format!("Hammer '{name}' is not running"))
        }
    }

    /// Reject a pending tool execution
    pub async fn reject(&self, name: &str) -> Result<(), String> {
        if let Some(running) = self.running.get(name) {
            running.control_tx.send(HammerControl::Reject).await
                .map_err(|_| format!("Failed to send rejection to hammer '{name}'"))?;
            Ok(())
        } else {
            Err(format!("Hammer '{name}' is not running"))
        }
    }

    /// Pause a running hammer
    pub async fn pause(&self, name: &str) -> Result<(), String> {
        if let Some(running) = self.running.get(name) {
            running.control_tx.send(HammerControl::Pause).await
                .map_err(|_| format!("Failed to send pause to hammer '{name}'"))?;
            Ok(())
        } else {
            Err(format!("Hammer '{name}' is not running"))
        }
    }

    /// Resume a paused hammer
    pub async fn resume(&self, name: &str) -> Result<(), String> {
        if let Some(running) = self.running.get(name) {
            running.control_tx.send(HammerControl::Resume).await
                .map_err(|_| format!("Failed to send resume to hammer '{name}'"))?;
            Ok(())
        } else {
            Err(format!("Hammer '{name}' is not running"))
        }
    }

    /// Cancel a running hammer
    pub async fn cancel(&mut self, name: &str) -> Result<(), String> {
        if let Some(running) = self.running.remove(name) {
            // Send cancel signal
            let _ = running.control_tx.send(HammerControl::Cancel).await;
            // Abort the task
            running.handle.abort();
            
            // Update hammer status
            let mut hammer = running.hammer.write().await;
            hammer.cancel();
            
            // Send event
            let _ = self.event_tx.send(HammerEvent::Cancelled { name: name.to_string() }).await;
            Ok(())
        } else {
            Err(format!("Hammer '{name}' is not running"))
        }
    }

    /// Check if a hammer is running
    pub fn is_running(&self, name: &str) -> bool {
        self.running.contains_key(name)
    }

    /// Get list of running hammer names
    pub fn running_names(&self) -> Vec<String> {
        self.running.keys().cloned().collect()
    }

    /// Get a snapshot of a running hammer's state
    pub async fn get_hammer(&self, name: &str) -> Option<Hammer> {
        if let Some(running) = self.running.get(name) {
            let hammer = running.hammer.read().await;
            Some(hammer.clone())
        } else {
            None
        }
    }

    /// Clean up completed hammers and return their final states
    pub async fn cleanup_completed(&mut self) -> Vec<Hammer> {
        let mut completed = Vec::new();
        let mut to_remove = Vec::new();

        for (name, running) in &self.running {
            if running.handle.is_finished() {
                to_remove.push(name.clone());
            }
        }

        for name in to_remove {
            if let Some(running) = self.running.remove(&name) {
                let hammer = running.hammer.read().await;
                completed.push(hammer.clone());
            }
        }

        completed
    }
}

/// System prompt for hammers
const HAMMER_SYSTEM_PROMPT: &str = r#"You are a focused subagent working on a specific task.

## Your Mission
Complete the task you've been assigned efficiently and thoroughly.

## Guidelines
1. Focus only on your assigned task
2. Use tools proactively to gather information and make changes
3. Be thorough but concise in your work
4. Report your progress and findings clearly
5. When you've completed the task, summarize what you did

## Constraints
- Stay focused on your task - don't go off on tangents
- If you encounter blockers, report them clearly
- Be careful with destructive operations
"#;

/// Run a hammer in a background task
async fn run_hammer_task(
    hammer: Arc<RwLock<Hammer>>,
    client: AnthropicClient,
    tools: Arc<ToolRegistry>,
    mut control_rx: mpsc::Receiver<HammerControl>,
    event_tx: mpsc::Sender<HammerEvent>,
    name: &str,
    task: &str,
) {
    // Mark as running
    {
        let mut h = hammer.write().await;
        h.start();
    }

    // Build initial message
    let initial_prompt = format!("Your task: {task}\n\nPlease complete this task.");
    let mut messages = vec![Message::user(&initial_prompt)];

    // Agent loop
    loop {
        // Check for control messages (non-blocking)
        match control_rx.try_recv() {
            Ok(HammerControl::Cancel) => {
                let mut h = hammer.write().await;
                h.cancel();
                let _ = event_tx.send(HammerEvent::Cancelled { name: name.to_string() }).await;
                return;
            }
            Ok(HammerControl::Pause) => {
                let mut h = hammer.write().await;
                h.pause();
                let _ = event_tx.send(HammerEvent::StatusChanged { 
                    name: name.to_string(),
                    status: "paused".to_string(),
                }).await;
                
                // Wait for resume
                loop {
                    if let Some(ctrl) = control_rx.recv().await {
                        match ctrl {
                            HammerControl::Resume => {
                                let mut h = hammer.write().await;
                                h.resume();
                                let _ = event_tx.send(HammerEvent::StatusChanged { 
                                    name: name.to_string(),
                                    status: "running".to_string(),
                                }).await;
                                break;
                            }
                            HammerControl::Cancel => {
                                let mut h = hammer.write().await;
                                h.cancel();
                                let _ = event_tx.send(HammerEvent::Cancelled { name: name.to_string() }).await;
                                return;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }

        // Make API request
        let stream_result = client.stream(HAMMER_SYSTEM_PROMPT, &messages, &tools.list()).await;
        
        let mut stream = match stream_result {
            Ok(s) => s,
            Err(e) => {
                let error = e.to_string();
                let mut h = hammer.write().await;
                h.fail(&error);
                let _ = event_tx.send(HammerEvent::Failed { 
                    name: name.to_string(),
                    error,
                }).await;
                return;
            }
        };

        let mut current_content: Vec<ContentBlock> = Vec::new();
        let mut current_text = String::new();
        let mut current_tool: Option<(String, String, String)> = None;
        let mut pending_approval: Option<(String, String, serde_json::Value)> = None;
        let mut stop_reason = None;

        // Process stream
        while let Some(event) = stream.recv().await {
            match event {
                StreamingEvent::Text(text) => {
                    current_text.push_str(&text);
                    {
                        let mut h = hammer.write().await;
                        h.add_text(&text);
                    }
                    let _ = event_tx.send(HammerEvent::Text { 
                        name: name.to_string(),
                        text,
                    }).await;
                }
                StreamingEvent::ToolStart { id, name: tool_name } => {
                    if !current_text.is_empty() {
                        current_content.push(ContentBlock::Text {
                            text: std::mem::take(&mut current_text),
                        });
                    }
                    current_tool = Some((id, tool_name, String::new()));
                }
                StreamingEvent::ToolInput(json) => {
                    if let Some((_, _, ref mut input)) = current_tool {
                        input.push_str(&json);
                    }
                }
                StreamingEvent::ToolEnd => {
                    if let Some((id, tool_name, input_json)) = current_tool.take() {
                        let input: serde_json::Value = serde_json::from_str(&input_json).unwrap_or_default();
                        
                        let input_pretty = serde_json::to_string_pretty(&input).unwrap_or(input_json.clone());
                        
                        {
                            let mut h = hammer.write().await;
                            h.add_tool_call(&tool_name, input.clone());
                        }
                        
                        let _ = event_tx.send(HammerEvent::ToolStart { 
                            name: name.to_string(),
                            tool: tool_name.clone(),
                            input: input_pretty.clone(),
                        }).await;

                        current_content.push(ContentBlock::ToolUse {
                            id: id.clone(),
                            name: tool_name.clone(),
                            input: input.clone(),
                        });

                        // Check if confirmation needed
                        if tools.requires_confirmation(&tool_name) {
                            pending_approval = Some((id, tool_name, input));
                        }
                    }
                }
                StreamingEvent::Done(response) => {
                    if !current_text.is_empty() {
                        current_content.push(ContentBlock::Text {
                            text: std::mem::take(&mut current_text),
                        });
                    }
                    stop_reason = response.stop_reason;
                    break;
                }
                StreamingEvent::Error(e) => {
                    let mut h = hammer.write().await;
                    h.fail(&e);
                    let _ = event_tx.send(HammerEvent::Failed { 
                        name: name.to_string(),
                        error: e,
                    }).await;
                    return;
                }
            }
        }

        // Add assistant message
        if !current_content.is_empty() {
            messages.push(Message::assistant(std::mem::take(&mut current_content)));
        }

        // Handle pending approval
        if let Some((tool_id, tool_name, tool_input)) = pending_approval {
            {
                let mut h = hammer.write().await;
                h.wait_for_approval(
                    tool_name.clone(),
                    serde_json::to_string_pretty(&tool_input).unwrap_or_default(),
                );
            }
            
            let _ = event_tx.send(HammerEvent::ApprovalNeeded { 
                name: name.to_string(),
                tool: tool_name.clone(),
                input: serde_json::to_string_pretty(&tool_input).unwrap_or_default(),
            }).await;

            // Wait for approval decision
            let approved = loop {
                if let Some(ctrl) = control_rx.recv().await {
                    match ctrl {
                        HammerControl::Approve => break true,
                        HammerControl::Reject => break false,
                        HammerControl::Cancel => {
                            let mut h = hammer.write().await;
                            h.cancel();
                            let _ = event_tx.send(HammerEvent::Cancelled { name: name.to_string() }).await;
                            return;
                        }
                        _ => {}
                    }
                }
            };

            if approved {
                // Execute the tool
                match tools.execute(&tool_name, tool_input.clone()).await {
                    Ok(result) => {
                        {
                            let mut h = hammer.write().await;
                            h.add_tool_result(&tool_name, &result.output, result.is_error);
                            h.status = HammerStatus::Running;
                        }
                        
                        let _ = event_tx.send(HammerEvent::ToolResult { 
                            name: name.to_string(),
                            tool: tool_name.clone(),
                            output: result.output.clone(),
                            is_error: result.is_error,
                        }).await;

                        let tool_result = if result.is_error {
                            ToolResultBlock::error(tool_id, result.output)
                        } else {
                            ToolResultBlock::success(tool_id, result.output)
                        };
                        messages.push(Message::user_with_tool_results(vec![tool_result]));
                    }
                    Err(e) => {
                        let error = e.to_string();
                        let mut h = hammer.write().await;
                        h.fail(&error);
                        let _ = event_tx.send(HammerEvent::Failed { 
                            name: name.to_string(),
                            error,
                        }).await;
                        return;
                    }
                }
            } else {
                // Rejected - send error result
                let tool_result = ToolResultBlock::error(tool_id, "User rejected tool execution".into());
                messages.push(Message::user_with_tool_results(vec![tool_result]));
            }
            continue;
        }

        // Execute non-confirmation tools
        if stop_reason == Some(StopReason::ToolUse) {
            let mut results = Vec::new();
            
            if let Some(last_msg) = messages.last() {
                for block in &last_msg.content {
                    if let ContentBlock::ToolUse { id, name: tool_name, input } = block {
                        if tools.requires_confirmation(tool_name) {
                            continue; // Already handled above
                        }
                        
                        match tools.execute(tool_name, input.clone()).await {
                            Ok(result) => {
                                {
                                    let mut h = hammer.write().await;
                                    h.add_tool_result(tool_name, &result.output, result.is_error);
                                }
                                
                                let _ = event_tx.send(HammerEvent::ToolResult { 
                                    name: name.to_string(),
                                    tool: tool_name.clone(),
                                    output: result.output.clone(),
                                    is_error: result.is_error,
                                }).await;

                                results.push(if result.is_error {
                                    ToolResultBlock::error(id.clone(), result.output)
                                } else {
                                    ToolResultBlock::success(id.clone(), result.output)
                                });
                            }
                            Err(e) => {
                                let error = e.to_string();
                                let mut h = hammer.write().await;
                                h.fail(&error);
                                let _ = event_tx.send(HammerEvent::Failed { 
                                    name: name.to_string(),
                                    error,
                                }).await;
                                return;
                            }
                        }
                    }
                }
            }

            if !results.is_empty() {
                messages.push(Message::user_with_tool_results(results));
                continue;
            }
        }

        // Check if done
        if stop_reason == Some(StopReason::EndTurn) {
            // Extract summary from last text
            let summary = messages.last()
                .and_then(|m| m.content.iter().find_map(|b| {
                    if let ContentBlock::Text { text } = b {
                        Some(text.clone())
                    } else {
                        None
                    }
                }))
                .unwrap_or_else(|| "Task completed".to_string());

            {
                let mut h = hammer.write().await;
                h.complete(&summary);
            }
            
            let _ = event_tx.send(HammerEvent::Completed { 
                name: name.to_string(),
                summary,
            }).await;
            return;
        }

        // Max iterations check
        if messages.len() > 100 {
            let mut h = hammer.write().await;
            h.fail("Maximum iterations exceeded");
            let _ = event_tx.send(HammerEvent::Failed { 
                name: name.to_string(),
                error: "Maximum iterations exceeded".to_string(),
            }).await;
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hammer_event_creation() {
        let event = HammerEvent::Started { name: "test".to_string() };
        match event {
            HammerEvent::Started { name } => assert_eq!(name, "test"),
            _ => panic!("Wrong event type"),
        }
    }
}
