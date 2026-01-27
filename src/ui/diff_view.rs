use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use similar::{ChangeTag, TextDiff};

/// Style for diff lines
#[derive(Clone, Copy)]
pub struct DiffStyles {
    pub added_line: Style,
    pub removed_line: Style,
    pub context_line: Style,
    pub added_highlight: Style,
    pub removed_highlight: Style,
    pub line_number: Style,
    pub hunk_header: Style,
}

impl Default for DiffStyles {
    fn default() -> Self {
        Self {
            added_line: Style::default().fg(Color::Green),
            removed_line: Style::default().fg(Color::Red),
            context_line: Style::default().fg(Color::Gray),
            added_highlight: Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD)
                .bg(Color::Rgb(0, 50, 0)),
            removed_highlight: Style::default()
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD)
                .bg(Color::Rgb(50, 0, 0)),
            line_number: Style::default().fg(Color::DarkGray),
            hunk_header: Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        }
    }
}

/// Generate styled diff lines for display in TUI
pub fn render_diff(old: &str, new: &str, context_lines: usize) -> Vec<Line<'static>> {
    let diff = TextDiff::from_lines(old, new);
    let styles = DiffStyles::default();
    let mut lines = Vec::new();

    // Header
    lines.push(Line::from(vec![
        Span::styled("--- ", styles.removed_line),
        Span::styled("old", styles.removed_line),
    ]));
    lines.push(Line::from(vec![
        Span::styled("+++ ", styles.added_line),
        Span::styled("new", styles.added_line),
    ]));

    let mut old_line = 1usize;
    let mut new_line = 1usize;

    for group in diff.grouped_ops(context_lines) {
        // Hunk header
        let first_op = group.first().unwrap();
        let last_op = group.last().unwrap();
        
        let old_start = first_op.old_range().start + 1;
        let old_count = last_op.old_range().end - first_op.old_range().start;
        let new_start = first_op.new_range().start + 1;
        let new_count = last_op.new_range().end - first_op.new_range().start;

        lines.push(Line::from(Span::styled(
            format!(
                "@@ -{},{} +{},{} @@",
                old_start, old_count, new_start, new_count
            ),
            styles.hunk_header,
        )));

        for op in group {
            for change in diff.iter_inline_changes(&op) {
                let (sign, line_style, highlight_style) = match change.tag() {
                    ChangeTag::Delete => ("-", styles.removed_line, styles.removed_highlight),
                    ChangeTag::Insert => ("+", styles.added_line, styles.added_highlight),
                    ChangeTag::Equal => (" ", styles.context_line, styles.context_line),
                };

                let mut spans = Vec::new();
                
                // Line number
                let line_num = match change.tag() {
                    ChangeTag::Delete => {
                        let n = old_line;
                        old_line += 1;
                        format!("{:>4} {:>4} ", n, "")
                    }
                    ChangeTag::Insert => {
                        let n = new_line;
                        new_line += 1;
                        format!("{:>4} {:>4} ", "", n)
                    }
                    ChangeTag::Equal => {
                        let o = old_line;
                        let n = new_line;
                        old_line += 1;
                        new_line += 1;
                        format!("{:>4} {:>4} ", o, n)
                    }
                };
                spans.push(Span::styled(line_num, styles.line_number));

                // Sign
                spans.push(Span::styled(sign.to_string(), line_style));

                // Content with inline highlights
                for (emphasized, value) in change.iter_strings_lossy() {
                    let style = if emphasized { highlight_style } else { line_style };
                    spans.push(Span::styled(value.to_string(), style));
                }

                lines.push(Line::from(spans));

                // Handle missing newline
                if change.missing_newline() {
                    lines.push(Line::from(Span::styled(
                        "\\ No newline at end of file",
                        styles.context_line,
                    )));
                }
            }
        }
    }

    lines
}

/// A simpler unified diff for tool output
pub fn simple_unified_diff(old: &str, new: &str) -> String {
    let diff = TextDiff::from_lines(old, new);
    let mut output = String::new();

    output.push_str("--- old\n+++ new\n");

    for group in diff.grouped_ops(3) {
        let first_op = group.first().unwrap();
        let last_op = group.last().unwrap();

        output.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            first_op.old_range().start + 1,
            last_op.old_range().end - first_op.old_range().start,
            first_op.new_range().start + 1,
            last_op.new_range().end - first_op.new_range().start,
        ));

        for op in group {
            for change in diff.iter_inline_changes(&op) {
                let sign = match change.tag() {
                    ChangeTag::Delete => "-",
                    ChangeTag::Insert => "+",
                    ChangeTag::Equal => " ",
                };

                output.push_str(sign);
                for (_, value) in change.iter_strings_lossy() {
                    output.push_str(&value);
                }
                if change.missing_newline() {
                    output.push_str("\n\\ No newline at end of file");
                }
            }
        }
    }

    output
}
