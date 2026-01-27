//! Theme system for Anvil TUI
//!
//! Provides customizable color themes for the terminal interface.

use ratatui::style::Color;
use serde::{Deserialize, Serialize};

/// Complete theme definition for the UI
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Theme {
    /// Theme name
    pub name: String,

    /// Syntect theme name for code highlighting
    #[serde(default = "default_syntax_theme")]
    pub syntax_theme: String,

    /// Core colors
    pub colors: ThemeColors,
}

fn default_syntax_theme() -> String {
    "base16-ocean.dark".to_string()
}

/// All configurable colors in the theme
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeColors {
    // Base colors
    #[serde(with = "color_serde")]
    pub bg: Color,
    #[serde(with = "color_serde")]
    pub fg: Color,
    #[serde(with = "color_serde")]
    pub accent: Color,

    // Semantic colors
    #[serde(with = "color_serde")]
    pub success: Color,
    #[serde(with = "color_serde")]
    pub error: Color,
    #[serde(with = "color_serde")]
    pub warning: Color,
    #[serde(with = "color_serde")]
    pub info: Color,
    #[serde(with = "color_serde")]
    pub muted: Color,

    // UI element colors
    #[serde(with = "color_serde")]
    pub border: Color,
    #[serde(with = "color_serde")]
    pub selection: Color,

    // Message-specific colors
    #[serde(with = "color_serde")]
    pub user_name: Color,
    #[serde(with = "color_serde")]
    pub assistant_name: Color,
    #[serde(with = "color_serde")]
    pub tool_name: Color,

    // Diff colors
    #[serde(with = "color_serde")]
    pub diff_add: Color,
    #[serde(with = "color_serde")]
    pub diff_remove: Color,
    #[serde(with = "color_serde")]
    pub diff_context: Color,

    // Code block background
    #[serde(with = "color_serde")]
    pub code_bg: Color,

    // Status bar
    #[serde(with = "color_serde")]
    pub status_bg: Color,
    #[serde(with = "color_serde")]
    pub status_fg: Color,
}

