//! Built-in curated theme families and `ThemeRegistry` initialization for Folio.

use std::path::PathBuf;

use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Hsla, Rgba, Window};

use super::syntax_theme::apply_folio_highlight_theme;

const BUILTIN_THEMES_JSON: &str = r##"{
  "name": "Folio Curated",
  "author": "Folio",
  "themes": [
    {
      "name": "Catppuccin Mocha",
      "mode": "dark",
      "colors": {
        "background": "#1e1e2e",
        "foreground": "#cdd6f4",
        "muted.background": "#181825",
        "muted.foreground": "#a6adc8",
        "secondary.background": "#313244",
        "secondary.foreground": "#cdd6f4",
        "secondary.hover.background": "#45475a",
        "accent.background": "#313244",
        "accent.foreground": "#cdd6f4",
        "primary.background": "#cba6f7",
        "primary.foreground": "#11111b",
        "primary.hover.background": "#b4befe",
        "border": "#313244",
        "input.border": "#45475a",
        "ring": "#cba6f7",
        "popover.background": "#181825",
        "popover.foreground": "#cdd6f4",
        "list.background": "#1e1e2e",
        "list.hover.background": "#313244",
        "list.active.background": "#cba6f726",
        "list.active.border": "#cba6f7",
        "selection.background": "#585b7066",
        "danger.background": "#f38ba8",
        "warning.background": "#f9e2af",
        "success.background": "#a6e3a1",
        "info.background": "#89b4fa",
        "caret": "#f5e0dc"
      },
      "highlight": {
        "editor.background": "#1e1e2e",
        "editor.foreground": "#cdd6f4",
        "editor.active_line.background": "#31324466",
        "editor.line_number": "#6c7086",
        "editor.active_line_number": "#cdd6f4",
        "syntax": {
          "comment": { "color": "#6c7086", "font_style": "italic" },
          "keyword": { "color": "#cba6f7", "font_weight": 600 },
          "function": { "color": "#89b4fa" },
          "string": { "color": "#a6e3a1" },
          "number": { "color": "#fab387" },
          "boolean": { "color": "#fab387" },
          "type": { "color": "#f9e2af" },
          "variable": { "color": "#cdd6f4" },
          "property": { "color": "#89dceb" },
          "operator": { "color": "#94e2d5" },
          "punctuation": { "color": "#9399b2" },
          "title": { "color": "#89b4fa", "font_weight": 700 }
        }
      }
    },
    {
      "name": "Catppuccin Latte",
      "mode": "light",
      "colors": {
        "background": "#eff1f5",
        "foreground": "#4c4f69",
        "muted.background": "#e6e9ef",
        "muted.foreground": "#6c6f85",
        "secondary.background": "#ccd0da",
        "secondary.foreground": "#4c4f69",
        "secondary.hover.background": "#bcc0cc",
        "accent.background": "#dce0e8",
        "accent.foreground": "#4c4f69",
        "primary.background": "#8839ef",
        "primary.foreground": "#eff1f5",
        "primary.hover.background": "#7287fd",
        "border": "#ccd0da",
        "input.border": "#bcc0cc",
        "ring": "#8839ef",
        "popover.background": "#e6e9ef",
        "popover.foreground": "#4c4f69",
        "list.background": "#eff1f5",
        "list.hover.background": "#e6e9ef",
        "list.active.background": "#8839ef1f",
        "list.active.border": "#8839ef",
        "selection.background": "#7287fd33",
        "danger.background": "#d20f39",
        "warning.background": "#df8e1d",
        "success.background": "#40a02b",
        "info.background": "#1e66f5",
        "caret": "#dc8a78"
      },
      "highlight": {
        "editor.background": "#eff1f5",
        "editor.foreground": "#4c4f69",
        "editor.active_line.background": "#ccd0da66",
        "editor.line_number": "#9ca0b0",
        "editor.active_line_number": "#4c4f69",
        "syntax": {
          "comment": { "color": "#9ca0b0", "font_style": "italic" },
          "keyword": { "color": "#8839ef", "font_weight": 600 },
          "function": { "color": "#1e66f5" },
          "string": { "color": "#40a02b" },
          "number": { "color": "#fe640b" },
          "boolean": { "color": "#fe640b" },
          "type": { "color": "#df8e1d" },
          "variable": { "color": "#4c4f69" },
          "property": { "color": "#04a5e5" },
          "operator": { "color": "#179299" },
          "punctuation": { "color": "#6c6f85" },
          "title": { "color": "#1e66f5", "font_weight": 700 }
        }
      }
    },
    {
      "name": "Tokyo Night",
      "mode": "dark",
      "colors": {
        "background": "#1a1b26",
        "foreground": "#c0caf5",
        "muted.background": "#16161e",
        "muted.foreground": "#787c99",
        "secondary.background": "#24283b",
        "secondary.foreground": "#c0caf5",
        "secondary.hover.background": "#2f3549",
        "accent.background": "#292e42",
        "accent.foreground": "#c0caf5",
        "primary.background": "#7aa2f7",
        "primary.foreground": "#15161e",
        "primary.hover.background": "#89ddff",
        "border": "#292e42",
        "input.border": "#3b4261",
        "ring": "#7aa2f7",
        "popover.background": "#16161e",
        "popover.foreground": "#c0caf5",
        "list.background": "#1a1b26",
        "list.hover.background": "#24283b",
        "list.active.background": "#7aa2f726",
        "list.active.border": "#7aa2f7",
        "selection.background": "#33467c80",
        "danger.background": "#f7768e",
        "warning.background": "#e0af68",
        "success.background": "#9ece6a",
        "info.background": "#7dcfff",
        "caret": "#c0caf5"
      },
      "highlight": {
        "editor.background": "#1a1b26",
        "editor.foreground": "#c0caf5",
        "editor.active_line.background": "#24283b80",
        "editor.line_number": "#565f89",
        "editor.active_line_number": "#c0caf5",
        "syntax": {
          "comment": { "color": "#565f89", "font_style": "italic" },
          "keyword": { "color": "#bb9af7", "font_weight": 600 },
          "function": { "color": "#7aa2f7" },
          "string": { "color": "#9ece6a" },
          "number": { "color": "#ff9e64" },
          "boolean": { "color": "#ff9e64" },
          "type": { "color": "#2ac3de" },
          "variable": { "color": "#c0caf5" },
          "property": { "color": "#73daca" },
          "operator": { "color": "#89ddff" },
          "punctuation": { "color": "#9aa5ce" },
          "title": { "color": "#7aa2f7", "font_weight": 700 }
        }
      }
    },
    {
      "name": "One Dark",
      "mode": "dark",
      "colors": {
        "background": "#282c34",
        "foreground": "#abb2bf",
        "muted.background": "#21252b",
        "muted.foreground": "#7f848e",
        "secondary.background": "#2c313c",
        "secondary.foreground": "#abb2bf",
        "secondary.hover.background": "#353b45",
        "accent.background": "#323842",
        "accent.foreground": "#e6edf3",
        "primary.background": "#61afef",
        "primary.foreground": "#1e222a",
        "primary.hover.background": "#74b9f0",
        "border": "#353b45",
        "input.border": "#3e4451",
        "ring": "#61afef",
        "popover.background": "#21252b",
        "popover.foreground": "#abb2bf",
        "list.background": "#282c34",
        "list.hover.background": "#2c313c",
        "list.active.background": "#61afef26",
        "list.active.border": "#61afef",
        "selection.background": "#3e445180",
        "danger.background": "#e06c75",
        "warning.background": "#e5c07b",
        "success.background": "#98c379",
        "info.background": "#56b6c2",
        "caret": "#528bff"
      },
      "highlight": {
        "editor.background": "#282c34",
        "editor.foreground": "#abb2bf",
        "editor.active_line.background": "#2c313c",
        "editor.line_number": "#5c6370",
        "editor.active_line_number": "#abb2bf",
        "syntax": {
          "comment": { "color": "#5c6370", "font_style": "italic" },
          "keyword": { "color": "#c678dd", "font_weight": 600 },
          "function": { "color": "#61afef" },
          "string": { "color": "#98c379" },
          "number": { "color": "#d19a66" },
          "boolean": { "color": "#d19a66" },
          "type": { "color": "#e5c07b" },
          "variable": { "color": "#e06c75" },
          "property": { "color": "#e06c75" },
          "operator": { "color": "#56b6c2" },
          "punctuation": { "color": "#abb2bf" },
          "title": { "color": "#61afef", "font_weight": 700 }
        }
      }
    },
    {
      "name": "Dracula",
      "mode": "dark",
      "colors": {
        "background": "#282a36",
        "foreground": "#f8f8f2",
        "muted.background": "#21222c",
        "muted.foreground": "#6272a4",
        "secondary.background": "#343746",
        "secondary.foreground": "#f8f8f2",
        "secondary.hover.background": "#44475a",
        "accent.background": "#44475a",
        "accent.foreground": "#f8f8f2",
        "primary.background": "#bd93f9",
        "primary.foreground": "#1e1f29",
        "primary.hover.background": "#ff79c6",
        "border": "#44475a",
        "input.border": "#6272a4",
        "ring": "#bd93f9",
        "popover.background": "#21222c",
        "popover.foreground": "#f8f8f2",
        "list.background": "#282a36",
        "list.hover.background": "#343746",
        "list.active.background": "#bd93f926",
        "list.active.border": "#bd93f9",
        "selection.background": "#44475a99",
        "danger.background": "#ff5555",
        "warning.background": "#f1fa8c",
        "success.background": "#50fa7b",
        "info.background": "#8be9fd",
        "caret": "#f8f8f2"
      },
      "highlight": {
        "editor.background": "#282a36",
        "editor.foreground": "#f8f8f2",
        "editor.active_line.background": "#44475a55",
        "editor.line_number": "#6272a4",
        "editor.active_line_number": "#f8f8f2",
        "syntax": {
          "comment": { "color": "#6272a4", "font_style": "italic" },
          "keyword": { "color": "#ff79c6", "font_weight": 600 },
          "function": { "color": "#50fa7b" },
          "string": { "color": "#f1fa8c" },
          "number": { "color": "#bd93f9" },
          "boolean": { "color": "#bd93f9" },
          "type": { "color": "#8be9fd", "font_style": "italic" },
          "variable": { "color": "#f8f8f2" },
          "property": { "color": "#66d9ef" },
          "operator": { "color": "#ff79c6" },
          "punctuation": { "color": "#f8f8f2" },
          "title": { "color": "#bd93f9", "font_weight": 700 }
        }
      }
    },
    {
      "name": "Gruvbox Dark",
      "mode": "dark",
      "colors": {
        "background": "#282828",
        "foreground": "#ebdbb2",
        "muted.background": "#1d2021",
        "muted.foreground": "#a89984",
        "secondary.background": "#3c3836",
        "secondary.foreground": "#ebdbb2",
        "secondary.hover.background": "#504945",
        "accent.background": "#3c3836",
        "accent.foreground": "#fbf1c7",
        "primary.background": "#fabd2f",
        "primary.foreground": "#1d2021",
        "primary.hover.background": "#fe8019",
        "border": "#3c3836",
        "input.border": "#504945",
        "ring": "#fabd2f",
        "popover.background": "#1d2021",
        "popover.foreground": "#ebdbb2",
        "list.background": "#282828",
        "list.hover.background": "#3c3836",
        "list.active.background": "#fabd2f26",
        "list.active.border": "#fabd2f",
        "selection.background": "#50494580",
        "danger.background": "#fb4934",
        "warning.background": "#fabd2f",
        "success.background": "#b8bb26",
        "info.background": "#83a598",
        "caret": "#ebdbb2"
      },
      "highlight": {
        "editor.background": "#282828",
        "editor.foreground": "#ebdbb2",
        "editor.active_line.background": "#3c383680",
        "editor.line_number": "#7c6f64",
        "editor.active_line_number": "#ebdbb2",
        "syntax": {
          "comment": { "color": "#928374", "font_style": "italic" },
          "keyword": { "color": "#fb4934", "font_weight": 600 },
          "function": { "color": "#b8bb26" },
          "string": { "color": "#b8bb26" },
          "number": { "color": "#d3869b" },
          "boolean": { "color": "#d3869b" },
          "type": { "color": "#fabd2f" },
          "variable": { "color": "#ebdbb2" },
          "property": { "color": "#83a598" },
          "operator": { "color": "#fe8019" },
          "punctuation": { "color": "#a89984" },
          "title": { "color": "#fabd2f", "font_weight": 700 }
        }
      }
    },
    {
      "name": "Nord",
      "mode": "dark",
      "colors": {
        "background": "#2e3440",
        "foreground": "#eceff4",
        "muted.background": "#272c36",
        "muted.foreground": "#9aa5b8",
        "secondary.background": "#3b4252",
        "secondary.foreground": "#eceff4",
        "secondary.hover.background": "#434c5e",
        "accent.background": "#3b4252",
        "accent.foreground": "#eceff4",
        "primary.background": "#88c0d0",
        "primary.foreground": "#2e3440",
        "primary.hover.background": "#8fbcbb",
        "border": "#3b4252",
        "input.border": "#4c566a",
        "ring": "#88c0d0",
        "popover.background": "#272c36",
        "popover.foreground": "#eceff4",
        "list.background": "#2e3440",
        "list.hover.background": "#3b4252",
        "list.active.background": "#88c0d026",
        "list.active.border": "#88c0d0",
        "selection.background": "#4c566a80",
        "danger.background": "#bf616a",
        "warning.background": "#ebcb8b",
        "success.background": "#a3be8c",
        "info.background": "#81a1c1",
        "caret": "#d8dee9"
      },
      "highlight": {
        "editor.background": "#2e3440",
        "editor.foreground": "#d8dee9",
        "editor.active_line.background": "#3b425280",
        "editor.line_number": "#616e88",
        "editor.active_line_number": "#eceff4",
        "syntax": {
          "comment": { "color": "#616e88", "font_style": "italic" },
          "keyword": { "color": "#81a1c1", "font_weight": 600 },
          "function": { "color": "#88c0d0" },
          "string": { "color": "#a3be8c" },
          "number": { "color": "#b48ead" },
          "boolean": { "color": "#81a1c1" },
          "type": { "color": "#8fbcbb" },
          "variable": { "color": "#d8dee9" },
          "property": { "color": "#88c0d0" },
          "operator": { "color": "#81a1c1" },
          "punctuation": { "color": "#eceff4" },
          "title": { "color": "#88c0d0", "font_weight": 700 }
        }
      }
    }
  ]
}"##;

