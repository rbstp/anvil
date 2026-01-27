use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;
use serde::Serialize;

use super::syntax;
use super::themes::SimpleTheme;

/// Re-export SimpleTheme as Theme for backward compatibility
pub type Theme = SimpleTheme;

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
    /// Hammer event notification (styled distinctly)
    HammerEvent {
        hammer_name: String,
        event_type: HammerEventType,
        content: String,
    },
}

/// Types of hammer events for visual styling
#[derive(Clone, Serialize)]
#[allow(dead_code)] // Some variants reserved for future use
pub enum HammerEventType {
    Started,
    Text,
    ToolStart,
    ToolResult,
    ApprovalNeeded,
    Completed,
    Failed,
    Cancelled,
    StatusChanged,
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
            MessageBlock::HammerEvent { hammer_name, event_type, content } => {
                let (icon, color) = match event_type {
                    HammerEventType::Started => ("▶", theme.success),
                    HammerEventType::Text => ("  ", theme.fg),
                    HammerEventType::ToolStart => ("⚙", theme.warning),
                    HammerEventType::ToolResult => ("✓", theme.success),
                    HammerEventType::ApprovalNeeded => ("⏸", theme.warning),
                    HammerEventType::Completed => ("✓", theme.success),
                    HammerEventType::Failed => ("✗", theme.error),
                    HammerEventType::Cancelled => ("⊘", theme.muted),
                    HammerEventType::StatusChanged => ("◉", theme.accent),
                };
                
                let mut lines = vec![Line::from(vec![
                    Span::styled(
                        format!("{icon} ["),
                        Style::default().fg(color),
                    ),
                    Span::styled(
                        hammer_name.clone(),
                        Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        "]",
                        Style::default().fg(color),
                    ),
                ])];
                
                // Format content differently based on event type
                match event_type {
                    HammerEventType::ApprovalNeeded => {
                        lines.push(Line::from(Span::styled(
                            format!("  APPROVAL NEEDED: {content}"),
                            Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                        )));
                        lines.push(Line::from(vec![
                            Span::styled("  Use ", Style::default().fg(theme.muted)),
                            Span::styled(format!("/hammer approve {hammer_name}"), Style::default().fg(theme.success)),
                            Span::styled(" or ", Style::default().fg(theme.muted)),
                            Span::styled(format!("/hammer reject {hammer_name}"), Style::default().fg(theme.error)),
                        ]));
                    }
                    HammerEventType::Failed => {
                        lines.push(Line::from(Span::styled(
                            format!("  ERROR: {content}"),
                            Style::default().fg(theme.error),
                        )));
                    }
                    HammerEventType::Completed => {
                        lines.push(Line::from(Span::styled(
                            "  Task completed successfully",
                            Style::default().fg(theme.success),
                        )));
                        if !content.is_empty() {
                            for line in content.lines().take(5) {
                                lines.push(Line::from(Span::styled(
                                    format!("  {line}"),
                                    Style::default().fg(theme.fg),
                                )));
                            }
                        }
                    }
                    _ => {
                        // Truncate long content
                        let display_content = if content.len() > 200 {
                            format!("{}...", &content[..200])
                        } else {
                            content.clone()
                        };
                        for line in display_content.lines() {
                            lines.push(Line::from(Span::styled(
                                format!("  {line}"),
                                Style::default().fg(theme.fg),
                            )));
                        }
                    }
                }
                
                lines.push(Line::from(""));
                lines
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
            MessageBlock::HammerEvent { hammer_name, event_type, content } => {
                let event_name = match event_type {
                    HammerEventType::Started => "Started",
                    HammerEventType::Text => "Output",
                    HammerEventType::ToolStart => "Tool Started",
                    HammerEventType::ToolResult => "Tool Result",
                    HammerEventType::ApprovalNeeded => "Approval Needed",
                    HammerEventType::Completed => "Completed",
                    HammerEventType::Failed => "Failed",
                    HammerEventType::Cancelled => "Cancelled",
                    HammerEventType::StatusChanged => "Status Changed",
                };
                format!("**Hammer [{hammer_name}] - {event_name}:**\n{content}")
            }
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
#[allow(clippy::too_many_arguments)]
pub fn render_status_bar(
    f: &mut Frame,
    area: Rect,
    message_count: usize,
    input_tokens: u32,
    output_tokens: u32,
    is_processing: bool,
    model_name: Option<&str>,
    theme: &Theme,
) {
    let status = if is_processing {
        vec![
            Span::styled("⏳ ", Style::default().fg(theme.warning)),
            Span::styled("Processing...", Style::default().fg(theme.warning)),
        ]
    } else {
        let mut spans = vec![
            Span::styled(
                format!(" {message_count} msgs "),
                Style::default().fg(theme.muted),
            ),
            Span::styled("│", Style::default().fg(theme.border)),
            Span::styled(
                format!(" ↓{input_tokens} ↑{output_tokens} tokens "),
                Style::default().fg(theme.muted),
            ),
        ];

        // Add model name if available
        if let Some(name) = model_name {
            spans.push(Span::styled("│", Style::default().fg(theme.border)));
            spans.push(Span::styled(
                format!(" {name} "),
                Style::default().fg(theme.accent),
            ));
        }

        spans.push(Span::styled("│", Style::default().fg(theme.border)));
        spans.push(Span::styled(" Ctrl+C: quit ", Style::default().fg(theme.muted)));
        spans
    };

    let status_line = Line::from(status);
    let paragraph = Paragraph::new(status_line).style(Style::default().bg(Color::Rgb(20, 20, 20)));

    f.render_widget(paragraph, area);
}

/// Render confirmation dialog
pub fn render_confirmation_dialog(
    f: &mut Frame,
    area: Rect,
    tool_name: &str,
    tool_input: &str,
    theme: &Theme,
) {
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

/// Render history search overlay (Ctrl+R)
pub fn render_search_overlay(
    f: &mut Frame,
    area: Rect,
    query: &str,
    results: &[String],
    selected: usize,
    theme: &Theme,
) {
    // Position at bottom of screen, above input area
    let overlay_height = (results.len() + 3).min(15) as u16;
    let overlay_width = area.width.min(80);
    let overlay_area = Rect::new(
        (area.width - overlay_width) / 2,
        area.height.saturating_sub(overlay_height + 5),
        overlay_width,
        overlay_height,
    );

    let block = Block::default()
        .title(Span::styled(
            " History Search (Ctrl+R) ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));

    let inner = block.inner(overlay_area);

    let mut lines: Vec<Line> = Vec::new();

    // Search prompt line
    lines.push(Line::from(vec![
        Span::styled("Search: ", Style::default().fg(theme.muted)),
        Span::styled(query.to_string(), Style::default().fg(theme.fg)),
        Span::styled("▌", Style::default().fg(theme.accent)),
    ]));
    lines.push(Line::from(""));

    // Results (limited to visible area)
    let max_results = inner.height.saturating_sub(3) as usize;
    if results.is_empty() {
        lines.push(Line::from(Span::styled(
            "No matches found",
            Style::default().fg(theme.muted).add_modifier(Modifier::ITALIC),
        )));
    } else {
        for (i, result) in results.iter().take(max_results).enumerate() {
            let is_selected = i == selected;
            let prefix = if is_selected { "▶ " } else { "  " };
            let style = if is_selected {
                Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.fg)
            };
            
            // Truncate long entries
            let display_text = if result.len() > (inner.width as usize - 4) {
                format!("{}...", &result[..(inner.width as usize - 7)])
            } else {
                result.clone()
            };
            
            lines.push(Line::from(Span::styled(
                format!("{prefix}{display_text}"),
                style,
            )));
        }
        
        // Show count if more results
        if results.len() > max_results {
            lines.push(Line::from(Span::styled(
                format!("  ... and {} more", results.len() - max_results),
                Style::default().fg(theme.muted),
            )));
        }
    }

    // Instructions
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("↑/↓", Style::default().fg(theme.success)),
        Span::raw(" select  "),
        Span::styled("Enter", Style::default().fg(theme.success)),
        Span::raw(" use  "),
        Span::styled("Esc", Style::default().fg(theme.warning)),
        Span::raw(" cancel"),
    ]));

    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });

    // Clear background area
    let clear_block = Block::default()
        .style(Style::default().bg(Color::Rgb(30, 30, 40)));
    f.render_widget(clear_block, overlay_area);
    f.render_widget(block, overlay_area);
    f.render_widget(paragraph, inner);
}

