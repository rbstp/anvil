use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;
use serde::Serialize;

use super::syntax;

/// Color palette for the UI
#[allow(dead_code)] // All fields are part of the theme system
pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub accent: Color,
    pub success: Color,
    pub error: Color,
    pub warning: Color,
    pub muted: Color,
    pub border: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: Color::Reset,
            fg: Color::White,
            accent: Color::Rgb(124, 58, 237), // Purple
            success: Color::Green,
            error: Color::Red,
            warning: Color::Yellow,
            muted: Color::DarkGray,
            border: Color::DarkGray,
        }
    }
}

/// Message types for display
#[derive(Clone, Serialize)]
pub enum MessageBlock {
    User(String),
    Assistant(String),
    ToolCall {
        name: String,
        input: String,
    },
    ToolResult {
        name: String,
        output: String,
        is_error: bool,
    },
    System(String),
}

impl MessageBlock {
    pub fn to_lines(&self, theme: &Theme, width: u16) -> Vec<Line<'static>> {
        match self {
            MessageBlock::User(text) => {
                let mut lines = vec![Line::from(Span::styled(
                    "You",
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ))];
                lines.extend(wrap_text(text, width as usize));
                lines.push(Line::from(""));
                lines
            }
            MessageBlock::Assistant(text) => {
                let mut lines = vec![Line::from(Span::styled(
                    "Anvil",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ))];
                lines.extend(render_markdown(text, width));
                lines.push(Line::from(""));
                lines
            }
            MessageBlock::ToolCall { name, input } => {
                let mut lines = vec![Line::from(vec![
                    Span::styled("⚙ ", Style::default().fg(theme.warning)),
                    Span::styled(
                        name.clone(),
                        Style::default()
                            .fg(theme.warning)
                            .add_modifier(Modifier::BOLD),
                    ),
                ])];

                // Syntax highlight JSON input
                let highlighted = syntax::highlight_code(input, "json");
                for line in highlighted {
                    let mut indented = vec![Span::raw("  ")];
                    indented.extend(line.spans);
                    lines.push(Line::from(indented));
                }
                lines.push(Line::from(""));
                lines
            }
            MessageBlock::ToolResult {
                name,
                output,
                is_error,
            } => {
                let (icon, color) = if *is_error {
                    ("✗", theme.error)
                } else {
                    ("✓", theme.success)
                };

                let mut lines = vec![Line::from(vec![
                    Span::styled(format!("{icon} "), Style::default().fg(color)),
                    Span::styled(format!("{name} result"), Style::default().fg(color)),
                ])];

                // Detect and highlight output
                let lang = detect_output_language(output);
                if lang != "txt" {
                    let highlighted = syntax::highlight_code(output, lang);
                    for line in highlighted.into_iter().take(50) {
                        let mut indented = vec![Span::raw("  ")];
                        indented.extend(line.spans);
                        lines.push(Line::from(indented));
                    }
                    if output.lines().count() > 50 {
                        lines.push(Line::from(Span::styled(
                            "  ... (truncated)",
                            Style::default().fg(theme.muted),
                        )));
                    }
                } else {
                    for line in output.lines().take(50) {
                        lines.push(Line::from(Span::styled(
                            format!("  {line}"),
                            Style::default().fg(if *is_error { color } else { theme.fg }),
                        )));
                    }
                    if output.lines().count() > 50 {
                        lines.push(Line::from(Span::styled(
                            "  ... (truncated)",
                            Style::default().fg(theme.muted),
                        )));
                    }
                }
                lines.push(Line::from(""));
                lines
            }
            MessageBlock::System(text) => {
                vec![
                    Line::from(Span::styled(
                        text.clone(),
                        Style::default()
                            .fg(theme.muted)
                            .add_modifier(Modifier::ITALIC),
                    )),
                    Line::from(""),
                ]
            }
        }
    }

    /// Export message as plain text string
    pub fn to_export_string(&self) -> String {
        match self {
            MessageBlock::User(text) => format!("**User:**\n{text}"),
            MessageBlock::Assistant(text) => format!("**Anvil:**\n{text}"),
            MessageBlock::ToolCall { name, input } => {
                format!("**Tool Call: {name}**\n```json\n{input}\n```")
            }
            MessageBlock::ToolResult {
                name,
                output,
                is_error,
            } => {
                let status = if *is_error { "Error" } else { "Success" };
                format!("**Tool Result ({name} - {status}):**\n```\n{output}\n```")
            }
            MessageBlock::System(text) => format!("*System: {text}*"),
        }
    }
}

/// Simple markdown rendering (code blocks, bold, etc.)
fn render_markdown(text: &str, _width: u16) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut in_code_block = false;
    let mut code_lang = String::new();
    let mut code_content = String::new();

    for line in text.lines() {
        if line.starts_with("```") {
            if in_code_block {
                // End code block - highlight and add
                let highlighted = syntax::format_code_block(&code_content, &code_lang, true);
                lines.extend(highlighted);
                code_content.clear();
                code_lang.clear();
                in_code_block = false;
            } else {
                // Start code block
                code_lang = line.trim_start_matches('`').to_string();
                in_code_block = true;
            }
        } else if in_code_block {
            if !code_content.is_empty() {
                code_content.push('\n');
            }
            code_content.push_str(line);
        } else {
            // Regular text with inline formatting
            lines.push(render_inline_markdown(line));
        }
    }

    // Handle unclosed code block
    if in_code_block && !code_content.is_empty() {
        let highlighted = syntax::format_code_block(&code_content, &code_lang, true);
        lines.extend(highlighted);
    }

    lines
}

