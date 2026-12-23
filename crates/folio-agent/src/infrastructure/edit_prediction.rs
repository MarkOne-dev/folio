//! Lightweight Fill-In-the-Middle (FIM) edit prediction backed by Folio LLM providers.

use crate::AgentError;
use crate::infrastructure::provider::{
    AgentTurnMessage, ProviderRequestConfig, request_provider_step_streaming,
};
use crate::infrastructure::tools::AgentMode;

const MAX_PREFIX_CHARS: usize = 3200;
const MAX_SUFFIX_CHARS: usize = 1200;

const EDIT_PREDICTION_SYSTEM_PROMPT: &str = "\
You are an inline edit prediction engine inside Folio, a Docs-as-Code IDE focused on Markdown (.md with {=typst} blocks), Pandoc, and Typst.
Given <file>, <language>, <prefix> (text before cursor), and <suffix> (text after cursor), predict ONLY the exact text to insert at the cursor.
Rules:
1. Output ONLY the raw continuation text. No explanations, no markdown code fences, no quotes.
2. Keep predictions concise (1 to 6 lines), syntactically valid for <language>, and matching the document's indentation and style.
3. Do not repeat text already present at the end of <prefix> or start of <suffix>.
4. If no helpful continuation is obvious, output an empty string.";

/// Bounded cursor context extracted from an open editor buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPredictionContext {
    /// Workspace-relative file path.
    pub file_path: String,
    /// Editor language identifier (`"typst"`, `"markdown"`, `"latex"`, etc.).
    pub language: String,
    /// Bounded text immediately preceding the cursor.
    pub prefix: String,
    /// Bounded text immediately following the cursor.
    pub suffix: String,
    /// Byte offset of the cursor in the full document.
    pub cursor_offset: usize,
    /// Document revision or edit generation used to discard stale predictions.
    pub document_revision: u64,
}

impl EditPredictionContext {
    /// Builds a bounded FIM context around `cursor_offset` (clamped safely to UTF-8 boundaries).
    #[must_use]
    pub fn from_text_and_offset(
        file_path: impl Into<String>,
        language: impl Into<String>,
        text: &str,
        cursor_offset: usize,
        document_revision: u64,
    ) -> Self {
        let clamped = clamp_to_char_boundary(text, cursor_offset.min(text.len()));
        let before = &text[..clamped];
        let after = &text[clamped..];

        let prefix = tail_chars(before, MAX_PREFIX_CHARS);
        let suffix = head_chars(after, MAX_SUFFIX_CHARS);

        Self {
            file_path: file_path.into(),
            language: language.into(),
            prefix,
            suffix,
            cursor_offset: clamped,
            document_revision,
        }
    }
}

/// Predicted inline insertion returned for a specific cursor position and revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPredictionSuggestion {
    /// Suggested text to insert at `cursor_offset`.
    pub text: String,
    /// File path the prediction was generated for.
    pub file_path: String,
    /// Byte offset where the prediction should be inserted.
    pub cursor_offset: usize,
    /// Document revision this prediction targets.
    pub document_revision: u64,
}

/// Requests an inline edit prediction from the configured LLM provider.
///
/// # Errors
///
/// Returns [`AgentError`] if the underlying provider call fails.
pub fn predict_edit(
    cfg: &ProviderRequestConfig,
    ctx: &EditPredictionContext,
) -> Result<Option<EditPredictionSuggestion>, AgentError> {
    let user_prompt = format!(
        "<file>{}</file>\n<language>{}</language>\n<prefix>{}</prefix>\n<suffix>{}</suffix>\nPredict the insertion at the cursor:",
        ctx.file_path, ctx.language, ctx.prefix, ctx.suffix
    );
    let history = [AgentTurnMessage::User(user_prompt)];
    let resp = request_provider_step_streaming(
        cfg,
        AgentMode::Ask,
        EDIT_PREDICTION_SYSTEM_PROMPT,
        &history,
        &mut |_| {},
    )?;

    let cleaned = clean_prediction_output(&resp.text, &ctx.prefix, &ctx.suffix);
    if cleaned.is_empty() {
        return Ok(None);
    }

    Ok(Some(EditPredictionSuggestion {
        text: cleaned,
        file_path: ctx.file_path.clone(),
        cursor_offset: ctx.cursor_offset,
        document_revision: ctx.document_revision,
    }))
}

fn clean_prediction_output(raw: &str, prefix: &str, suffix: &str) -> String {
    let raw_cr = raw.trim_matches('\r');
    let trimmed = raw_cr.trim();
    let mut s = if trimmed.starts_with("```") && trimmed.ends_with("```") && trimmed.len() >= 6 {
        if let Some(first_nl) = trimmed.find('\n') {
            trimmed[first_nl + 1..trimmed.len() - 3]
                .trim_end_matches('\n')
                .to_owned()
        } else {
            raw_cr.to_owned()
        }
    } else {
        raw_cr.to_owned()
    };

    // Trim leading overlap with the end of `prefix` if the model echoed the last few chars.
    if let Some(last_line) = prefix.rsplit('\n').next().filter(|l| !l.is_empty())
        && s.starts_with(last_line)
    {
        s.drain(..last_line.len());
    }

    // Trim trailing overlap with the start of `suffix`.
    if let Some(next_line) = suffix.split('\n').next().filter(|l| !l.is_empty())
        && s.ends_with(next_line)
    {
        let keep = s.len().saturating_sub(next_line.len());
        s.truncate(keep);
    }

    if s.trim().is_empty() {
        String::new()
    } else {
        s
    }
}

fn clamp_to_char_boundary(s: &str, mut idx: usize) -> usize {
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn tail_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_owned();
    }
    s.chars().skip(count - max_chars).collect()
}

fn head_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_clamps_utf8_boundaries_and_bounds_window() {
        let text = "Título: café\n#table(columns: 2,\n  [A], [B]\n)";
        let ctx = EditPredictionContext::from_text_and_offset(
            "chapters/01.typ",
            "typst",
            text,
            10,
            3,
        );
        assert!(text.is_char_boundary(ctx.cursor_offset));
        assert_eq!(ctx.document_revision, 3);
        assert_ne!(ctx.prefix, "");
        assert_ne!(ctx.suffix, "");
    }

    #[test]
    fn clean_prediction_strips_fences_and_echoed_prefix_suffix() {
        let raw = "```typst\n#table(\n  columns: 2,\n)\n```";
        let cleaned = clean_prediction_output(raw, "#table(", ")");
        assert_eq!(cleaned, "\n  columns: 2,\n");
    }
}