/// Render autocomplete popup above the input area
pub fn render_autocomplete_popup(
    f: &mut Frame,
    area: Rect,
    completions: &[String],
    selected: usize,
    theme: &Theme,
) {
    if completions.is_empty() {
        return;
    }

    // Calculate popup position (above the input area)
    let popup_height = (completions.len() + 2).min(10) as u16;
    let popup_width = completions.iter().map(|s| s.len()).max().unwrap_or(10) as u16 + 4;
    let popup_width = popup_width.min(area.width - 4);
    
    let popup_area = Rect::new(
        2,
        area.height.saturating_sub(popup_height + 4),
        popup_width,
        popup_height,
    );

    let block = Block::default()
        .title(Span::styled(
            " Commands ",
            Style::default().fg(theme.accent),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border));

    let inner = block.inner(popup_area);

    let mut lines: Vec<Line> = Vec::new();
    for (i, completion) in completions.iter().enumerate() {
        let is_selected = i == selected;
        let prefix = if is_selected { "▶ " } else { "  " };
        let style = if is_selected {
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.fg)
        };
        lines.push(Line::from(Span::styled(
            format!("{prefix}{completion}"),
            style,
        )));
    }

    let paragraph = Paragraph::new(lines);

    // Clear background
    let clear_block = Block::default()
        .style(Style::default().bg(Color::Rgb(30, 30, 40)));
    f.render_widget(clear_block, popup_area);
    f.render_widget(block, popup_area);
    f.render_widget(paragraph, inner);
}