/// Render inline markdown (bold, code, etc.)
fn render_inline_markdown(line: &str) -> Line<'static> {
    let mut spans = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '`' => {
                // Inline code
                if !current.is_empty() {
                    spans.push(Span::raw(std::mem::take(&mut current)));
                }
                let mut code = String::new();
                for c in chars.by_ref() {
                    if c == '`' {
                        break;
                    }
                    code.push(c);
                }
                spans.push(Span::styled(
                    code,
                    Style::default().fg(Color::Cyan).bg(Color::Rgb(30, 30, 30)),
                ));
            }
            '*' if chars.peek() == Some(&'*') => {
                // Bold
                chars.next(); // consume second *
                if !current.is_empty() {
                    spans.push(Span::raw(std::mem::take(&mut current)));
                }
                let mut bold = String::new();
                while let Some(c) = chars.next() {
                    if c == '*' && chars.peek() == Some(&'*') {
                        chars.next();
                        break;
                    }
                    bold.push(c);
                }
                spans.push(Span::styled(
                    bold,
                    Style::default().add_modifier(Modifier::BOLD),
                ));
            }
            _ => current.push(c),
        }
    }

    if !current.is_empty() {
        spans.push(Span::raw(current));
    }

    Line::from(spans)
}

/// Wrap text to width
fn wrap_text(text: &str, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.len() <= width {
            lines.push(Line::from(line.to_string()));
        } else {
            // Simple word wrap
            let mut current = String::new();
            for word in line.split_whitespace() {
                if current.len() + word.len() + 1 > width {
                    if !current.is_empty() {
                        lines.push(Line::from(std::mem::take(&mut current)));
                    }
                    current = word.to_string();
                } else {
                    if !current.is_empty() {
                        current.push(' ');
                    }
                    current.push_str(word);
                }
            }
            if !current.is_empty() {
                lines.push(Line::from(current));
            }
        }
    }
    lines
}

/// Detect language from tool output content
fn detect_output_language(output: &str) -> &'static str {
    let first_line = output.lines().next().unwrap_or("");

    // Check for common patterns
    if output.trim_start().starts_with('{') || output.trim_start().starts_with('[') {
        return "json";
    }
    if first_line.contains("apiVersion:") || first_line.contains("kind:") {
        return "yaml";
    }
    if first_line.starts_with("diff ") || first_line.starts_with("---") {
        return "diff";
    }

    "txt"
}

/// Render the status bar
pub fn render_status_bar(
    f: &mut Frame,
    area: Rect,
    message_count: usize,
    input_tokens: u32,
    output_tokens: u32,
    is_processing: bool,
) {
    let theme = Theme::default();

    let status = if is_processing {
        vec![
            Span::styled("⏳ ", Style::default().fg(theme.warning)),
            Span::styled("Processing...", Style::default().fg(theme.warning)),
        ]
    } else {
        vec![
            Span::styled(
                format!(" {message_count} msgs "),
                Style::default().fg(theme.muted),
            ),
            Span::styled("│", Style::default().fg(theme.border)),
            Span::styled(
                format!(" ↓{input_tokens} ↑{output_tokens} tokens "),
                Style::default().fg(theme.muted),
            ),
            Span::styled("│", Style::default().fg(theme.border)),
            Span::styled(" Ctrl+C: quit ", Style::default().fg(theme.muted)),
        ]
    };

    let status_line = Line::from(status);
    let paragraph = Paragraph::new(status_line).style(Style::default().bg(Color::Rgb(20, 20, 20)));

    f.render_widget(paragraph, area);
}

/// Render confirmation dialog
pub fn render_confirmation_dialog(f: &mut Frame, area: Rect, tool_name: &str, tool_input: &str) {
    let theme = Theme::default();

    // Center the dialog
    let dialog_width = area.width.min(80);
    let dialog_height = area.height.min(20);
    let dialog_area = Rect::new(
        (area.width - dialog_width) / 2,
        (area.height - dialog_height) / 2,
        dialog_width,
        dialog_height,
    );

    let block = Block::default()
        .title(Span::styled(
            format!(" Execute {tool_name}? "),
            Style::default()
                .fg(theme.warning)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.warning));

    let inner = block.inner(dialog_area);

    let mut lines: Vec<Line> = syntax::highlight_code(tool_input, "json");
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            "[y]",
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" confirm  "),
        Span::styled(
            "[n]",
            Style::default()
                .fg(theme.error)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" reject  "),
        Span::styled(
            "[e]",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" edit"),
    ]));

    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });

    f.render_widget(block, dialog_area);
    f.render_widget(paragraph, inner);
}
