use anyhow::Result;
use tokio::sync::mpsc;

use crate::api::{
    AnthropicClient, ContentBlock, Message, StopReason, StreamingEvent, ToolResultBlock,
};
use crate::tools::ToolRegistry;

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
    tools: ToolRegistry,
    messages: Vec<Message>,
    auto_confirm: bool,
}

impl Agent {
    pub fn new(client: AnthropicClient, tools: ToolRegistry, auto_confirm: bool) -> Self {
        Self {
            client,
            tools,
            messages: Vec::new(),
            auto_confirm,
        }
    }

    /// Get the tool registry for UI to check confirmations
    #[allow(dead_code)] // Will be used for tool introspection
    pub fn tools(&self) -> &ToolRegistry {
        &self.tools
    }

    /// Run a single prompt without streaming (for non-interactive mode)
    pub async fn run_once(&mut self, prompt: &str) -> Result<String> {
        self.messages.push(Message::user(prompt));

        loop {
            let response = self
                .client
                .request(SYSTEM_PROMPT, &self.messages, &self.tools.list())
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
        loop {
            let mut stream = self
                .client
                .stream(SYSTEM_PROMPT, &self.messages, &self.tools.list())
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
}