/// Returns the user's local Folio themes directory (`~/.config/folio/themes`).
#[must_use]
pub fn user_themes_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("folio")
        .join("themes")
}

/// Initializes `ThemeRegistry` with curated built-in themes and watches `user_themes_dir()`.
pub fn init_theme_registry(
    initial_theme_name: Option<String>,
    initial_mode: ThemeMode,
    cx: &mut App,
) {
    let dir = user_themes_dir();
    if std::fs::create_dir_all(&dir).is_ok() {
        let curated_path = dir.join("folio-curated.json");
        let _ = std::fs::write(&curated_path, BUILTIN_THEMES_JSON);
    }
    let _ = ThemeRegistry::global_mut(cx).load_themes_from_str(BUILTIN_THEMES_JSON);
    let _ = ThemeRegistry::watch_dir(dir, cx, move |cx| {
        let _ = ThemeRegistry::global_mut(cx).load_themes_from_str(BUILTIN_THEMES_JSON);
        apply_named_or_mode_theme(initial_theme_name.as_deref(), initial_mode, None, cx);
    });
}

/// Applies either a named `ThemeConfig` from `ThemeRegistry` or falls back to `mode`.
pub fn apply_named_or_mode_theme(
    theme_name: Option<&str>,
    mode: ThemeMode,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    if let Some(name) = theme_name
        && let Some(cfg) = ThemeRegistry::global(cx).themes().get(name).cloned()
    {
        let has_custom_highlight = cfg.highlight.is_some();
        let is_dark = cfg.mode == ThemeMode::Dark;
        Theme::global_mut(cx).apply_config(&cfg);
        if !has_custom_highlight {
            apply_folio_highlight_theme(cx, is_dark);
        }
        if let Some(w) = window {
            w.refresh();
        }
        return;
    }

    Theme::change(mode, window, cx);
    apply_folio_highlight_theme(cx, mode == ThemeMode::Dark);
}

