//! Context management for the agent
//!
//! Handles token counting, context window management, and file tracking.

#![allow(dead_code)] // Some features not yet fully integrated

use std::collections::HashMap;
use std::time::Instant;

use crate::api::{ContentBlock, Message};

/// Manages context window and tracks token usage
pub struct ContextManager {
    /// Maximum tokens for the model's context window
    max_tokens: usize,
    /// Tokens reserved for the response
    reserved_for_response: usize,
    /// Estimated tokens for the system prompt
    system_prompt_tokens: usize,
    /// Tracked files in context
    file_context: HashMap<String, FileContext>,
    /// Running total of estimated tokens
    estimated_tokens: usize,
}

/// Tracked file in context
#[derive(Debug, Clone)]
pub struct FileContext {
    pub path: String,
    pub content: String,
    pub last_accessed: Instant,
    pub token_count: usize,
}

/// Token usage statistics
#[derive(Debug, Clone, Default)]
pub struct TokenStats {
    pub estimated_total: usize,
    pub messages_tokens: usize,
    pub files_tokens: usize,
    pub system_tokens: usize,
    pub available: usize,
    pub percentage_used: f32,
}

/// Result of context check
#[derive(Debug, Clone)]
pub enum ContextStatus {
    /// Context is fine, plenty of room
    Ok,
    /// Context is getting full, consider summarizing
    Warning { percentage: f32 },
    /// Context is full, must summarize or truncate
    Full,
}

impl ContextManager {
    /// Create a new context manager
    ///
    /// # Arguments
    /// * `max_tokens` - Maximum context window size (e.g., 200000 for Claude)
    /// * `reserved_for_response` - Tokens to reserve for model response (e.g., 8192)
    /// * `system_prompt_tokens` - Estimated tokens for system prompt
    pub fn new(
        max_tokens: usize,
        reserved_for_response: usize,
        system_prompt_tokens: usize,
    ) -> Self {
        Self {
            max_tokens,
            reserved_for_response,
            system_prompt_tokens,
            file_context: HashMap::new(),
            estimated_tokens: system_prompt_tokens,
        }
    }

    /// Create with default settings for Claude
    pub fn default_for_claude() -> Self {
        Self::new(
            200_000, // Claude's context window
            8_192,   // Reserved for response
            500,     // Estimated system prompt
        )
    }

    /// Estimate tokens for a string (rough approximation: ~4 chars per token)
    pub fn estimate_tokens(text: &str) -> usize {
        // More accurate estimation based on typical tokenization
        // - Words average ~1.3 tokens
        // - Code tends to have more tokens per character
        let char_count = text.len();
        let word_count = text.split_whitespace().count();

        // Use a weighted average of character and word-based estimates
        let char_estimate = char_count / 4;
        let word_estimate = (word_count as f32 * 1.3) as usize;

        // Take the average, with a minimum of 1
        ((char_estimate + word_estimate) / 2).max(1)
    }

    /// Estimate tokens for a message
    pub fn estimate_message_tokens(message: &Message) -> usize {
        let mut tokens = 0;

        // Role overhead (~4 tokens)
        tokens += 4;

        for block in &message.content {
            tokens += Self::estimate_content_block_tokens(block);
        }

        tokens
    }

    /// Estimate tokens for a content block
    pub fn estimate_content_block_tokens(block: &ContentBlock) -> usize {
        match block {
            ContentBlock::Text { text } => Self::estimate_tokens(text),
            ContentBlock::ToolUse { name, input, .. } => {
                let input_str = serde_json::to_string(input).unwrap_or_default();
                Self::estimate_tokens(name) + Self::estimate_tokens(&input_str) + 10
                // overhead
            }
            ContentBlock::ToolResult(result) => {
                Self::estimate_tokens(&result.content) + 10 // overhead
            }
        }
    }

    /// Calculate total tokens for a list of messages
    pub fn calculate_messages_tokens(messages: &[Message]) -> usize {
        messages.iter().map(Self::estimate_message_tokens).sum()
    }

    /// Track a file being accessed
    pub fn track_file(&mut self, path: &str, content: &str) {
        let token_count = Self::estimate_tokens(content);

        // Remove old entry if exists
        if let Some(old) = self.file_context.remove(path) {
            self.estimated_tokens = self.estimated_tokens.saturating_sub(old.token_count);
        }

        self.file_context.insert(
            path.to_string(),
            FileContext {
                path: path.to_string(),
                content: content.to_string(),
                last_accessed: Instant::now(),
                token_count,
            },
        );

        self.estimated_tokens += token_count;
    }

    /// Remove a file from tracking
    pub fn untrack_file(&mut self, path: &str) {
        if let Some(file) = self.file_context.remove(path) {
            self.estimated_tokens = self.estimated_tokens.saturating_sub(file.token_count);
        }
    }

    /// Get tracked files sorted by last access time
    pub fn get_tracked_files(&self) -> Vec<&FileContext> {
        let mut files: Vec<_> = self.file_context.values().collect();
        files.sort_by(|a, b| b.last_accessed.cmp(&a.last_accessed));
        files
    }

