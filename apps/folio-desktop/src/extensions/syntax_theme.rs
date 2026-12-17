//! Custom Tree-sitter language registrations (Typst AST) and Zed-inspired
//! dark/light syntax highlighting palettes for Folio.

use std::sync::Arc;

use gpui_kit::component::Theme;
use gpui_kit::component::highlighter::{GrammarConfig, HighlightTheme, LanguageRegistry};
use gpui_kit::{App, SharedString};

const FOLIO_DARK_HIGHLIGHT_JSON: &str = r##"{
  "name": "Folio Dark",
  "appearance": "dark",
  "style": {
    "editor.background": "#18181b",
    "editor.foreground": "#e4e4e7",
    "editor.active_line.background": "#222226",
    "editor.line_number": "#71717a",
    "editor.active_line_number": "#d4d4d8",
    "editor.invisible": "#3f3f46",
    "syntax": {
      "attribute": { "color": "#e5c07b" },
      "boolean": { "color": "#d19a66" },
      "comment": { "color": "#7f848e", "font_style": "italic" },
      "comment.doc": { "color": "#8b92a0", "font_style": "italic" },
      "constant": { "color": "#d19a66" },
      "constant.builtin": { "color": "#d19a66" },
      "constant.builtin.boolean": { "color": "#d19a66" },
      "constant.character": { "color": "#98c379" },
      "constant.character.escape": { "color": "#56b6c2" },
      "constant.numeric": { "color": "#d19a66" },
      "constructor": { "color": "#61afef" },
      "embedded": { "color": "#e4e4e7" },
      "emphasis": { "color": "#56b6c2", "font_style": "italic" },
      "emphasis.strong": { "color": "#e5c07b", "font_weight": 700 },
      "function": { "color": "#61afef" },
      "function.method": { "color": "#61afef" },
      "keyword": { "color": "#c678dd" },
      "keyword.control": { "color": "#c678dd" },
      "keyword.operator": { "color": "#56b6c2" },
      "keyword.storage": { "color": "#c678dd" },
      "link_text": { "color": "#61afef", "font_style": "normal" },
      "link_uri": { "color": "#56b6c2", "font_style": "italic" },
      "markup.bold": { "color": "#e5c07b", "font_weight": 700 },
      "markup.heading": { "color": "#61afef", "font_weight": 700 },
      "markup.heading.1": { "color": "#61afef", "font_weight": 700 },
      "markup.heading.2": { "color": "#61afef", "font_weight": 700 },
      "markup.heading.3": { "color": "#56b6c2", "font_weight": 700 },
      "markup.heading.4": { "color": "#56b6c2", "font_weight": 600 },
      "markup.heading.5": { "color": "#c678dd", "font_weight": 600 },
      "markup.heading.6": { "color": "#c678dd", "font_weight": 600 },
      "markup.heading.marker": { "color": "#e06c75", "font_weight": 700 },
      "markup.italic": { "color": "#56b6c2", "font_style": "italic" },
      "markup.list": { "color": "#e06c75", "font_weight": 600 },
      "markup.quote": { "color": "#7f848e", "font_style": "italic" },
      "markup.raw.block": { "color": "#98c379" },
      "number": { "color": "#d19a66" },
      "operator": { "color": "#56b6c2" },
      "preproc": { "color": "#c678dd" },
      "property": { "color": "#e06c75" },
      "punctuation": { "color": "#a1a1aa" },
      "punctuation.bracket": { "color": "#a1a1aa" },
      "punctuation.delimiter": { "color": "#9ca3af" },
      "punctuation.list_marker": { "color": "#e06c75" },
      "punctuation.special": { "color": "#c678dd" },
      "string": { "color": "#98c379" },
      "string.escape": { "color": "#56b6c2" },
      "string.regex": { "color": "#98c379" },
      "string.special": { "color": "#e5c07b" },
      "string.special.symbol": { "color": "#e5c07b" },
      "tag": { "color": "#e06c75" },
      "text.code.span": { "color": "#98c379" },
      "title": { "color": "#61afef", "font_weight": 700 },
      "type": { "color": "#e5c07b" },
      "variable": { "color": "#e4e4e7" },
      "variable.special": { "color": "#e06c75" }
    }
  }
}"##;