/// Parses a `ThemeConfig` swatch preview tuple `(bg, surface, primary, fg)` if available.
#[must_use]
pub fn theme_preview_colors(cfg: &ThemeConfig, cx: &App) -> (String, String, String, String) {
    let bg = cfg
        .colors
        .background
        .clone()
        .unwrap_or_else(|| {
            if cfg.mode == ThemeMode::Dark {
                "#18181b".into()
            } else {
                "#ffffff".into()
            }
        })
        .to_string();
    let surface = cfg
        .colors
        .secondary
        .clone()
        .unwrap_or_else(|| {
            if cfg.mode == ThemeMode::Dark {
                "#27272a".into()
            } else {
                "#f4f4f5".into()
            }
        })
        .to_string();
    let primary = cfg
        .colors
        .primary
        .clone()
        .unwrap_or_else(|| {
            let _ = cx;
            if cfg.mode == ThemeMode::Dark {
                "#3b82f6".into()
            } else {
                "#2563eb".into()
            }
        })
        .to_string();
    let fg = cfg
        .colors
        .foreground
        .clone()
        .unwrap_or_else(|| {
            if cfg.mode == ThemeMode::Dark {
                "#fafafa".into()
            } else {
                "#09090b".into()
            }
        })
        .to_string();
    (bg, surface, primary, fg)
}