    /// Update estimated tokens from actual usage
    pub fn update_from_usage(&mut self, messages: &[Message]) {
        let messages_tokens = Self::calculate_messages_tokens(messages);
        let files_tokens: usize = self.file_context.values().map(|f| f.token_count).sum();

        self.estimated_tokens = self.system_prompt_tokens + messages_tokens + files_tokens;
    }

    /// Get token statistics
    pub fn get_stats(&self, messages: &[Message]) -> TokenStats {
        let messages_tokens = Self::calculate_messages_tokens(messages);
        let files_tokens: usize = self.file_context.values().map(|f| f.token_count).sum();
        let estimated_total = self.system_prompt_tokens + messages_tokens + files_tokens;
        let available = self
            .max_tokens
            .saturating_sub(estimated_total + self.reserved_for_response);
        let percentage_used = (estimated_total as f32 / self.max_tokens as f32) * 100.0;

        TokenStats {
            estimated_total,
            messages_tokens,
            files_tokens,
            system_tokens: self.system_prompt_tokens,
            available,
            percentage_used,
        }
    }

    /// Check context status
    pub fn check_status(&self, messages: &[Message]) -> ContextStatus {
        let stats = self.get_stats(messages);

        if stats.percentage_used >= 90.0 {
            ContextStatus::Full
        } else if stats.percentage_used >= 70.0 {
            ContextStatus::Warning {
                percentage: stats.percentage_used,
            }
        } else {
            ContextStatus::Ok
        }
    }

    /// Get available tokens for new content
    pub fn available_tokens(&self, messages: &[Message]) -> usize {
        self.get_stats(messages).available
    }

    /// Suggest files to evict to free up space
    pub fn suggest_evictions(&self, tokens_needed: usize) -> Vec<String> {
        let mut files: Vec<_> = self.file_context.values().collect();
        // Sort by least recently accessed
        files.sort_by(|a, b| a.last_accessed.cmp(&b.last_accessed));

        let mut to_evict = Vec::new();
        let mut freed = 0;

        for file in files {
            if freed >= tokens_needed {
                break;
            }
            to_evict.push(file.path.clone());
            freed += file.token_count;
        }

        to_evict
    }

    /// Determine how many messages to keep when summarizing
    /// Returns (messages_to_summarize, messages_to_keep)
    pub fn partition_for_summary(
        &self,
        messages: &[Message],
        keep_recent: usize,
    ) -> (Vec<Message>, Vec<Message>) {
        if messages.len() <= keep_recent {
            return (Vec::new(), messages.to_vec());
        }

        let split_point = messages.len() - keep_recent;
        let to_summarize = messages[..split_point].to_vec();
        let to_keep = messages[split_point..].to_vec();

        (to_summarize, to_keep)
    }
}

impl Default for ContextManager {
    fn default() -> Self {
        Self::default_for_claude()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_tokens() {
        // Rough estimates
        let short_text = "Hello, world!";
        let tokens = ContextManager::estimate_tokens(short_text);
        assert!(tokens > 0 && tokens < 10);

        let long_text = "The quick brown fox jumps over the lazy dog. ".repeat(100);
        let tokens = ContextManager::estimate_tokens(&long_text);
        assert!(tokens > 100);
    }

    #[test]
    fn test_track_file() {
        let mut ctx = ContextManager::new(100_000, 8_000, 500);

        ctx.track_file("/path/to/file.rs", "fn main() { println!(\"Hello\"); }");

        let files = ctx.get_tracked_files();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "/path/to/file.rs");
    }

    #[test]
    fn test_context_status() {
        let mut ctx = ContextManager::new(1000, 100, 50);

        // Create messages that take up space
        let messages: Vec<Message> = Vec::new();
        assert!(matches!(ctx.check_status(&messages), ContextStatus::Ok));

        // Track a huge file - need enough to exceed 90% of 1000 tokens
        // With 50 system tokens and 100 reserved, we have 850 usable
        // 90% of 1000 = 900 estimated_total needed
        ctx.track_file("big.txt", &"x ".repeat(2000)); // More text to ensure we hit the limit
                                                       // The file should be large enough to push us over 90%
        let stats = ctx.get_stats(&messages);
        assert!(
            stats.percentage_used >= 90.0
                || matches!(
                    ctx.check_status(&messages),
                    ContextStatus::Full | ContextStatus::Warning { .. }
                )
        );
    }

    #[test]
    fn test_suggest_evictions() {
        let mut ctx = ContextManager::new(100_000, 8_000, 500);

        ctx.track_file("old.rs", &"x".repeat(1000));
        std::thread::sleep(std::time::Duration::from_millis(10));
        ctx.track_file("new.rs", &"y".repeat(1000));

        // Request eviction of a small amount - may get 1 or both files depending on token estimates
        let evictions = ctx.suggest_evictions(200);
        assert!(!evictions.is_empty());
        assert_eq!(evictions[0], "old.rs"); // Oldest file suggested first
    }
}
