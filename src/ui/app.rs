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
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};
use ratatui::Terminal;
use tokio::sync::mpsc;
use tui_textarea::{Input, TextArea};

use super::input_history::InputHistory;
use super::render::{self, MessageBlock};
use super::themes::{SimpleTheme, Theme};
use crate::agent::{
    Agent, AgentEvent, Command, CommandPalette, ContextStatus, ExportFormat, HammerAction, PlanAction,
    Priority, ProjectDetector, TaskAction,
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
    input_history: InputHistory,
    scroll: usize,
    total_lines: usize,
    state: AppState,
    input_tokens: u32,
    output_tokens: u32,
    current_streaming_text: String,
    theme: Theme,
}

impl<'a> App<'a> {
    fn new(agent: Agent) -> Self {
        let theme = Theme::default();
        let mut input = TextArea::default();
        input.set_block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.colors.border))
                .title(" Message "),
        );
        input.set_cursor_line_style(Style::default());

        // Initialize input history with persistence
        let input_history = InputHistory::default_path()
            .map(InputHistory::with_file)
            .unwrap_or_default();

        Self {
            agent,
            messages: vec![MessageBlock::System(
                "Welcome to Anvil. Type your message and press Enter to send.".to_string(),
            )],
            input,
            input_history,
            scroll: 0,
            total_lines: 0,
            state: AppState::Idle,
            input_tokens: 0,
            output_tokens: 0,
            current_streaming_text: String::new(),
            theme,
        }
    }

    fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        // Update input box style with new theme
        self.input.set_block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(self.theme.colors.border))
                .title(" Message "),
        );
    }

    fn simple_theme(&self) -> SimpleTheme {
        SimpleTheme::from(&self.theme)
    }

    fn update_input_block(&mut self) {
        let is_multiline = self.input.lines().len() > 1;
        let title = if is_multiline {
            " Message (Shift+Enter: newline, Enter: send) "
        } else {
            " Message "
        };
        self.input.set_block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(self.theme.colors.border))
                .title(title),
        );
    }

    fn get_input_text(&self) -> String {
        self.input.lines().join("\n")
    }

    fn set_input_text(&mut self, text: &str) {
        // Clear current input
        self.input.select_all();
        self.input.delete_char();
        // Insert new text
        self.input.insert_str(text);
    }

    fn history_up(&mut self) {
        let current = self.get_input_text();
        if let Some(entry) = self.input_history.up(&current) {
            self.set_input_text(&entry);
        }
    }

    fn history_down(&mut self) {
        if let Some(entry) = self.input_history.down() {
            self.set_input_text(&entry);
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
    loop {
        // Get simple theme for rendering
        let theme = app.simple_theme();

        // Update input block with multi-line indicator
        app.update_input_block();

        // Calculate dynamic input height (min 3, max 10 lines)
        let input_lines = app.input.lines().len().max(1);
        let input_height = (input_lines as u16 + 2).clamp(3, 10); // +2 for borders

        // Draw UI
        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(1),           // Messages
                    Constraint::Length(1),        // Status bar
                    Constraint::Length(input_height), // Input (dynamic)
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
                            let model_name = app.agent.current_model().map(|m| m.short_display());
                            render::render_status_bar(
                                f,
                                chunks[1],
                                app.agent.message_count(),
                                app.input_tokens,
                                app.output_tokens,
                                matches!(app.state, AppState::Processing),
                                model_name.as_deref(),
                                &theme,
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
                render::render_confirmation_dialog(f, f.area(), tool_name, &input_str, &theme);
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
                                    KeyCode::Up if !key.modifiers.contains(KeyModifiers::CONTROL) && app.input.lines().len() <= 1 => {
                                        // History navigation (only for single-line input)
                                        app.history_up();
                                    }
                                    KeyCode::Down if !key.modifiers.contains(KeyModifiers::CONTROL) && app.input.lines().len() <= 1 => {
                                        // History navigation (only for single-line input)
                                        app.history_down();
                                    }
                                    KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                                        // Shift+Enter inserts a newline
                                        app.input.insert_newline();
                                    }
                                    KeyCode::Enter if !app.input.lines().iter().all(|l| l.is_empty()) => {
                                        let prompt: String = app.input.lines().join("\n");

                                        // Add to input history
                                        app.input_history.add(prompt.clone());
                                        app.input_history.reset_navigation();

                                        app.input = TextArea::default();
                                        app.input.set_block(
                                            Block::default()
                                                .borders(Borders::ALL)
                                                .border_style(Style::default().fg(app.theme.colors.border))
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
                                            Ok(Command::Model { name }) => {
                                                match name {
                                                    Some(model_query) => {
                                                        match app.agent.switch_model(&model_query) {
                                                            Ok(model) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Switched to model: {} ({})", model.name, model.id)
                                                                ));
                                                            }
                                                            Err(e) => {
                                                                let help = app.agent.model_help();
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Error: {e}\n\n{help}")
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    None => {
                                                        // Show current model and available models
                                                        let help = app.agent.model_help();
                                                        app.messages.push(MessageBlock::System(help));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Instructions { reload }) => {
                                                if reload {
                                                    // Reload instructions from project
                                                    app.agent.reload_instructions().await;
                                                    if let Some(inst) = app.agent.project_instructions() {
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Reloaded instructions:\n\n{}", inst.summary())
                                                        ));
                                                    } else {
                                                        app.messages.push(MessageBlock::System(
                                                            "No instruction file found (CLAUDE.md or AGENT.md).".to_string()
                                                        ));
                                                    }
                                                } else {
                                                    // Show current instructions
                                                    if let Some(inst) = app.agent.project_instructions() {
                                                        app.messages.push(MessageBlock::System(inst.summary()));
                                                    } else {
                                                        app.messages.push(MessageBlock::System(
                                                            "No project instructions loaded.\n\n\
                                                            Create a CLAUDE.md or AGENT.md file in your project root \
                                                            to customize Anvil's behavior for this project.\n\n\
                                                            Supported files: CLAUDE.md, AGENT.md, .claude/instructions.md, .agent/instructions.md".to_string()
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Config) => {
                                                app.messages.push(MessageBlock::System(
                                                    "Command not yet implemented.".to_string()
                                                ));
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Compact) => {
                                                // Keep last 4 message pairs (8 messages) by default
                                                let keep_recent = 8;
                                                let result = app.agent.compact_history(keep_recent);
                                                
                                                if result.summary.is_some() {
                                                    let saved = result.tokens_before.saturating_sub(result.tokens_after);
                                                    app.messages.push(MessageBlock::System(format!(
                                                        "Compacted conversation history:\n\
                                                        - Messages: {} -> {}\n\
                                                        - Tokens: ~{} -> ~{} (saved ~{})\n\n\
                                                        Recent {} messages preserved. Older messages summarized.",
                                                        result.messages_before,
                                                        result.messages_after,
                                                        result.tokens_before,
                                                        result.tokens_after,
                                                        saved,
                                                        keep_recent
                                                    )));
                                                } else {
                                                    app.messages.push(MessageBlock::System(
                                                        "Nothing to compact. Conversation is already small enough.".to_string()
                                                    ));
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Plan { action }) => {
                                                match action {
                                                    PlanAction::Enable => {
                                                        app.agent.enable_plan_mode();
                                                        app.messages.push(MessageBlock::System(
                                                            "📋 Plan mode enabled.\n\n\
                                                            Your next message will generate a plan instead of executing directly.\n\
                                                            After reviewing the plan, use /execute to run it or /plan cancel to discard.".to_string()
                                                        ));
                                                    }
                                                    PlanAction::Show => {
                                                        if let Some(plan) = app.agent.current_plan() {
                                                            app.messages.push(MessageBlock::System(plan.format()));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                "No plan currently active.\n\
                                                                Use /plan to enable plan mode.".to_string()
                                                            ));
                                                        }
                                                    }
                                                    PlanAction::Cancel => {
                                                        if app.agent.is_plan_mode() {
                                                            app.agent.cancel_plan_mode();
                                                            app.messages.push(MessageBlock::System(
                                                                "Plan mode cancelled.".to_string()
                                                            ));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                "No plan currently active.".to_string()
                                                            ));
                                                        }
                                                    }
                                                    PlanAction::Help => {
                                                        app.messages.push(MessageBlock::System(
                                                            "📋 Plan Mode Help\n\n\
                                                            Plan mode lets you review changes before they're made.\n\n\
                                                            Commands:\n\
                                                            /plan          - Enable plan mode for next request\n\
                                                            /plan show     - Show current plan\n\
                                                            /plan cancel   - Cancel current plan\n\
                                                            /execute       - Execute approved plan\n\n\
                                                            Workflow:\n\
                                                            1. /plan\n\
                                                            2. Type your request\n\
                                                            3. Review the generated plan\n\
                                                            4. /execute to run, or /plan cancel to discard".to_string()
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Execute) => {
                                                // TODO: Execute the pending plan
                                                if app.agent.current_plan().is_some() {
                                                    app.messages.push(MessageBlock::System(
                                                        "Plan execution is not yet fully implemented.\n\
                                                        The plan system is available for review purposes.".to_string()
                                                    ));
                                                } else {
                                                    app.messages.push(MessageBlock::System(
                                                        "No plan to execute.\n\
                                                        Use /plan to enable plan mode first.".to_string()
                                                    ));
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Hammer { action }) => {
                                                match action {
                                                    HammerAction::List => {
                                                        let summary = app.agent.hammers().format_summary();
                                                        app.messages.push(MessageBlock::System(summary));
                                                    }
                                                    HammerAction::New { name, task, task_id } => {
                                                        // If task_id provided, verify the task exists
                                                        let valid_task = if let Some(ref tid) = task_id {
                                                            if app.agent.tasks().get(tid).is_some() {
                                                                true
                                                            } else {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Task '{tid}' not found. Creating hammer without task link.")
                                                                ));
                                                                false
                                                            }
                                                        } else {
                                                            false
                                                        };
                                                        
                                                        let linked_task_id = if valid_task { task_id.clone() } else { None };
                                                        
                                                        match app.agent.hammers_mut().create_with_task_link(&name, &task, linked_task_id.clone()) {
                                                            Ok(hammer) => {
                                                                // Clone values we need for the message
                                                                let hammer_name = hammer.name.clone();
                                                                let hammer_task = hammer.task.clone();
                                                                
                                                                // If linked to a task, also update the task
                                                                if let Some(ref tid) = linked_task_id {
                                                                    if let Some(task_obj) = app.agent.tasks_mut().get_mut(tid) {
                                                                        task_obj.assign(&name);
                                                                    }
                                                                    let _ = app.agent.save_tasks();
                                                                }
                                                                
                                                                let link_msg = if linked_task_id.is_some() {
                                                                    "\nLinked to task - task status updated to 'in progress'."
                                                                } else {
                                                                    ""
                                                                };
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Created hammer '{hammer_name}' for task: {hammer_task}\n\n\
                                                                    Note: Hammer execution is not yet implemented.\n\
                                                                    The hammer system is currently available for planning purposes.{link_msg}")
                                                                ));
                                                            }
                                                            Err(e) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Error creating hammer: {e}")
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    HammerAction::View { name } => {
                                                        if let Some(hammer) = app.agent.hammers().get(&name) {
                                                            app.messages.push(MessageBlock::System(hammer.format()));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Hammer '{name}' not found.\n\
                                                                Use /hammer to list all hammers.")
                                                            ));
                                                        }
                                                    }
                                                    HammerAction::Approve { name } => {
                                                        match app.agent.hammers_mut().approve(&name) {
                                                            Ok(()) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Approved hammer '{name}'")
                                                                ));
                                                            }
                                                            Err(e) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Error: {e}")
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    HammerAction::Cancel { name } => {
                                                        match app.agent.hammers_mut().cancel(&name) {
                                                            Ok(()) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Cancelled hammer '{name}'")
                                                                ));
                                                            }
                                                            Err(e) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Error: {e}")
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    HammerAction::Pause { name } => {
                                                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                                                            hammer.pause();
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Paused hammer '{name}'")
                                                            ));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Hammer '{name}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    HammerAction::Resume { name } => {
                                                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                                                            hammer.resume();
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Resumed hammer '{name}'")
                                                            ));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Hammer '{name}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    HammerAction::Remove { name } => {
                                                        match app.agent.hammers_mut().remove(&name) {
                                                            Ok(()) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Removed hammer '{name}'")
                                                                ));
                                                            }
                                                            Err(e) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Error: {e}")
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    HammerAction::Link { name, task_id } => {
                                                        // Verify task exists
                                                        let task_exists = app.agent.tasks().get(&task_id).is_some();
                                                        if !task_exists {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{task_id}' not found.")
                                                            ));
                                                        } else {
                                                            // Link hammer to task
                                                            match app.agent.hammers_mut().link_to_task(&name, &task_id) {
                                                                Ok(()) => {
                                                                    // Also update the task to show it's assigned
                                                                    if let Some(task) = app.agent.tasks_mut().get_mut(&task_id) {
                                                                        task.assign(&name);
                                                                    }
                                                                    let _ = app.agent.save_tasks();
                                                                    app.messages.push(MessageBlock::System(
                                                                        format!("Linked hammer '{name}' to task '{task_id}'")
                                                                    ));
                                                                }
                                                                Err(e) => {
                                                                    app.messages.push(MessageBlock::System(
                                                                        format!("Error: {e}")
                                                                    ));
                                                                }
                                                            }
                                                        }
                                                    }
                                                    HammerAction::Help => {
                                                        app.messages.push(MessageBlock::System(
                                                            "Hammers (Subagents) Help\n\n\
                                                            Hammers are named subagents that can work on tasks independently.\n\n\
                                                            Commands:\n\
                                                            /hammer                   - List all hammers\n\
                                                            /hammer new <n> <task>    - Create new hammer\n\
                                                            /hammer new <n> --task <id> <task> - Create linked hammer\n\
                                                            /hammer <name>            - View hammer output\n\
                                                            /hammer approve <name>    - Approve pending action\n\
                                                            /hammer cancel <name>     - Cancel hammer\n\
                                                            /hammer pause <name>      - Pause hammer\n\
                                                            /hammer resume <name>     - Resume hammer\n\
                                                            /hammer link <n> <task>   - Link hammer to task\n\
                                                            /hammer remove <name>     - Remove completed hammer\n\n\
                                                            Examples:\n\
                                                            /hammer new fixer \"Fix all test failures\"\n\
                                                            /hammer new fixer --task abc123 \"Fix the bug\"\n\
                                                            /hammer link fixer abc123\n\
                                                            /hammer fixer".to_string()
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Task { action }) => {
                                                match action {
                                                    TaskAction::List => {
                                                        let summary = app.agent.tasks().format_summary();
                                                        app.messages.push(MessageBlock::System(summary));
                                                    }
                                                    TaskAction::Add { title, priority } => {
                                                        let parsed_priority = priority.and_then(|s| Priority::from_str(&s));
                                                        let task = app.agent.tasks_mut().add(&title);
                                                        let task_id = task.id.clone();
                                                        if let Some(p) = parsed_priority {
                                                            if let Some(t) = app.agent.tasks_mut().get_mut(&task_id) {
                                                                t.priority = p;
                                                            }
                                                        }
                                                        let _ = app.agent.save_tasks();
                                                        if let Some(task) = app.agent.tasks().get(&task_id) {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Created task: {}", task.format_short())
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::View { id } => {
                                                        if let Some(task) = app.agent.tasks().get(&id) {
                                                            app.messages.push(MessageBlock::System(task.format_detailed()));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{id}' not found.\n\
                                                                Use /tasks to list all tasks.")
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::Done { id } => {
                                                        if let Some(task) = app.agent.tasks_mut().get_mut(&id) {
                                                            task.complete();
                                                            let msg = format!("Completed: {}", task.format_short());
                                                            let _ = app.agent.save_tasks();
                                                            app.messages.push(MessageBlock::System(msg));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{id}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::Start { id } => {
                                                        if let Some(task) = app.agent.tasks_mut().get_mut(&id) {
                                                            task.start();
                                                            let msg = format!("Started: {}", task.format_short());
                                                            let _ = app.agent.save_tasks();
                                                            app.messages.push(MessageBlock::System(msg));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{id}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::Block { id, reason } => {
                                                        if let Some(task) = app.agent.tasks_mut().get_mut(&id) {
                                                            task.block(&reason);
                                                            let msg = format!("Blocked: {}", task.format_short());
                                                            let _ = app.agent.save_tasks();
                                                            app.messages.push(MessageBlock::System(msg));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{id}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::Assign { id, hammer } => {
                                                        if let Some(task) = app.agent.tasks_mut().get_mut(&id) {
                                                            task.assign(&hammer);
                                                            let msg = format!("Assigned to {hammer}: {}", task.format_short());
                                                            let _ = app.agent.save_tasks();
                                                            app.messages.push(MessageBlock::System(msg));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{id}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::Delete { id } => {
                                                        if let Some(task) = app.agent.tasks_mut().remove(&id) {
                                                            let _ = app.agent.save_tasks();
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Deleted task: {}", task.title)
                                                            ));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Task '{id}' not found.")
                                                            ));
                                                        }
                                                    }
                                                    TaskAction::Help => {
                                                        app.messages.push(MessageBlock::System(
                                                            "Task List Help\n\n\
                                                            Persistent task management for tracking work.\n\n\
                                                            Commands:\n\
                                                            /tasks, /todo             - List all tasks\n\
                                                            /task add <title>         - Add a new task\n\
                                                            /task add <title> -p high - Add with priority\n\
                                                            /task <id>                - View task details\n\
                                                            /task done <id>           - Mark task as done\n\
                                                            /task start <id>          - Start working on task\n\
                                                            /task block <id> <reason> - Block task\n\
                                                            /task assign <id> <ham>   - Assign to hammer\n\
                                                            /task delete <id>         - Delete task\n\n\
                                                            Priorities: low, medium, high, critical\n\n\
                                                            Examples:\n\
                                                            /task add \"Fix login bug\" --priority high\n\
                                                            /task abc123 done\n\
                                                            /task assign abc123 fixer".to_string()
                                                        ));
                                                    }
                                                }
                                                app.scroll_to_bottom();
                                                continue;
                                            }
                                            Ok(Command::Theme { name }) => {
                                                match name {
                                                    Some(theme_name) => {
                                                        if let Some(new_theme) = Theme::by_name(&theme_name) {
                                                            app.set_theme(new_theme);
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Theme changed to: {theme_name}")
                                                            ));
                                                        } else {
                                                            let available = Theme::available_themes().join(", ");
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Unknown theme: {theme_name}\nAvailable: {available}")
                                                            ));
                                                        }
                                                    }
                                                    None => {
                                                        let current = &app.theme.name;
                                                        let available = Theme::available_themes().join(", ");
                                                        app.messages.push(MessageBlock::System(
                                                            format!("Current theme: {current}\nAvailable: {available}")
                                                        ));
                                                    }
                                                }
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
