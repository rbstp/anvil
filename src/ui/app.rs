use std::io;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};
use ratatui::Terminal;
use tokio::sync::mpsc;
use tui_textarea::{Input, TextArea};

use super::render::{self, MessageBlock, Theme};
use crate::agent::{
    Agent, AgentEvent, Command, CommandPalette, ContextStatus, ExportFormat, ProjectDetector,
};

enum AppState {
    Idle,
    Processing,
    WaitingConfirmation {
        tool_id: String,
        tool_name: String,
        tool_input: serde_json::Value,
    },
}

struct App<'a> {
    agent: Agent,
    messages: Vec<MessageBlock>,
    input: TextArea<'a>,
    scroll: usize,
    total_lines: usize,
    state: AppState,
    input_tokens: u32,
    output_tokens: u32,
    current_streaming_text: String,
}

impl<'a> App<'a> {
    fn new(agent: Agent) -> Self {
        let mut input = TextArea::default();
        input.set_block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(" Message "),
        );
        input.set_cursor_line_style(Style::default());

        Self {
            agent,
            messages: vec![MessageBlock::System(
                "Welcome to Anvil. Type your message and press Enter to send.".to_string(),
            )],
            input,
            scroll: 0,
            total_lines: 0,
            state: AppState::Idle,
            input_tokens: 0,
            output_tokens: 0,
            current_streaming_text: String::new(),
        }
    }

    fn scroll_down(&mut self, amount: usize) {
        self.scroll = self
            .scroll
            .saturating_add(amount)
            .min(self.total_lines.saturating_sub(10));
    }

    fn scroll_up(&mut self, amount: usize) {
        self.scroll = self.scroll.saturating_sub(amount);
    }

    fn scroll_to_bottom(&mut self) {
        self.scroll = self.total_lines.saturating_sub(10);
    }
}

