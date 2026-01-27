use anyhow::{Context, Result};
use futures::StreamExt;
use reqwest::Client;
use reqwest_eventsource::{Event, EventSource};
use tokio::sync::mpsc;

use super::types::*;

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2023-06-01";

pub struct AnthropicClient {
    client: Client,
    api_key: String,
    model: String,
}

impl AnthropicClient {
    /// Get the current model ID
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Set the model ID
    pub fn set_model(&mut self, model: &str) {
        self.model = model.to_string();
    }

    /// Get the API key (for sharing with subagents)
    pub fn api_key(&self) -> &str {
        &self.api_key
    }
}

/// Events emitted during streaming
#[derive(Debug, Clone)]
pub enum StreamingEvent {
    /// Text chunk received
    Text(String),
    /// Tool use started (id, name)
    ToolStart { id: String, name: String },
    /// Tool input JSON chunk
    ToolInput(String),
    /// Tool use completed
    ToolEnd,
    /// Message completed
    Done(MessagesResponse),
    /// Error occurred
    Error(String),
}

impl AnthropicClient {
    pub fn new(api_key: &str, model: &str) -> Self {
        Self {
            client: Client::new(),
            api_key: api_key.to_string(),
            model: model.to_string(),
        }
    }

    /// Stream a request and send events through a channel
    pub async fn stream(
        &self,
        system: &str,
        messages: &[Message],
        tools: &[Tool],
    ) -> Result<mpsc::Receiver<StreamingEvent>> {
        let (tx, rx) = mpsc::channel(100);

        let request = MessagesRequest {
            model: self.model.clone(),
            max_tokens: 8192,
            system: system.to_string(),
            messages: messages.to_vec(),
            tools: tools.to_vec(),
            stream: true,
        };

        let req = self
            .client
            .post(API_URL)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
            .json(&request);

        let mut es = EventSource::new(req).context("Failed to create event source")?;

        // Spawn task to process stream
        tokio::spawn(async move {
            let mut response_builder = ResponseBuilder::new();

            while let Some(event) = es.next().await {
                match event {
                    Ok(Event::Open) => {}
                    Ok(Event::Message(msg)) => {
                        if msg.data == "[DONE]" {
                            break;
                        }

                        match serde_json::from_str::<StreamEvent>(&msg.data) {
                            Ok(stream_event) => {
                                if let Some(emit) = response_builder.process_event(stream_event) {
                                    if tx.send(emit).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::warn!("Failed to parse event: {} - {}", e, msg.data);
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(StreamingEvent::Error(e.to_string())).await;
                        break;
                    }
                }
            }

            // Send final response
            let response = response_builder.build();
            let _ = tx.send(StreamingEvent::Done(response)).await;
        });

        Ok(rx)
    }

    /// Non-streaming request (simpler for some cases)
    pub async fn request(
        &self,
        system: &str,
        messages: &[Message],
        tools: &[Tool],
    ) -> Result<MessagesResponse> {
        let request = MessagesRequest {
            model: self.model.clone(),
            max_tokens: 8192,
            system: system.to_string(),
            messages: messages.to_vec(),
            tools: tools.to_vec(),
            stream: false,
        };

        let response = self
            .client
            .post(API_URL)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
            .json(&request)
            .send()
            .await
            .context("Failed to send request")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("API error {status}: {body}");
        }

        response.json().await.context("Failed to parse response")
    }
}

/// Builds the final response from streaming events
struct ResponseBuilder {
    id: String,
    content: Vec<ContentBlock>,
    current_text: String,
    current_tool: Option<ToolBuilder>,
    stop_reason: Option<StopReason>,
    usage: Usage,
}

struct ToolBuilder {
    id: String,
    name: String,
    input_json: String,
}

impl ResponseBuilder {
    fn new() -> Self {
        Self {
            id: String::new(),
            content: Vec::new(),
            current_text: String::new(),
            current_tool: None,
            stop_reason: None,
            usage: Usage::default(),
        }
    }

    fn process_event(&mut self, event: StreamEvent) -> Option<StreamingEvent> {
        match event {
            StreamEvent::MessageStart { message } => {
                self.id = message.id;
                self.usage = message.usage;
                None
            }
            StreamEvent::ContentBlockStart { content_block, .. } => match content_block {
                ContentBlockStartData::Text { text } => {
                    self.current_text = text.clone();
                    if !text.is_empty() {
                        Some(StreamingEvent::Text(text))
                    } else {
                        None
                    }
                }
                ContentBlockStartData::ToolUse { id, name } => {
                    self.current_tool = Some(ToolBuilder {
                        id: id.clone(),
                        name: name.clone(),
                        input_json: String::new(),
                    });
                    Some(StreamingEvent::ToolStart { id, name })
                }
            },
            StreamEvent::ContentBlockDelta { delta, .. } => match delta {
                DeltaData::TextDelta { text } => {
                    self.current_text.push_str(&text);
                    Some(StreamingEvent::Text(text))
                }
                DeltaData::InputJsonDelta { partial_json } => {
                    if let Some(tool) = &mut self.current_tool {
                        tool.input_json.push_str(&partial_json);
                    }
                    Some(StreamingEvent::ToolInput(partial_json))
                }
            },
            StreamEvent::ContentBlockStop { .. } => {
                // Finalize current block
                if let Some(tool) = self.current_tool.take() {
                    let input: serde_json::Value =
                        serde_json::from_str(&tool.input_json).unwrap_or(serde_json::Value::Null);
                    self.content.push(ContentBlock::ToolUse {
                        id: tool.id,
                        name: tool.name,
                        input,
                    });
                    Some(StreamingEvent::ToolEnd)
                } else if !self.current_text.is_empty() {
                    self.content.push(ContentBlock::Text {
                        text: std::mem::take(&mut self.current_text),
                    });
                    None
                } else {
                    None
                }
            }
            StreamEvent::MessageDelta { delta, usage } => {
                self.stop_reason = delta.stop_reason;
                if let Some(u) = usage {
                    self.usage.output_tokens = u.output_tokens;
                }
                None
            }
            StreamEvent::MessageStop => None,
            StreamEvent::Ping => None,
            StreamEvent::Error { error } => Some(StreamingEvent::Error(error.message)),
        }
    }

    fn build(self) -> MessagesResponse {
        MessagesResponse {
            id: self.id,
            content: self.content,
            stop_reason: self.stop_reason,
            usage: self.usage,
        }
    }
}