/// Serde module for Color serialization
mod color_serde {
    use ratatui::style::Color;
    use serde::{self, Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(color: &Color, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let s = match color {
            Color::Reset => "reset".to_string(),
            Color::Black => "black".to_string(),
            Color::Red => "red".to_string(),
            Color::Green => "green".to_string(),
            Color::Yellow => "yellow".to_string(),
            Color::Blue => "blue".to_string(),
            Color::Magenta => "magenta".to_string(),
            Color::Cyan => "cyan".to_string(),
            Color::Gray => "gray".to_string(),
            Color::DarkGray => "darkgray".to_string(),
            Color::LightRed => "lightred".to_string(),
            Color::LightGreen => "lightgreen".to_string(),
            Color::LightYellow => "lightyellow".to_string(),
            Color::LightBlue => "lightblue".to_string(),
            Color::LightMagenta => "lightmagenta".to_string(),
            Color::LightCyan => "lightcyan".to_string(),
            Color::White => "white".to_string(),
            Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
            Color::Indexed(i) => format!("color{i}"),
        };
        serializer.serialize_str(&s)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Color, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        parse_color(&s).map_err(serde::de::Error::custom)
    }

    fn parse_color(s: &str) -> Result<Color, String> {
        let s = s.to_lowercase();
        match s.as_str() {
            "reset" => Ok(Color::Reset),
            "black" => Ok(Color::Black),
            "red" => Ok(Color::Red),
            "green" => Ok(Color::Green),
            "yellow" => Ok(Color::Yellow),
            "blue" => Ok(Color::Blue),
            "magenta" => Ok(Color::Magenta),
            "cyan" => Ok(Color::Cyan),
            "gray" | "grey" => Ok(Color::Gray),
            "darkgray" | "darkgrey" => Ok(Color::DarkGray),
            "lightred" => Ok(Color::LightRed),
            "lightgreen" => Ok(Color::LightGreen),
            "lightyellow" => Ok(Color::LightYellow),
            "lightblue" => Ok(Color::LightBlue),
            "lightmagenta" => Ok(Color::LightMagenta),
            "lightcyan" => Ok(Color::LightCyan),
            "white" => Ok(Color::White),
            _ if s.starts_with('#') && s.len() == 7 => {
                let r = u8::from_str_radix(&s[1..3], 16)
                    .map_err(|_| format!("Invalid hex color: {s}"))?;
                let g = u8::from_str_radix(&s[3..5], 16)
                    .map_err(|_| format!("Invalid hex color: {s}"))?;
                let b = u8::from_str_radix(&s[5..7], 16)
                    .map_err(|_| format!("Invalid hex color: {s}"))?;
                Ok(Color::Rgb(r, g, b))
            }
            _ if s.starts_with("color") => {
                let n: u8 = s[5..]
                    .parse()
                    .map_err(|_| format!("Invalid indexed color: {s}"))?;
                Ok(Color::Indexed(n))
            }
            _ => Err(format!("Unknown color: {s}")),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::anvil()
    }
}

impl Theme {
    /// Default Anvil theme - dark with purple accent
    pub fn anvil() -> Self {
        Self {
            name: "anvil".to_string(),
            syntax_theme: "base16-ocean.dark".to_string(),
            colors: ThemeColors {
                bg: Color::Reset,
                fg: Color::White,
                accent: Color::Rgb(124, 58, 237), // Purple
                success: Color::Rgb(34, 197, 94),  // Green
                error: Color::Rgb(239, 68, 68),    // Red
                warning: Color::Rgb(234, 179, 8),  // Yellow
                info: Color::Rgb(59, 130, 246),    // Blue
                muted: Color::DarkGray,
                border: Color::DarkGray,
                selection: Color::Rgb(55, 65, 81),
                user_name: Color::Rgb(124, 58, 237),
                assistant_name: Color::Rgb(34, 197, 94),
                tool_name: Color::Rgb(234, 179, 8),
                diff_add: Color::Rgb(34, 197, 94),
                diff_remove: Color::Rgb(239, 68, 68),
                diff_context: Color::DarkGray,
                code_bg: Color::Rgb(30, 30, 30),
                status_bg: Color::Rgb(20, 20, 20),
                status_fg: Color::DarkGray,
            },
        }
    }

    /// Nord theme - arctic, bluish color palette
    pub fn nord() -> Self {
        Self {
            name: "nord".to_string(),
            syntax_theme: "Nord".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(46, 52, 64),         // nord0
                fg: Color::Rgb(236, 239, 244),      // nord6
                accent: Color::Rgb(136, 192, 208),  // nord8
                success: Color::Rgb(163, 190, 140), // nord14
                error: Color::Rgb(191, 97, 106),    // nord11
                warning: Color::Rgb(235, 203, 139), // nord13
                info: Color::Rgb(129, 161, 193),    // nord9
                muted: Color::Rgb(76, 86, 106),     // nord3
                border: Color::Rgb(67, 76, 94),     // nord2
                selection: Color::Rgb(67, 76, 94),  // nord2
                user_name: Color::Rgb(136, 192, 208),  // nord8
                assistant_name: Color::Rgb(163, 190, 140), // nord14
                tool_name: Color::Rgb(235, 203, 139), // nord13
                diff_add: Color::Rgb(163, 190, 140),
                diff_remove: Color::Rgb(191, 97, 106),
                diff_context: Color::Rgb(76, 86, 106),
                code_bg: Color::Rgb(59, 66, 82),    // nord1
                status_bg: Color::Rgb(46, 52, 64),  // nord0
                status_fg: Color::Rgb(76, 86, 106), // nord3
            },
        }
    }

    /// Dracula theme - dark with purple/pink accents
    pub fn dracula() -> Self {
        Self {
            name: "dracula".to_string(),
            syntax_theme: "Dracula".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(40, 42, 54),         // background
                fg: Color::Rgb(248, 248, 242),      // foreground
                accent: Color::Rgb(189, 147, 249),  // purple
                success: Color::Rgb(80, 250, 123),  // green
                error: Color::Rgb(255, 85, 85),     // red
                warning: Color::Rgb(241, 250, 140), // yellow
                info: Color::Rgb(139, 233, 253),    // cyan
                muted: Color::Rgb(98, 114, 164),    // comment
                border: Color::Rgb(68, 71, 90),     // current line
                selection: Color::Rgb(68, 71, 90),
                user_name: Color::Rgb(189, 147, 249),  // purple
                assistant_name: Color::Rgb(80, 250, 123), // green
                tool_name: Color::Rgb(255, 184, 108), // orange
                diff_add: Color::Rgb(80, 250, 123),
                diff_remove: Color::Rgb(255, 85, 85),
                diff_context: Color::Rgb(98, 114, 164),
                code_bg: Color::Rgb(33, 34, 44),
                status_bg: Color::Rgb(40, 42, 54),
                status_fg: Color::Rgb(98, 114, 164),
            },
        }
    }