const FOLIO_LIGHT_HIGHLIGHT_JSON: &str = r##"{
  "name": "Folio Light",
  "appearance": "light",
  "style": {
    "editor.background": "#ffffff",
    "editor.foreground": "#18181b",
    "editor.active_line.background": "#f4f4f5",
    "editor.line_number": "#a1a1aa",
    "editor.active_line_number": "#3f3f46",
    "editor.invisible": "#d4d4d8",
    "syntax": {
      "attribute": { "color": "#986801" },
      "boolean": { "color": "#b45309" },
      "comment": { "color": "#6b7280", "font_style": "italic" },
      "comment.doc": { "color": "#52525b", "font_style": "italic" },
      "constant": { "color": "#b45309" },
      "constant.builtin": { "color": "#b45309" },
      "constant.builtin.boolean": { "color": "#b45309" },
      "constant.character": { "color": "#15803d" },
      "constant.character.escape": { "color": "#0e7490" },
      "constant.numeric": { "color": "#b45309" },
      "constructor": { "color": "#2563eb" },
      "embedded": { "color": "#18181b" },
      "emphasis": { "color": "#0e7490", "font_style": "italic" },
      "emphasis.strong": { "color": "#b45309", "font_weight": 700 },
      "function": { "color": "#2563eb" },
      "function.method": { "color": "#2563eb" },
      "keyword": { "color": "#7c3aed" },
      "keyword.control": { "color": "#7c3aed" },
      "keyword.operator": { "color": "#0e7490" },
      "keyword.storage": { "color": "#7c3aed" },
      "link_text": { "color": "#2563eb", "font_style": "normal" },
      "link_uri": { "color": "#0e7490", "font_style": "italic" },
      "markup.bold": { "color": "#b45309", "font_weight": 700 },
      "markup.heading": { "color": "#2563eb", "font_weight": 700 },
      "markup.heading.1": { "color": "#2563eb", "font_weight": 700 },
      "markup.heading.2": { "color": "#2563eb", "font_weight": 700 },
      "markup.heading.3": { "color": "#0e7490", "font_weight": 700 },
      "markup.heading.4": { "color": "#0e7490", "font_weight": 600 },
      "markup.heading.5": { "color": "#7c3aed", "font_weight": 600 },
      "markup.heading.6": { "color": "#7c3aed", "font_weight": 600 },
      "markup.heading.marker": { "color": "#dc2626", "font_weight": 700 },
      "markup.italic": { "color": "#0e7490", "font_style": "italic" },
      "markup.list": { "color": "#dc2626", "font_weight": 600 },
      "markup.quote": { "color": "#6b7280", "font_style": "italic" },
      "markup.raw.block": { "color": "#15803d" },
      "number": { "color": "#b45309" },
      "operator": { "color": "#0e7490" },
      "preproc": { "color": "#7c3aed" },
      "property": { "color": "#dc2626" },
      "punctuation": { "color": "#71717a" },
      "punctuation.bracket": { "color": "#71717a" },
      "punctuation.delimiter": { "color": "#52525b" },
      "punctuation.list_marker": { "color": "#dc2626" },
      "punctuation.special": { "color": "#7c3aed" },
      "string": { "color": "#15803d" },
      "string.escape": { "color": "#0e7490" },
      "string.regex": { "color": "#15803d" },
      "string.special": { "color": "#986801" },
      "string.special.symbol": { "color": "#986801" },
      "tag": { "color": "#dc2626" },
      "text.code.span": { "color": "#15803d" },
      "title": { "color": "#2563eb", "font_weight": 700 },
      "type": { "color": "#986801" },
      "variable": { "color": "#18181b" },
      "variable.special": { "color": "#dc2626" }
    }
  }
}"##;

fn normalize_typst_highlights_query(raw: &str) -> String {
    raw.replace("@markup.heading.marker", "@keyword")
        .replace("@markup.heading.1", "@title")
        .replace("@markup.heading.2", "@title")
        .replace("@markup.heading.3", "@title")
        .replace("@markup.heading.4", "@title")
        .replace("@markup.heading.5", "@title")
        .replace("@markup.heading.6", "@title")
        .replace("@markup.list", "@punctuation.list_marker")
        .replace("@markup.italic", "@emphasis")
        .replace("@markup.bold", "@emphasis.strong")
        .replace("@markup.quote", "@comment")
        .replace("@markup.raw.block", "@text.code.span")
        .replace("@constant.builtin.boolean", "@boolean")
        .replace("@constant.numeric", "@number")
        .replace("@constant.character.escape", "@string.escape")
        .replace("@constant.character", "@string")
}

/// Registers extra Tree-sitter AST grammars (such as Typst) into the global registry.
pub fn register_extra_languages() {
    let highlights: &'static str = Box::leak(
        normalize_typst_highlights_query(arborium_typst::HIGHLIGHTS_QUERY).into_boxed_str(),
    );
    let typst_config = GrammarConfig::new(
        "typst",
        arborium_typst::language().into(),
        vec![
            SharedString::from("rust"),
            SharedString::from("python"),
            SharedString::from("javascript"),
            SharedString::from("typescript"),
            SharedString::from("html"),
            SharedString::from("css"),
            SharedString::from("json"),
            SharedString::from("toml"),
            SharedString::from("yaml"),
            SharedString::from("bash"),
            SharedString::from("sql"),
        ],
        highlights,
        arborium_typst::INJECTIONS_QUERY,
        "",
    );
    let registry = LanguageRegistry::singleton();
    registry.register("typst", &typst_config);
    registry.register("typ", &typst_config);
}

/// Applies Folio's Zed-inspired syntax highlight palette for the active dark/light mode.
pub fn apply_folio_highlight_theme(cx: &mut App, is_dark: bool) {
    let json = if is_dark {
        FOLIO_DARK_HIGHLIGHT_JSON
    } else {
        FOLIO_LIGHT_HIGHLIGHT_JSON
    };
    if let Ok(theme) = serde_json::from_str::<HighlightTheme>(json) {
        Theme::global_mut(cx).highlight_theme = Arc::new(theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_theme_json_should_deserialize_dark_and_light() {
        let dark: Result<HighlightTheme, _> = serde_json::from_str(FOLIO_DARK_HIGHLIGHT_JSON);
        assert!(
            dark.is_ok(),
            "dark highlight theme failed: {:?}",
            dark.err()
        );
        let light: Result<HighlightTheme, _> = serde_json::from_str(FOLIO_LIGHT_HIGHLIGHT_JSON);
        assert!(
            light.is_ok(),
            "light highlight theme failed: {:?}",
            light.err()
        );
    }
}
