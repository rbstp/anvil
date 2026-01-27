use once_cell::sync::Lazy;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use syntect::easy::HighlightLines;
use syntect::highlighting::{Style as SyntectStyle, ThemeSet};
use syntect::parsing::SyntaxSet;

static SYNTAX_SET: Lazy<SyntaxSet> = Lazy::new(SyntaxSet::load_defaults_newlines);
static THEME_SET: Lazy<ThemeSet> = Lazy::new(ThemeSet::load_defaults);

/// Highlight code and return styled lines for ratatui
pub fn highlight_code(code: &str, language: &str) -> Vec<Line<'static>> {
    let syntax = SYNTAX_SET
        .find_syntax_by_token(language)
        .or_else(|| SYNTAX_SET.find_syntax_by_extension(language))
        .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text());

    let theme = &THEME_SET.themes["base16-ocean.dark"];
    let mut highlighter = HighlightLines::new(syntax, theme);

    code.lines()
        .map(|line| {
            let highlighted = highlighter
                .highlight_line(line, &SYNTAX_SET)
                .unwrap_or_default();

            let spans: Vec<Span> = highlighted
                .into_iter()
                .map(|(style, text)| Span::styled(text.to_string(), syntect_to_ratatui(style)))
                .collect();

            Line::from(spans)
        })
        .collect()
}

/// Convert syntect style to ratatui style
fn syntect_to_ratatui(style: SyntectStyle) -> Style {
    let fg = Color::Rgb(style.foreground.r, style.foreground.g, style.foreground.b);

    Style::default().fg(fg)
}

/// Detect language from filename or first line
#[allow(dead_code)] // Will be used for automatic syntax detection
pub fn detect_language(filename: Option<&str>, first_line: Option<&str>) -> &'static str {
    if let Some(name) = filename {
        // Common DevOps file extensions
        let ext = name.rsplit('.').next().unwrap_or("");
        match ext {
            "rs" => return "rust",
            "go" => return "go",
            "py" => return "python",
            "js" | "mjs" => return "javascript",
            "ts" | "mts" => return "typescript",
            "tsx" => return "tsx",
            "jsx" => return "jsx",
            "yaml" | "yml" => return "yaml",
            "json" => return "json",
            "toml" => return "toml",
            "sh" | "bash" => return "bash",
            "zsh" => return "zsh",
            "fish" => return "fish",
            "dockerfile" | "Dockerfile" => return "dockerfile",
            "tf" | "tfvars" => return "hcl",
            "hcl" => return "hcl",
            "md" | "markdown" => return "markdown",
            "sql" => return "sql",
            "css" => return "css",
            "scss" => return "scss",
            "html" => return "html",
            "xml" => return "xml",
            "c" => return "c",
            "cpp" | "cc" | "cxx" => return "cpp",
            "h" | "hpp" => return "cpp",
            "cs" => return "csharp",
            "java" => return "java",
            "kt" => return "kotlin",
            "rb" => return "ruby",
            "php" => return "php",
            "swift" => return "swift",
            "lua" => return "lua",
            "vim" => return "viml",
            "el" | "lisp" => return "lisp",
            _ => {}
        }

        // Special filenames
        match name {
            "Makefile" | "makefile" | "GNUmakefile" => return "makefile",
            "Dockerfile" => return "dockerfile",
            "Vagrantfile" => return "ruby",
            "Jenkinsfile" => return "groovy",
            ".gitignore" | ".dockerignore" => return "gitignore",
            ".env" | ".envrc" => return "bash",
            "kustomization.yaml" | "kustomization.yml" => return "yaml",
            _ => {}
        }
    }

    // Check shebang
    if let Some(line) = first_line {
        if line.starts_with("#!") {
            if line.contains("python") {
                return "python";
            }
            if line.contains("bash") || line.contains("/sh") {
                return "bash";
            }
            if line.contains("node") {
                return "javascript";
            }
            if line.contains("ruby") {
                return "ruby";
            }
        }
    }

    "txt"
}

/// Format code block with syntax highlighting and line numbers
pub fn format_code_block(
    code: &str,
    language: &str,
    show_line_numbers: bool,
) -> Vec<Line<'static>> {
    let highlighted = highlight_code(code, language);

    if !show_line_numbers {
        return highlighted;
    }

    let num_width = highlighted.len().to_string().len();

    highlighted
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let line_num = Span::styled(
                format!("{:>width$} │ ", i + 1, width = num_width),
                Style::default().fg(Color::DarkGray),
            );

            let mut spans = vec![line_num];
            spans.extend(line.spans);
            Line::from(spans)
        })
        .collect()
}
