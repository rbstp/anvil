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
use super::render::{self, HammerEventType, MessageBlock};
use super::themes::{SimpleTheme, Theme};
use crate::agent::{
    Agent, AgentEvent, Command, CommandPalette, ContextStatus, ExportFormat, HammerAction,
    HammerEvent, HammerRunner, PlanAction, Priority, ProjectDetector, TaskAction,
};

enum AppState {
    Idle,
    Processing,
    WaitingConfirmation {
        tool_id: String,
        tool_name: String,
        tool_input: serde_json::Value,
    },
    /// Interactive history search mode (Ctrl+R)
    Searching {
        /// Current search query
        query: String,
        /// Matching results (newest first)
        results: Vec<String>,
        /// Currently selected index in results
        selected: usize,
    },
}

/// Layout mode for the TUI
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LayoutMode {
    /// Normal vertical layout (messages above, input below)
    #[default]
    Normal,
    /// Split view with preview panel on the right
    Split,
}

/// Content to display in the preview panel during split view
#[allow(dead_code)] // Variants will be used as split view is enhanced
#[derive(Debug, Clone, Default)]
enum PreviewContent {
    #[default]
    None,
    /// Show a file with optional highlighting
    File { path: String, content: String, language: Option<String> },
    /// Show hammer output
    Hammer { name: String, output: String },
    /// Show a diff
    Diff { content: String },
    /// Show help information
    Help,
}