/// Render the preview panel for split view mode
pub fn render_preview_panel(
    f: &mut Frame,
    area: Rect,
    title: &str,
    content_lines: Vec<Line<'static>>,
    theme: &Theme,
) {
    let block = Block::default()
        .title(Span::styled(
            format!(" {title} "),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border));

    let inner = block.inner(area);
    
    let paragraph = Paragraph::new(content_lines)
        .wrap(Wrap { trim: false });

    f.render_widget(block, area);
    f.render_widget(paragraph, inner);
}

/// Generate preview content lines for help
pub fn preview_help_content(theme: &Theme) -> Vec<Line<'static>> {
    vec![
        Line::from(Span::styled(
            "Split View Mode",
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("This panel shows contextual information:"),
        Line::from(""),
        Line::from(vec![
            Span::styled("• ", Style::default().fg(theme.success)),
            Span::raw("File contents when referenced"),
        ]),
        Line::from(vec![
            Span::styled("• ", Style::default().fg(theme.success)),
            Span::raw("Hammer output and status"),
        ]),
        Line::from(vec![
            Span::styled("• ", Style::default().fg(theme.success)),
            Span::raw("Diffs and code changes"),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Commands:",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("/split", Style::default().fg(theme.warning)),
            Span::raw(" - Toggle split view"),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Keyboard Shortcuts:",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("Ctrl+R", Style::default().fg(theme.warning)),
            Span::raw(" - Search history"),
        ]),
        Line::from(vec![
            Span::styled("PageUp/Down", Style::default().fg(theme.warning)),
            Span::raw(" - Scroll messages"),
        ]),
    ]
}