    /// Solarized Dark theme
    pub fn solarized_dark() -> Self {
        Self {
            name: "solarized-dark".to_string(),
            syntax_theme: "Solarized (dark)".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(0, 43, 54),          // base03
                fg: Color::Rgb(131, 148, 150),      // base0
                accent: Color::Rgb(38, 139, 210),   // blue
                success: Color::Rgb(133, 153, 0),   // green
                error: Color::Rgb(220, 50, 47),     // red
                warning: Color::Rgb(181, 137, 0),   // yellow
                info: Color::Rgb(42, 161, 152),     // cyan
                muted: Color::Rgb(88, 110, 117),    // base01
                border: Color::Rgb(7, 54, 66),      // base02
                selection: Color::Rgb(7, 54, 66),
                user_name: Color::Rgb(38, 139, 210),
                assistant_name: Color::Rgb(133, 153, 0),
                tool_name: Color::Rgb(181, 137, 0),
                diff_add: Color::Rgb(133, 153, 0),
                diff_remove: Color::Rgb(220, 50, 47),
                diff_context: Color::Rgb(88, 110, 117),
                code_bg: Color::Rgb(7, 54, 66),
                status_bg: Color::Rgb(0, 43, 54),
                status_fg: Color::Rgb(88, 110, 117),
            },
        }
    }

    /// Monokai theme - vibrant colors on dark background
    pub fn monokai() -> Self {
        Self {
            name: "monokai".to_string(),
            syntax_theme: "Monokai Extended".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(39, 40, 34),         // background
                fg: Color::Rgb(248, 248, 242),      // foreground
                accent: Color::Rgb(174, 129, 255),  // purple
                success: Color::Rgb(166, 226, 46),  // green
                error: Color::Rgb(249, 38, 114),    // pink/red
                warning: Color::Rgb(230, 219, 116), // yellow
                info: Color::Rgb(102, 217, 239),    // cyan
                muted: Color::Rgb(117, 113, 94),    // comment
                border: Color::Rgb(73, 72, 62),
                selection: Color::Rgb(73, 72, 62),
                user_name: Color::Rgb(174, 129, 255),
                assistant_name: Color::Rgb(166, 226, 46),
                tool_name: Color::Rgb(253, 151, 31), // orange
                diff_add: Color::Rgb(166, 226, 46),
                diff_remove: Color::Rgb(249, 38, 114),
                diff_context: Color::Rgb(117, 113, 94),
                code_bg: Color::Rgb(30, 31, 28),
                status_bg: Color::Rgb(39, 40, 34),
                status_fg: Color::Rgb(117, 113, 94),
            },
        }
    }

    /// Gruvbox Dark theme - retro, warm colors
    pub fn gruvbox_dark() -> Self {
        Self {
            name: "gruvbox-dark".to_string(),
            syntax_theme: "gruvbox (Dark) (Hard)".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(40, 40, 40),         // bg0
                fg: Color::Rgb(235, 219, 178),      // fg1
                accent: Color::Rgb(131, 165, 152),  // aqua
                success: Color::Rgb(184, 187, 38),  // green
                error: Color::Rgb(251, 73, 52),     // red
                warning: Color::Rgb(250, 189, 47),  // yellow
                info: Color::Rgb(131, 165, 152),    // aqua
                muted: Color::Rgb(146, 131, 116),   // gray
                border: Color::Rgb(60, 56, 54),     // bg1
                selection: Color::Rgb(80, 73, 69),  // bg2
                user_name: Color::Rgb(131, 165, 152),
                assistant_name: Color::Rgb(184, 187, 38),
                tool_name: Color::Rgb(254, 128, 25), // orange
                diff_add: Color::Rgb(184, 187, 38),
                diff_remove: Color::Rgb(251, 73, 52),
                diff_context: Color::Rgb(146, 131, 116),
                code_bg: Color::Rgb(29, 32, 33),    // bg0_h
                status_bg: Color::Rgb(40, 40, 40),
                status_fg: Color::Rgb(146, 131, 116),
            },
        }
    }

    /// One Dark theme - Atom-inspired
    pub fn one_dark() -> Self {
        Self {
            name: "one-dark".to_string(),
            syntax_theme: "OneHalfDark".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(40, 44, 52),
                fg: Color::Rgb(171, 178, 191),
                accent: Color::Rgb(97, 175, 239),   // blue
                success: Color::Rgb(152, 195, 121), // green
                error: Color::Rgb(224, 108, 117),   // red
                warning: Color::Rgb(229, 192, 123), // yellow
                info: Color::Rgb(86, 182, 194),     // cyan
                muted: Color::Rgb(92, 99, 112),     // comment
                border: Color::Rgb(53, 59, 69),
                selection: Color::Rgb(62, 68, 81),
                user_name: Color::Rgb(97, 175, 239),
                assistant_name: Color::Rgb(152, 195, 121),
                tool_name: Color::Rgb(209, 154, 102), // orange
                diff_add: Color::Rgb(152, 195, 121),
                diff_remove: Color::Rgb(224, 108, 117),
                diff_context: Color::Rgb(92, 99, 112),
                code_bg: Color::Rgb(33, 37, 43),
                status_bg: Color::Rgb(33, 37, 43),
                status_fg: Color::Rgb(92, 99, 112),
            },
        }
    }

    /// Tokyo Night theme - modern dark theme
    pub fn tokyo_night() -> Self {
        Self {
            name: "tokyo-night".to_string(),
            syntax_theme: "base16-ocean.dark".to_string(),
            colors: ThemeColors {
                bg: Color::Rgb(26, 27, 38),
                fg: Color::Rgb(169, 177, 214),
                accent: Color::Rgb(122, 162, 247),  // blue
                success: Color::Rgb(158, 206, 106), // green
                error: Color::Rgb(247, 118, 142),   // red
                warning: Color::Rgb(224, 175, 104), // yellow
                info: Color::Rgb(125, 207, 255),    // cyan
                muted: Color::Rgb(65, 72, 104),     // comment
                border: Color::Rgb(41, 46, 66),
                selection: Color::Rgb(41, 46, 66),
                user_name: Color::Rgb(122, 162, 247),
                assistant_name: Color::Rgb(158, 206, 106),
                tool_name: Color::Rgb(255, 158, 100), // orange
                diff_add: Color::Rgb(158, 206, 106),
                diff_remove: Color::Rgb(247, 118, 142),
                diff_context: Color::Rgb(65, 72, 104),
                code_bg: Color::Rgb(22, 22, 30),
                status_bg: Color::Rgb(22, 22, 30),
                status_fg: Color::Rgb(65, 72, 104),
            },
        }
    }

    /// Get all available theme names
    pub fn available_themes() -> Vec<&'static str> {
        vec![
            "anvil",
            "nord",
            "dracula",
            "solarized-dark",
            "monokai",
            "gruvbox-dark",
            "one-dark",
            "tokyo-night",
        ]
    }

    /// Get a theme by name
    pub fn by_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "anvil" | "default" => Some(Self::anvil()),
            "nord" => Some(Self::nord()),
            "dracula" => Some(Self::dracula()),
            "solarized-dark" | "solarized" => Some(Self::solarized_dark()),
            "monokai" => Some(Self::monokai()),
            "gruvbox-dark" | "gruvbox" => Some(Self::gruvbox_dark()),
            "one-dark" | "onedark" => Some(Self::one_dark()),
            "tokyo-night" | "tokyonight" => Some(Self::tokyo_night()),
            _ => None,
        }
    }
}