/// Autocomplete state for command input
#[derive(Debug, Clone, Default)]
struct AutocompleteState {
    /// Whether autocomplete is active
    active: bool,
    /// Current completions
    completions: Vec<String>,
    /// Currently selected completion index
    selected: usize,
    /// The prefix being completed
    prefix: String,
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
    /// Layout mode (normal or split view)
    layout_mode: LayoutMode,
    /// Content for the preview panel in split view
    preview_content: PreviewContent,
    /// Command autocomplete state
    autocomplete: AutocompleteState,
    /// Background hammer runner (optional - needs API key)
    hammer_runner: Option<HammerRunner>,
    /// Hammer event receiver
    hammer_event_rx: Option<mpsc::Receiver<HammerEvent>>,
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
            layout_mode: LayoutMode::default(),
            preview_content: PreviewContent::default(),
            autocomplete: AutocompleteState::default(),
            hammer_runner: None,
            hammer_event_rx: None,
        }
    }

    /// Initialize the hammer runner with API credentials
    fn init_hammer_runner(&mut self, api_key: &str, model: &str, tools: std::sync::Arc<crate::tools::ToolRegistry>) {
        let (tx, rx) = mpsc::channel::<HammerEvent>(100);
        self.hammer_runner = Some(HammerRunner::new(
            api_key.to_string(),
            model.to_string(),
            tools,
            tx,
        ));
        self.hammer_event_rx = Some(rx);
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

    /// Enter history search mode (Ctrl+R)
    fn enter_search_mode(&mut self) {
        let results = self.input_history.search("").iter().map(|s| s.to_string()).collect();
        self.state = AppState::Searching {
            query: String::new(),
            results,
            selected: 0,
        };
    }

    /// Update search results based on current query
    fn update_search_results(&mut self, query: &str) {
        if let AppState::Searching { results, selected, .. } = &mut self.state {
            *results = self.input_history.search(query).iter().map(|s| s.to_string()).collect();
            // Reset selection if out of bounds
            if *selected >= results.len() {
                *selected = 0;
            }
        }
    }

    /// Select the current search result and exit search mode
    fn select_search_result(&mut self) {
        let result_to_set = if let AppState::Searching { results, selected, .. } = &self.state {
            results.get(*selected).cloned()
        } else {
            None
        };
        
        if let Some(result) = result_to_set {
            self.set_input_text(&result);
        }
        self.state = AppState::Idle;
    }

    /// Cancel search mode without selecting
    fn cancel_search(&mut self) {
        self.state = AppState::Idle;
    }

    /// Toggle between normal and split layout modes
    fn toggle_layout(&mut self) {
        self.layout_mode = match self.layout_mode {
            LayoutMode::Normal => {
                // When entering split mode, show help by default
                self.preview_content = PreviewContent::Help;
                LayoutMode::Split
            }
            LayoutMode::Split => {
                self.preview_content = PreviewContent::None;
                LayoutMode::Normal
            }
        };
    }

    /// Set the preview content for split view
    #[allow(dead_code)] // Will be used as split view is enhanced
    fn set_preview(&mut self, content: PreviewContent) {
        self.preview_content = content;
    }

    /// Trigger or cycle autocomplete for commands
    fn handle_tab(&mut self) {
        let current_input = self.get_input_text();
        
        // Only autocomplete if input starts with /
        if !current_input.starts_with('/') {
            // Reset autocomplete state if not a command
            self.autocomplete = AutocompleteState::default();
            return;
        }

        if self.autocomplete.active && self.autocomplete.prefix == current_input {
            // Cycle through completions
            if !self.autocomplete.completions.is_empty() {
                self.autocomplete.selected = (self.autocomplete.selected + 1) % self.autocomplete.completions.len();
                let completion = self.autocomplete.completions[self.autocomplete.selected].clone();
                self.set_input_text(&completion);
            }
        } else {
            // Find matching completions
            let commands = CommandPalette::command_names();
            let completions: Vec<String> = commands
                .iter()
                .filter(|cmd| cmd.starts_with(&current_input))
                .map(|s| s.to_string())
                .collect();

            if completions.is_empty() {
                self.autocomplete = AutocompleteState::default();
            } else if completions.len() == 1 {
                // Single match - complete it directly
                self.set_input_text(&completions[0]);
                self.autocomplete = AutocompleteState::default();
            } else {
                // Multiple matches - start cycling
                self.autocomplete = AutocompleteState {
                    active: true,
                    completions: completions.clone(),
                    selected: 0,
                    prefix: current_input,
                };
                self.set_input_text(&completions[0]);
            }
        }
    }

    /// Clear autocomplete state
    fn clear_autocomplete(&mut self) {
        self.autocomplete = AutocompleteState::default();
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

    // Initialize the hammer runner for background subagent execution
    let api_key = app.agent.api_key().to_string();
    let model_id = app.agent.model_id().to_string();
    let tools = app.agent.tool_registry();
    app.init_hammer_runner(&api_key, &model_id, tools);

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
            // First split: vertical layout for main content area
            let main_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(1),           // Main area (messages or split)
                    Constraint::Length(1),        // Status bar
                    Constraint::Length(input_height), // Input (dynamic)
                ])
                .split(f.area());

            // The main area might be split horizontally in split mode
            let (messages_area, preview_area) = if app.layout_mode == LayoutMode::Split {
                let horizontal = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([
                        Constraint::Percentage(65),  // Messages (65%)
                        Constraint::Percentage(35),  // Preview (35%)
                    ])
                    .split(main_chunks[0]);
                (horizontal[0], Some(horizontal[1]))
            } else {
                (main_chunks[0], None)
            };

            // Render messages
            let mut all_lines: Vec<Line> = Vec::new();
            for msg in &app.messages {
                all_lines.extend(msg.to_lines(&theme, messages_area.width.saturating_sub(2)));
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

            let inner_height = messages_area.height.saturating_sub(2) as usize;
            let visible_lines: Vec<Line> = all_lines
                .into_iter()
                .skip(app.scroll)
                .take(inner_height)
                .collect();

            let messages = Paragraph::new(visible_lines)
                .block(messages_block)
                .wrap(Wrap { trim: false });

            f.render_widget(messages, messages_area);

            // Scrollbar
            if app.total_lines > inner_height {
                let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight);
                let mut scrollbar_state = ScrollbarState::new(app.total_lines).position(app.scroll);
                f.render_stateful_widget(scrollbar, messages_area, &mut scrollbar_state);
            }

            // Render preview panel if in split mode
            if let Some(preview_rect) = preview_area {
                let (title, content_lines) = match &app.preview_content {
                    PreviewContent::None => {
                        ("Preview", vec![Line::from(Span::styled(
                            "No content to preview",
                            Style::default().fg(theme.muted).add_modifier(ratatui::style::Modifier::ITALIC),
                        ))])
                    }
                    PreviewContent::Help => {
                        ("Help", render::preview_help_content(&theme))
                    }
                    PreviewContent::File { path, content, language } => {
                        let mut lines = vec![
                            Line::from(Span::styled(
                                path.clone(),
                                Style::default().fg(theme.accent),
                            )),
                            Line::from(""),
                        ];
                        // Use syntax highlighting if language is known
                        if let Some(lang) = language {
                            lines.extend(super::syntax::highlight_code(content, lang));
                        } else {
                            for line in content.lines() {
                                lines.push(Line::from(line.to_string()));
                            }
                        }
                        ("File", lines)
                    }
                    PreviewContent::Hammer { name, output } => {
                        let mut lines = vec![
                            Line::from(Span::styled(
                                format!("Hammer: {name}"),
                                Style::default().fg(theme.warning).add_modifier(ratatui::style::Modifier::BOLD),
                            )),
                            Line::from(""),
                        ];
                        for line in output.lines() {
                            lines.push(Line::from(line.to_string()));
                        }
                        ("Hammer", lines)
                    }
                    PreviewContent::Diff { content } => {
                        let lines = super::syntax::highlight_code(content, "diff");
                        ("Diff", lines)
                    }
                };
                render::render_preview_panel(f, preview_rect, title, content_lines, &theme);
            }

            // Status bar
            let model_name = app.agent.current_model().map(|m| m.short_display());
            render::render_status_bar(
                f,
                main_chunks[1],
                app.agent.message_count(),
                app.input_tokens,
                app.output_tokens,
                matches!(app.state, AppState::Processing),
                model_name.as_deref(),
                &theme,
            );

            // Input area
            f.render_widget(&app.input, main_chunks[2]);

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

            // History search overlay
            if let AppState::Searching { query, results, selected } = &app.state {
                render::render_search_overlay(f, f.area(), query, results, *selected, &theme);
            }

            // Autocomplete popup (only when active and in Idle state)
            if app.autocomplete.active && matches!(app.state, AppState::Idle) {
                render::render_autocomplete_popup(
                    f,
                    f.area(),
                    &app.autocomplete.completions,
                    app.autocomplete.selected,
                    &theme,
                );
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
                                    KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                        // Enter history search mode
                                        app.enter_search_mode();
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
                                            Ok(Command::Split) => {
                                                app.toggle_layout();
                                                let mode_name = match app.layout_mode {
                                                    LayoutMode::Normal => "normal",
                                                    LayoutMode::Split => "split",
                                                };
                                                app.messages.push(MessageBlock::System(
                                                    format!("Switched to {mode_name} view mode.")
                                                ));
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
                                                        // Also show running status from hammer_runner
                                                        let running_info = if let Some(ref runner) = app.hammer_runner {
                                                            let running = runner.running_names();
                                                            if running.is_empty() {
                                                                String::new()
                                                            } else {
                                                                format!("\n\nRunning in background: {}", running.join(", "))
                                                            }
                                                        } else {
                                                            String::new()
                                                        };
                                                        app.messages.push(MessageBlock::System(format!("{summary}{running_info}")));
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
                                                                let runner_msg = if app.hammer_runner.is_some() {
                                                                    "\n\nUse /hammer start to run this hammer in background."
                                                                } else {
                                                                    "\n\nNote: Background execution not initialized (no API key)."
                                                                };
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Created hammer '{hammer_name}' for task: {hammer_task}{link_msg}{runner_msg}")
                                                                ));
                                                            }
                                                            Err(e) => {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Error creating hammer: {e}")
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    HammerAction::Start { name } => {
                                                        // Start a hammer running in background
                                                        if let Some(ref mut runner) = app.hammer_runner {
                                                            if let Some(hammer) = app.agent.hammers().get(&name) {
                                                                match runner.start(hammer.clone()).await {
                                                                    Ok(()) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Started hammer '{name}' in background.\n\
                                                                            Use /hammer {name} to view output.")
                                                                        ));
                                                                    }
                                                                    Err(e) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Error starting hammer: {e}")
                                                                        ));
                                                                    }
                                                                }
                                                            } else {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Hammer '{name}' not found.\n\
                                                                    Create one first with: /hammer new {name} <task>")
                                                                ));
                                                            }
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                "Background execution not available.\n\
                                                                The hammer runner needs API credentials to run."
                                                            .to_string()));
                                                        }
                                                    }
                                                    HammerAction::View { name } => {
                                                        if let Some(hammer) = app.agent.hammers().get(&name) {
                                                            // Also check if running in background
                                                            let running = app.hammer_runner.as_ref()
                                                                .map(|r| r.is_running(&name))
                                                                .unwrap_or(false);
                                                            let running_msg = if running {
                                                                "\n\n[Currently running in background]"
                                                            } else {
                                                                ""
                                                            };
                                                            app.messages.push(MessageBlock::System(
                                                                format!("{}{running_msg}", hammer.format())
                                                            ));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Hammer '{name}' not found.\n\
                                                                Use /hammer to list all hammers.")
                                                            ));
                                                        }
                                                    }
                                                    HammerAction::Preview { name } => {
                                                        if let Some(hammer) = app.agent.hammers().get(&name) {
                                                            // Switch to split view and show hammer output
                                                            app.layout_mode = LayoutMode::Split;
                                                            app.preview_content = PreviewContent::Hammer {
                                                                name: name.clone(),
                                                                output: hammer.format_full_output(),
                                                            };
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Showing hammer '{name}' in preview panel.\n\
                                                                Output will update in real-time.")
                                                            ));
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                format!("Hammer '{name}' not found.\n\
                                                                Use /hammer to list all hammers.")
                                                            ));
                                                        }
                                                    }
                                                    HammerAction::Approve { name } => {
                                                        // First try the runner (for background execution)
                                                        if let Some(ref runner) = app.hammer_runner {
                                                            if runner.is_running(&name) {
                                                                match runner.approve(&name).await {
                                                                    Ok(()) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Approved tool execution for hammer '{name}'")
                                                                        ));
                                                                        app.scroll_to_bottom();
                                                                        continue;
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
                                                        }
                                                        // Fall back to hammer manager approval (for planning)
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
                                                    HammerAction::Reject { name } => {
                                                        // Reject a pending tool execution
                                                        if let Some(ref runner) = app.hammer_runner {
                                                            if runner.is_running(&name) {
                                                                match runner.reject(&name).await {
                                                                    Ok(()) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Rejected tool execution for hammer '{name}'")
                                                                        ));
                                                                    }
                                                                    Err(e) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Error: {e}")
                                                                        ));
                                                                    }
                                                                }
                                                            } else {
                                                                app.messages.push(MessageBlock::System(
                                                                    format!("Hammer '{name}' is not running.")
                                                                ));
                                                            }
                                                        } else {
                                                            app.messages.push(MessageBlock::System(
                                                                "Background execution not available.".to_string()
                                                            ));
                                                        }
                                                    }
                                                    HammerAction::Cancel { name } => {
                                                        // First try to cancel in runner
                                                        if let Some(ref mut runner) = app.hammer_runner {
                                                            if runner.is_running(&name) {
                                                                match runner.cancel(&name).await {
                                                                    Ok(()) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Cancelled running hammer '{name}'")
                                                                        ));
                                                                        app.scroll_to_bottom();
                                                                        continue;
                                                                    }
                                                                    Err(e) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Error cancelling runner: {e}")
                                                                        ));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        // Also cancel in hammer manager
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
                                                        // Try runner first
                                                        if let Some(ref runner) = app.hammer_runner {
                                                            if runner.is_running(&name) {
                                                                match runner.pause(&name).await {
                                                                    Ok(()) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Paused running hammer '{name}'")
                                                                        ));
                                                                        app.scroll_to_bottom();
                                                                        continue;
                                                                    }
                                                                    Err(e) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Error: {e}")
                                                                        ));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        // Fall back to hammer object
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
                                                        // Try runner first
                                                        if let Some(ref runner) = app.hammer_runner {
                                                            if runner.is_running(&name) {
                                                                match runner.resume(&name).await {
                                                                    Ok(()) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Resumed running hammer '{name}'")
                                                                        ));
                                                                        app.scroll_to_bottom();
                                                                        continue;
                                                                    }
                                                                    Err(e) => {
                                                                        app.messages.push(MessageBlock::System(
                                                                            format!("Error: {e}")
                                                                        ));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        // Fall back to hammer object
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
                                                            /hammer start <name>      - Start hammer in background\n\
                                                            /hammer <name>            - View hammer output\n\
                                                            /hammer approve <name>    - Approve pending tool execution\n\
                                                            /hammer reject <name>     - Reject pending tool execution\n\
                                                            /hammer cancel <name>     - Cancel hammer\n\
                                                            /hammer pause <name>      - Pause hammer\n\
                                                            /hammer resume <name>     - Resume hammer\n\
                                                            /hammer link <n> <task>   - Link hammer to task\n\
                                                            /hammer remove <name>     - Remove completed hammer\n\n\
                                                            Examples:\n\
                                                            /hammer new fixer \"Fix all test failures\"\n\
                                                            /hammer start fixer\n\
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
                                    KeyCode::Tab => {
                                        // Command autocomplete
                                        app.handle_tab();
                                    }
                                    KeyCode::Esc => {
                                        // Clear autocomplete state
                                        app.clear_autocomplete();
                                    }
                                    _ => {
                                        // Clear autocomplete on any other input
                                        app.clear_autocomplete();
                                        app.input.input(Input::from(key));
                                    }
                                }
                            }
                            AppState::Processing => {
                                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                                    return Ok(());
                                }
                            }
                            AppState::Searching { .. } => {
                                match key.code {
                                    KeyCode::Esc => {
                                        app.cancel_search();
                                    }
                                    KeyCode::Enter => {
                                        app.select_search_result();
                                    }
                                    KeyCode::Up => {
                                        // Move selection up (to newer results)
                                        if let AppState::Searching { selected, .. } = &mut app.state {
                                            if *selected > 0 {
                                                *selected -= 1;
                                            }
                                        }
                                    }
                                    KeyCode::Down => {
                                        // Move selection down (to older results)
                                        if let AppState::Searching { results, selected, .. } = &mut app.state {
                                            if *selected + 1 < results.len() {
                                                *selected += 1;
                                            }
                                        }
                                    }
                                    KeyCode::Backspace => {
                                        let q = if let AppState::Searching { query, .. } = &mut app.state {
                                            query.pop();
                                            query.clone()
                                        } else {
                                            String::new()
                                        };
                                        app.update_search_results(&q);
                                    }
                                    KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                        // Ctrl+R again cycles through results
                                        if let AppState::Searching { results, selected, .. } = &mut app.state {
                                            if !results.is_empty() {
                                                *selected = (*selected + 1) % results.len();
                                            }
                                        }
                                    }
                                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                        app.cancel_search();
                                    }
                                    KeyCode::Char(c) => {
                                        let q = if let AppState::Searching { query, .. } = &mut app.state {
                                            query.push(c);
                                            query.clone()
                                        } else {
                                            String::new()
                                        };
                                        app.update_search_results(&q);
                                    }
                                    _ => {}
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

            // Hammer events (background subagent execution)
            Some(hammer_event) = async {
                if let Some(ref mut rx) = app.hammer_event_rx {
                    rx.recv().await
                } else {
                    // No hammer runner, return pending future
                    std::future::pending::<Option<HammerEvent>>().await
                }
            } => {
                match hammer_event {
                    HammerEvent::Started { name } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::Started,
                            content: "Hammer started".to_string(),
                        });
                        // Update hammer status in manager
                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                            hammer.start();
                        }
                        app.scroll_to_bottom();
                    }
                    HammerEvent::Text { name, text } => {
                        // Update hammer output
                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                            hammer.add_text(&text);
                        }
                        // Optionally show in split view if that hammer is being previewed
                        if let PreviewContent::Hammer { name: preview_name, output } = &mut app.preview_content {
                            if preview_name == &name {
                                output.push_str(&text);
                            }
                        }
                        // Don't add a message for every text chunk - too noisy
                    }
                    HammerEvent::ToolStart { name, tool, input } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::ToolStart,
                            content: format!("Using tool: {tool}\n{input}"),
                        });
                        app.scroll_to_bottom();
                    }
                    HammerEvent::ToolResult { name, tool, output, is_error } => {
                        // Update hammer with tool result
                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                            hammer.add_tool_result(&tool, &output, is_error);
                        }
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::ToolResult,
                            content: format!("{tool}: {}", if output.len() > 200 {
                                format!("{}...", &output[..200])
                            } else {
                                output
                            }),
                        });
                        app.scroll_to_bottom();
                    }
                    HammerEvent::ApprovalNeeded { name, tool, input } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::ApprovalNeeded,
                            content: format!("{tool}\n{input}"),
                        });
                        // Update hammer status
                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                            hammer.wait_for_approval(tool, input);
                        }
                        app.scroll_to_bottom();
                    }
                    HammerEvent::Completed { name, summary } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::Completed,
                            content: summary.clone(),
                        });
                        // Update hammer status
                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                            hammer.complete(&summary);
                        }
                        app.scroll_to_bottom();
                    }
                    HammerEvent::Failed { name, error } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::Failed,
                            content: error.clone(),
                        });
                        // Update hammer status
                        if let Some(hammer) = app.agent.hammers_mut().get_mut(&name) {
                            hammer.fail(&error);
                        }
                        app.scroll_to_bottom();
                    }
                    HammerEvent::Cancelled { name } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::Cancelled,
                            content: "Cancelled by user".to_string(),
                        });
                        app.scroll_to_bottom();
                    }
                    HammerEvent::StatusChanged { name, status } => {
                        app.messages.push(MessageBlock::HammerEvent {
                            hammer_name: name.clone(),
                            event_type: HammerEventType::StatusChanged,
                            content: status,
                        });
                        app.scroll_to_bottom();
                    }
                }
            }
        }
    }
}