pub async fn run_tui(agent: Agent, initial_prompt: Option<String>) -> Result<()> {
    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(agent);

    // Channel for agent events
    let (event_tx, mut event_rx) = mpsc::channel::<AgentEvent>(100);

    // Handle initial prompt if provided
    if let Some(prompt) = initial_prompt {
        app.messages.push(MessageBlock::User(prompt.clone()));
        app.state = AppState::Processing;

        // Start the agent
        app.agent.run_streaming(&prompt, event_tx.clone()).await?;
    }

    let result = run_app(&mut terminal, &mut app, event_tx, &mut event_rx).await;

    // Restore terminal
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App<'_>,
    event_tx: mpsc::Sender<AgentEvent>,
    event_rx: &mut mpsc::Receiver<AgentEvent>,
) -> Result<()> {
    let theme = Theme::default();

    loop {
        // Draw UI
        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(1),    // Messages
                    Constraint::Length(1), // Status bar
                    Constraint::Length(3), // Input
                ])
                .split(f.area());

            // Render messages
            let mut all_lines: Vec<Line> = Vec::new();
            for msg in &app.messages {
                all_lines.extend(msg.to_lines(&theme, chunks[0].width - 2));
            }

            // Add streaming text if any
            if !app.current_streaming_text.is_empty() {
                all_lines.push(Line::from(Span::styled(
                    "Anvil",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(ratatui::style::Modifier::BOLD),
                )));
                for line in app.current_streaming_text.lines() {
                    all_lines.push(Line::from(line.to_string()));
                }
                // Add cursor
                all_lines.push(Line::from(Span::styled(
                    "▌",
                    Style::default().fg(theme.accent),
                )));
            }

            app.total_lines = all_lines.len();

            let messages_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.border))
                .title(" Anvil ");

            let inner_height = chunks[0].height.saturating_sub(2) as usize;
            let visible_lines: Vec<Line> = all_lines
                .into_iter()
                .skip(app.scroll)
                .take(inner_height)
                .collect();

            let messages = Paragraph::new(visible_lines)
                .block(messages_block)
                .wrap(Wrap { trim: false });

            f.render_widget(messages, chunks[0]);

            // Scrollbar
            if app.total_lines > inner_height {
                let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight);
                let mut scrollbar_state = ScrollbarState::new(app.total_lines).position(app.scroll);
                f.render_stateful_widget(scrollbar, chunks[0], &mut scrollbar_state);
            }

            // Status bar
            render::render_status_bar(
                f,
                chunks[1],
                app.agent.message_count(),
                app.input_tokens,
                app.output_tokens,
                matches!(app.state, AppState::Processing),
            );

            // Input area
            f.render_widget(&app.input, chunks[2]);

            // Confirmation dialog overlay
            if let AppState::WaitingConfirmation {
                tool_name,
                tool_input,
                ..
            } = &app.state
            {
                let input_str = serde_json::to_string_pretty(tool_input).unwrap_or_default();
                render::render_confirmation_dialog(f, f.area(), tool_name, &input_str);
            }
        })?;

        // Handle events with timeout for non-blocking
        let timeout = Duration::from_millis(50);

        tokio::select! {
            // Terminal events
            _ = tokio::time::sleep(timeout) => {
                if event::poll(Duration::from_millis(0))? {
                    if let Event::Key(key) = event::read()? {
                        match &app.state {
                            AppState::WaitingConfirmation { tool_id, tool_name, tool_input } => {
                                match key.code {
                                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                                        let tool_id = tool_id.clone();
                                        let tool_name = tool_name.clone();
                                        let tool_input = tool_input.clone();
                                        app.state = AppState::Processing;
                                        app.agent.continue_with_confirmation(
                                            true,
                                            &tool_id,
                                            &tool_name,
                                            tool_input,
                                            event_tx.clone(),
                                        ).await?;
                                    }
                                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                                        let tool_id = tool_id.clone();
                                        let tool_name = tool_name.clone();
                                        let tool_input = tool_input.clone();
                                        app.state = AppState::Processing;
                                        app.agent.continue_with_confirmation(
                                            false,
                                            &tool_id,
                                            &tool_name,
                                            tool_input,
                                            event_tx.clone(),
                                        ).await?;
                                    }
                                    _ => {}
                                }
                            }
                            AppState::Idle => {
                                match key.code {
                                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                        return Ok(());
                                    }
                                    KeyCode::Enter if !app.input.lines()[0].is_empty() => {
                                        let prompt: String = app.input.lines().join("\n");
                                        app.input = TextArea::default();
                                        app.input.set_block(
                                            Block::default()
                                                .borders(Borders::ALL)
                                                .border_style(Style::default().fg(Color::DarkGray))
                                                .title(" Message "),
                                        );

                                        // Parse and handle commands
                                        match CommandPalette::parse(&prompt) {
                                            Ok(Command::Help) => {
                                                app.messages.push(MessageBlock::System(
                                                    CommandPalette::help().to_string()
                                                ));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Clear) => {
                                                app.messages.clear();
                                                app.agent.clear_history();
                                                app.messages.push(MessageBlock::System("Conversation cleared.".to_string()));
                                                continue;
                                            }
                                            Ok(Command::Quit) => {
                                                return Ok(());
                                            }
                                            Ok(Command::Context) => {
                                                let stats = app.agent.context_stats();
                                                let status = app.agent.context_status();
                                                let status_msg = match status {
                                                    ContextStatus::Ok => "OK",
                                                    ContextStatus::Warning { .. } => "WARNING",
                                                    ContextStatus::Full => "FULL",
                                                };
                                                app.messages.push(MessageBlock::System(format!(
                                                    "Context Status: {}\n\
                                                    Tokens used: {} ({:.1}%)\n\
                                                    Available: {}\n\
                                                    Messages tokens: {}\n\
                                                    Files tokens: {}",
                                                    status_msg,
                                                    stats.estimated_total,
                                                    stats.percentage_used,
                                                    stats.available,
                                                    stats.messages_tokens,
                                                    stats.files_tokens
                                                )));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Undo { count }) => {
                                                let results = app.agent.undo_operations(count).await?;
                                                if results.is_empty() {
                                                    app.messages.push(MessageBlock::System(
                                                        "Nothing to undo.".to_string()
                                                    ));
                                                } else {
                                                    app.messages.push(MessageBlock::System(
                                                        results.join("\n")
                                                    ));
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Operations) => {
                                                let ops = app.agent.operations();
                                                let summary = ops.lock().await.summary(10);
                                                app.messages.push(MessageBlock::System(summary));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Project) => {
                                                if let Some(info) = app.agent.project_info() {
                                                    app.messages.push(MessageBlock::System(
                                                        ProjectDetector::format_project_info(info)
                                                    ));
                                                } else {
                                                    app.messages.push(MessageBlock::System(
                                                        "No project detected. Run in a project directory.".to_string()
                                                    ));
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::History) => {
                                                match app.agent.list_conversations() {
                                                    Ok(convs) if convs.is_empty() => {
                                                        app.messages.push(MessageBlock::System(
                                                            "No saved conversations.".to_string()
                                                        ));
                                                    }
                                                    Ok(convs) => {
                                                        let list = convs.iter()
                                                            .map(|c| format!(
                                                                "- {} ({})",
                                                                c.title.as_deref().unwrap_or(&c.id),
                                                                c.created_at
                                                            ))
                                                            .collect::<Vec<_>>()
                                                            .join("\n");
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Saved Conversations:\n{list}")
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Error: {e}")
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Save { name }) => {
                                                match app.agent.save_conversation(name.as_deref()) {
                                                    Ok(id) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Conversation saved: {id}")
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Error saving: {e}")
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Load { name }) => {
                                                match app.agent.load_conversation(&name) {
                                                    Ok(()) => {
                                                        app.messages.clear();
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Loaded conversation: {name}")
                                                        ));
                                                        // TODO: Replay messages into UI
                                                    }
                                                    Err(e) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Error loading: {e}")
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Delete { name }) => {
                                                match app.agent.delete_conversation(&name) {
                                                    Ok(()) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Deleted conversation: {name}")
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Error deleting: {e}")
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Cd { path }) => {
                                                match std::env::set_current_dir(&path) {
                                                    Ok(()) => {
                                                        // Re-detect project
                                                        app.agent.detect_project(&path).await;
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Changed directory to: {}", path.display())
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Error: {e}")
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Env { key, value }) => {
                                                std::env::set_var(&key, &value);
                                                app.messages.push(MessageBlock::System(
                                                    format!("Set {key}={value}")
                                                ));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Export { format }) => {
                                                // Export current conversation
                                                if app.agent.conversation_db().is_some() {
                                                    let output = match format {
                                                        ExportFormat::Json => {
                                                            serde_json::to_string_pretty(&app.messages)
                                                                .unwrap_or_else(|e| format!("Error: {e}"))
                                                        }
                                                        ExportFormat::Markdown => {
                                                            app.messages.iter()
                                                                .map(|m| m.to_export_string())
                                                                .collect::<Vec<_>>()
                                                                .join("\n\n---\n\n")
                                                        }
                                                    };
                                                    app.messages.push(MessageBlock::System(
                                                        format!("Exported ({format}):\n{output}")
                                                    ));
                                                } else {
                                                    // Simple export without DB
                                                    let output = app.messages.iter()
                                                        .map(|m| m.to_export_string())
                                                        .collect::<Vec<_>>()
                                                        .join("\n\n---\n\n");
                                                    app.messages.push(MessageBlock::System(
                                                        format!("Exported:\n{output}")
                                                    ));
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Model { name: _ }) | Ok(Command::Config) | Ok(Command::Compact) => {
                                                app.messages.push(MessageBlock::System(
                                                    "Command not yet implemented.".to_string()
                                                ));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Message(msg)) => {
                                                // Regular message - send to agent
                                                app.messages.push(MessageBlock::User(msg.clone()));
                                                app.state = AppState::Processing;
                                                app.current_streaming_text.clear();
                                                app.scroll_to_bottom();

                                                app.agent.run_streaming(&msg, event_tx.clone()).await?;
                                            }
                                            Err(e) => {
                                                app.messages.push(MessageBlock::System(
                                                    format!("Error: {e}")
                                                ));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                        }
                                    }
                                    KeyCode::PageUp => app.scroll_up(10),
                                    KeyCode::PageDown => app.scroll_down(10),
                                    KeyCode::Up if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                        app.scroll_up(1);
                                    }
                                    KeyCode::Down if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                        app.scroll_down(1);
                                    }
                                    _ => {
                                        app.input.input(Input::from(key));
                                    }
                                }
                            }
                            AppState::Processing => {
                                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }

            // Agent events
            Some(agent_event) = event_rx.recv() => {
                match agent_event {
                    AgentEvent::Text(text) => {
                        app.current_streaming_text.push_str(&text);
                        app.scroll_to_bottom();
                    }
                    AgentEvent::ToolStart { name, input } => {
                        // Finalize streaming text
                        if !app.current_streaming_text.is_empty() {
                            app.messages.push(MessageBlock::Assistant(
                                std::mem::take(&mut app.current_streaming_text)
                            ));
                        }
                        app.messages.push(MessageBlock::ToolCall { name, input });
                        app.scroll_to_bottom();
                    }
                    AgentEvent::ToolResult { name, output, is_error } => {
                        app.messages.push(MessageBlock::ToolResult { name, output, is_error });
                        app.scroll_to_bottom();
                    }
                    AgentEvent::ConfirmationNeeded { tool_name, input } => {
                        let tool_input: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
                        // Find the tool_id from the last tool call
                        // This is a simplification - in production you'd track this properly
                        app.state = AppState::WaitingConfirmation {
                            tool_id: uuid::Uuid::new_v4().to_string(),
                            tool_name,
                            tool_input,
                        };
                    }
                    AgentEvent::TurnComplete => {
                        if !app.current_streaming_text.is_empty() {
                            app.messages.push(MessageBlock::Assistant(
                                std::mem::take(&mut app.current_streaming_text)
                            ));
                        }
                        app.state = AppState::Idle;
                        app.scroll_to_bottom();
                    }
                    AgentEvent::Error(e) => {
                        app.messages.push(MessageBlock::System(format!("Error: {e}")));
                        app.state = AppState::Idle;
                    }
                    AgentEvent::Usage { input_tokens, output_tokens } => {
                        app.input_tokens = input_tokens;
                        app.output_tokens = output_tokens;
                    }
                }
            }
        }
    }
}
