//! Conversation persistence using SQLite
//!
//! Stores conversations, messages, and tool executions for later retrieval.

#![allow(dead_code)] // Some features not yet fully integrated

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::api::ContentBlock;

/// Database manager for conversation persistence
pub struct ConversationDb {
    conn: Connection,
}

/// Metadata for a conversation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationMeta {
    pub id: String,
    pub title: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub working_dir: Option<String>,
    pub message_count: usize,
}

/// A stored message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: Vec<ContentBlock>,
    pub created_at: DateTime<Utc>,
    pub token_count: Option<i32>,
}

/// A stored tool execution record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredToolExecution {
    pub id: String,
    pub message_id: String,
    pub tool_name: String,
    pub input: serde_json::Value,
    pub output: String,
    pub is_error: bool,
    pub duration_ms: Option<i64>,
    pub created_at: DateTime<Utc>,
}

impl ConversationDb {
    /// Open or create a database at the given path
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Open an in-memory database (useful for testing)
    #[allow(dead_code)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Initialize the database schema
    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS conversations (
                id TEXT PRIMARY KEY,
                title TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                working_dir TEXT,
                metadata TEXT
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                token_count INTEGER
            );

            CREATE TABLE IF NOT EXISTS tool_executions (
                id TEXT PRIMARY KEY,
                message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                tool_name TEXT NOT NULL,
                input TEXT NOT NULL,
                output TEXT NOT NULL,
                is_error INTEGER NOT NULL,
                duration_ms INTEGER,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id);
            CREATE INDEX IF NOT EXISTS idx_tool_executions_message ON tool_executions(message_id);
            CREATE INDEX IF NOT EXISTS idx_conversations_updated ON conversations(updated_at DESC);
            "#,
        )?;
        Ok(())
    }

    /// Create a new conversation
    pub fn create_conversation(
        &self,
        id: &str,
        title: Option<&str>,
        working_dir: Option<&str>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO conversations (id, title, created_at, updated_at, working_dir) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, title, now, now, working_dir],
        )?;
        Ok(())
    }

    /// Update conversation title
    pub fn update_conversation_title(&self, id: &str, title: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE conversations SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, now, id],
        )?;
        Ok(())
    }

    /// List all conversations, most recent first
    pub fn list_conversations(&self, limit: Option<usize>) -> Result<Vec<ConversationMeta>> {
        let limit = limit.unwrap_or(100);
        let mut stmt = self.conn.prepare(
            r#"
            SELECT c.id, c.title, c.created_at, c.updated_at, c.working_dir,
                   (SELECT COUNT(*) FROM messages WHERE conversation_id = c.id) as message_count
            FROM conversations c
            ORDER BY c.updated_at DESC
            LIMIT ?1
            "#,
        )?;

        let rows = stmt.query_map([limit as i64], |row| {
            Ok(ConversationMeta {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(3)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                working_dir: row.get(4)?,
                message_count: row.get::<_, i64>(5)? as usize,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>()
            .context("Failed to list conversations")
    }

    /// Get a specific conversation
    pub fn get_conversation(&self, id: &str) -> Result<Option<ConversationMeta>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT c.id, c.title, c.created_at, c.updated_at, c.working_dir,
                   (SELECT COUNT(*) FROM messages WHERE conversation_id = c.id) as message_count
            FROM conversations c
            WHERE c.id = ?1
            "#,
        )?;

        let result = stmt.query_row([id], |row| {
            Ok(ConversationMeta {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(3)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                working_dir: row.get(4)?,
                message_count: row.get::<_, i64>(5)? as usize,
            })
        });

        match result {
            Ok(meta) => Ok(Some(meta)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Delete a conversation and all its messages
    pub fn delete_conversation(&self, id: &str) -> Result<bool> {
        let deleted = self
            .conn
            .execute("DELETE FROM conversations WHERE id = ?1", [id])?;
        Ok(deleted > 0)
    }

    /// Add a message to a conversation
    pub fn add_message(
        &self,
        conversation_id: &str,
        message_id: &str,
        role: &str,
        content: &[ContentBlock],
        token_count: Option<i32>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let content_json = serde_json::to_string(content)?;

        self.conn.execute(
            "INSERT INTO messages (id, conversation_id, role, content, created_at, token_count) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![message_id, conversation_id, role, content_json, now, token_count],
        )?;

        // Update conversation updated_at
        self.conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![now, conversation_id],
        )?;

        Ok(())
    }

    /// Get all messages for a conversation
    pub fn get_messages(&self, conversation_id: &str) -> Result<Vec<StoredMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, conversation_id, role, content, created_at, token_count FROM messages WHERE conversation_id = ?1 ORDER BY created_at ASC",
        )?;

        let rows = stmt.query_map([conversation_id], |row| {
            let content_json: String = row.get(3)?;
            let content: Vec<ContentBlock> =
                serde_json::from_str(&content_json).unwrap_or_default();

            Ok(StoredMessage {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                role: row.get(2)?,
                content,
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                token_count: row.get(5)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>()
            .context("Failed to get messages")
    }

    /// Record a tool execution
    #[allow(clippy::too_many_arguments)]
    pub fn record_tool_execution(
        &self,
        execution_id: &str,
        message_id: &str,
        tool_name: &str,
        input: &serde_json::Value,
        output: &str,
        is_error: bool,
        duration_ms: Option<i64>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let input_json = serde_json::to_string(input)?;

        self.conn.execute(
            "INSERT INTO tool_executions (id, message_id, tool_name, input, output, is_error, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![execution_id, message_id, tool_name, input_json, output, is_error as i32, duration_ms, now],
        )?;

        Ok(())
    }

    /// Get tool executions for a message
    pub fn get_tool_executions(&self, message_id: &str) -> Result<Vec<StoredToolExecution>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, message_id, tool_name, input, output, is_error, duration_ms, created_at FROM tool_executions WHERE message_id = ?1 ORDER BY created_at ASC",
        )?;

        let rows = stmt.query_map([message_id], |row| {
            let input_json: String = row.get(3)?;
            let input: serde_json::Value =
                serde_json::from_str(&input_json).unwrap_or(serde_json::Value::Null);

            Ok(StoredToolExecution {
                id: row.get(0)?,
                message_id: row.get(1)?,
                tool_name: row.get(2)?,
                input,
                output: row.get(4)?,
                is_error: row.get::<_, i32>(5)? != 0,
                duration_ms: row.get(6)?,
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(7)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>()
            .context("Failed to get tool executions")
    }

    /// Search conversations by title
    pub fn search_conversations(&self, query: &str) -> Result<Vec<ConversationMeta>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT c.id, c.title, c.created_at, c.updated_at, c.working_dir,
                   (SELECT COUNT(*) FROM messages WHERE conversation_id = c.id) as message_count
            FROM conversations c
            WHERE c.title LIKE ?1
            ORDER BY c.updated_at DESC
            LIMIT 50
            "#,
        )?;

        let pattern = format!("%{query}%");
        let rows = stmt.query_map([pattern], |row| {
            Ok(ConversationMeta {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(3)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                working_dir: row.get(4)?,
                message_count: row.get::<_, i64>(5)? as usize,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>()
            .context("Failed to search conversations")
    }

    /// Export a conversation as JSON
    pub fn export_conversation_json(&self, conversation_id: &str) -> Result<String> {
        let conversation = self
            .get_conversation(conversation_id)?
            .context("Conversation not found")?;
        let messages = self.get_messages(conversation_id)?;

        #[derive(Serialize)]
        struct ExportedConversation {
            meta: ConversationMeta,
            messages: Vec<StoredMessage>,
        }

        let export = ExportedConversation {
            meta: conversation,
            messages,
        };

        serde_json::to_string_pretty(&export).context("Failed to serialize conversation")
    }

    /// Export a conversation as Markdown
    pub fn export_conversation_markdown(&self, conversation_id: &str) -> Result<String> {
        let conversation = self
            .get_conversation(conversation_id)?
            .context("Conversation not found")?;
        let messages = self.get_messages(conversation_id)?;

        let mut md = String::new();

        // Header
        md.push_str(&format!(
            "# {}\n\n",
            conversation
                .title
                .as_deref()
                .unwrap_or("Untitled Conversation")
        ));
        md.push_str(&format!(
            "*Created: {}*\n\n",
            conversation.created_at.format("%Y-%m-%d %H:%M:%S UTC")
        ));
        md.push_str("---\n\n");

        // Messages
        for msg in messages {
            let role_display = match msg.role.as_str() {
                "user" => "**User**",
                "assistant" => "**Assistant**",
                _ => &msg.role,
            };
            md.push_str(&format!("## {role_display}\n\n"));

            for block in &msg.content {
                match block {
                    ContentBlock::Text { text } => {
                        md.push_str(text);
                        md.push_str("\n\n");
                    }
                    ContentBlock::ToolUse { name, input, .. } => {
                        md.push_str(&format!("**Tool: {name}**\n"));
                        md.push_str("```json\n");
                        md.push_str(
                            &serde_json::to_string_pretty(input).unwrap_or_else(|_| "{}".into()),
                        );
                        md.push_str("\n```\n\n");
                    }
                    ContentBlock::ToolResult(result) => {
                        md.push_str("**Result:**\n");
                        md.push_str("```\n");
                        md.push_str(&result.content);
                        md.push_str("\n```\n\n");
                    }
                }
            }

            md.push_str("---\n\n");
        }

        Ok(md)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_and_list_conversations() {
        let db = ConversationDb::open_in_memory().unwrap();

        db.create_conversation("conv1", Some("Test Conversation"), Some("/home/user"))
            .unwrap();
        db.create_conversation("conv2", Some("Another Conversation"), None)
            .unwrap();

        let conversations = db.list_conversations(None).unwrap();
        assert_eq!(conversations.len(), 2);
        assert_eq!(conversations[0].title, Some("Another Conversation".into()));
    }

    #[test]
    fn test_add_and_get_messages() {
        let db = ConversationDb::open_in_memory().unwrap();

        db.create_conversation("conv1", Some("Test"), None).unwrap();

        let content = vec![ContentBlock::Text {
            text: "Hello!".into(),
        }];
        db.add_message("conv1", "msg1", "user", &content, Some(10))
            .unwrap();

        let messages = db.get_messages("conv1").unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].role, "user");
    }

    #[test]
    fn test_delete_conversation() {
        let db = ConversationDb::open_in_memory().unwrap();

        db.create_conversation("conv1", Some("Test"), None).unwrap();
        assert!(db.get_conversation("conv1").unwrap().is_some());

        db.delete_conversation("conv1").unwrap();
        assert!(db.get_conversation("conv1").unwrap().is_none());
    }

    #[test]
    fn test_search_conversations() {
        let db = ConversationDb::open_in_memory().unwrap();

        db.create_conversation("conv1", Some("Kubernetes Debugging"), None)
            .unwrap();
        db.create_conversation("conv2", Some("Terraform Setup"), None)
            .unwrap();
        db.create_conversation("conv3", Some("Docker Build"), None)
            .unwrap();

        let results = db.search_conversations("Terra").unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, Some("Terraform Setup".into()));
    }
}