/// Simplified theme for backward compatibility with existing render code
/// Contains only the essential colors used in the existing implementation
#[derive(Clone, Debug)]
#[allow(dead_code)] // bg field used for potential future background coloring
pub struct SimpleTheme {
    pub bg: Color,
    pub fg: Color,
    pub accent: Color,
    pub success: Color,
    pub error: Color,
    pub warning: Color,
    pub muted: Color,
    pub border: Color,
}

impl From<&Theme> for SimpleTheme {
    fn from(theme: &Theme) -> Self {
        Self {
            bg: theme.colors.bg,
            fg: theme.colors.fg,
            accent: theme.colors.accent,
            success: theme.colors.success,
            error: theme.colors.error,
            warning: theme.colors.warning,
            muted: theme.colors.muted,
            border: theme.colors.border,
        }
    }
}

impl Default for SimpleTheme {
    fn default() -> Self {
        Self::from(&Theme::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_themes_load() {
        for name in Theme::available_themes() {
            let theme = Theme::by_name(name);
            assert!(theme.is_some(), "Theme '{name}' should be available");
        }
    }

    #[test]
    fn test_theme_serialization() {
        let theme = Theme::anvil();
        let json = serde_json::to_string(&theme).expect("serialize");
        let parsed: Theme = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.name, theme.name);
    }

    #[test]
    fn test_color_parsing() {
        // Test hex colors using programmatic construction
        let theme_json = r##"{
            "name": "test",
            "syntax_theme": "test",
            "colors": {
                "bg": "#1a1b26",
                "fg": "white",
                "accent": "#7aa2f7",
                "success": "green",
                "error": "red",
                "warning": "yellow",
                "info": "cyan",
                "muted": "darkgray",
                "border": "#292e42",
                "selection": "#292e42",
                "user_name": "#7aa2f7",
                "assistant_name": "lightgreen",
                "tool_name": "#ff9e64",
                "diff_add": "green",
                "diff_remove": "red",
                "diff_context": "darkgray",
                "code_bg": "#16161e",
                "status_bg": "#16161e",
                "status_fg": "#414868"
            }
        }"##;

        let theme: Theme = serde_json::from_str(theme_json).expect("parse theme");
        assert_eq!(theme.name, "test");
        assert_eq!(theme.colors.bg, Color::Rgb(26, 27, 38));
        assert_eq!(theme.colors.fg, Color::White);
    }

    #[test]
    fn test_simple_theme_conversion() {
        let theme = Theme::nord();
        let simple = SimpleTheme::from(&theme);
        assert_eq!(simple.accent, theme.colors.accent);
    }
}