/// Parses `#RRGGBB` or `#RRGGBBAA` into an `Hsla` color for theme swatch previews.
#[must_use]
pub fn parse_swatch_color(raw: &str) -> Option<Hsla> {
    let hex = raw.trim().strip_prefix('#')?;
    let (r, g, b, a) = match hex.len() {
        6 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            255,
        ),
        8 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            u8::from_str_radix(&hex[6..8], 16).ok()?,
        ),
        _ => return None,
    };
    let rgba = Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: f32::from(a) / 255.0,
    };
    Some(rgba.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::ThemeSet;

    #[test]
    fn builtin_themes_json_parses_into_theme_set() {
        let parsed: ThemeSet = serde_json::from_str(BUILTIN_THEMES_JSON)
            .unwrap_or_else(|e| panic!("failed to parse BUILTIN_THEMES_JSON: {e}"));
        assert_eq!(parsed.themes.len(), 7);
        assert!(parsed.themes.iter().any(|t| t.name == "Catppuccin Mocha"));
        assert!(parsed.themes.iter().any(|t| t.name == "Catppuccin Latte"));
        assert!(parsed.themes.iter().any(|t| t.name == "Tokyo Night"));
        assert!(parsed.themes.iter().any(|t| t.name == "One Dark"));
        assert!(parsed.themes.iter().any(|t| t.name == "Dracula"));
        assert!(parsed.themes.iter().any(|t| t.name == "Gruvbox Dark"));
        assert!(parsed.themes.iter().any(|t| t.name == "Nord"));
    }
}
