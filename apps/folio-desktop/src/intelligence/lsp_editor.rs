//! Bridges `folio_intelligence::infrastructure::lsp::LspClientHandle` into `gpui_kit::component::input`'s
//! native `CompletionProvider`, `HoverProvider`, `DefinitionProvider`, and inline `DiagnosticSet`.

use std::ops::Range as ByteRange;
use std::path::PathBuf;
use std::rc::Rc;

use super::diagnostics::UnifiedDiagnostic;
use folio_intelligence::infrastructure::lsp::LspClientHandle;
use folio_kernel::Severity;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{
    CompletionProvider, DefinitionProvider, DocumentRangeSemanticTokensProvider, EditorState,
    GutterDecoration, GutterDecorationCollection, HoverProvider, OverviewRulerDecoration,
    OverviewRulerDecorationCollection, OverviewRulerLane, Rope, RopeExt as _,
};
use gpui_kit::{App, Entity, Result, Task, Window};
use lsp_types::{
    CompletionContext, CompletionResponse, Diagnostic, DiagnosticSeverity, Hover, Location,
    LocationLink, Position, Range, SemanticTokens, SemanticTokensLegend,
};

/// Native `gpui_kit` editor LSP provider backed by a running [`LspClientHandle`].
pub struct FolioLspEditorProvider {
    client: LspClientHandle,
    path: PathBuf,
}

impl FolioLspEditorProvider {
    /// Creates a new provider bound to `client` and document `path`.
    #[must_use]
    pub fn new(client: LspClientHandle, path: PathBuf) -> Rc<Self> {
        Rc::new(Self { client, path })
    }
}

impl CompletionProvider for FolioLspEditorProvider {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let pos = text.offset_to_position(offset);
        let client = self.client.clone();
        let path = self.path.clone();
        cx.background_executor().spawn(async move {
            let Some(val) = client.completion(&path, pos.line, pos.character) else {
                return Ok(CompletionResponse::Array(Vec::new()));
            };
            let parsed = serde_json::from_value::<CompletionResponse>(val)
                .unwrap_or_else(|_| CompletionResponse::Array(Vec::new()));
            Ok(parsed)
        })
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, _cx: &mut App) -> bool {
        new_text.chars().last().is_some_and(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '.' | ':' | '#' | '@' | '/' | '<' | '(' | '_')
        })
    }
}

impl HoverProvider for FolioLspEditorProvider {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let pos = text.offset_to_position(offset);
        let client = self.client.clone();
        let path = self.path.clone();
        cx.background_executor().spawn(async move {
            let Some(val) = client.hover(&path, pos.line, pos.character) else {
                return Ok(None);
            };
            Ok(serde_json::from_value::<Hover>(val).ok())
        })
    }
}

impl DefinitionProvider for FolioLspEditorProvider {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        let pos = text.offset_to_position(offset);
        let client = self.client.clone();
        let path = self.path.clone();
        cx.background_executor().spawn(async move {
            let Some(val) = client.definition(&path, pos.line, pos.character) else {
                return Ok(Vec::new());
            };
            if let Ok(links) = serde_json::from_value::<Vec<LocationLink>>(val.clone()) {
                return Ok(links);
            }
            if let Ok(locs) = serde_json::from_value::<Vec<Location>>(val.clone()) {
                return Ok(locs
                    .into_iter()
                    .map(|loc| LocationLink {
                        origin_selection_range: None,
                        target_uri: loc.uri,
                        target_range: loc.range,
                        target_selection_range: loc.range,
                    })
                    .collect());
            }
            if let Ok(loc) = serde_json::from_value::<Location>(val) {
                return Ok(vec![LocationLink {
                    origin_selection_range: None,
                    target_uri: loc.uri,
                    target_range: loc.range,
                    target_selection_range: loc.range,
                }]);
            }
            Ok(Vec::new())
        })
    }
}

impl DocumentRangeSemanticTokensProvider for FolioLspEditorProvider {
    fn legend(&self) -> SemanticTokensLegend {
        self.client
            .semantic_tokens_legend()
            .and_then(|val| serde_json::from_value::<SemanticTokensLegend>(val).ok())
            .unwrap_or_default()
    }

    fn semantic_tokens(
        &self,
        text: &Rope,
        range: ByteRange<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<SemanticTokens>> {
        let start = text.offset_to_position(range.start);
        let end = text.offset_to_position(range.end);
        let client = self.client.clone();
        let path = self.path.clone();
        cx.background_executor().spawn(async move {
            let Some(val) = client.semantic_tokens_range(
                &path,
                start.line,
                start.character,
                end.line,
                end.character,
            ) else {
                return Ok(SemanticTokens::default());
            };
            let parsed = serde_json::from_value::<SemanticTokens>(val).unwrap_or_default();
            Ok(parsed)
        })
    }
}

/// Pushes unified diagnostics (Engine, Analyzer, and External LSP) into `EditorState`'s
/// inline `DiagnosticSet`, overview ruler, and gutter decorations.
pub fn sync_unified_diagnostics_to_editor(
    editor: &Entity<EditorState>,
    doc_id: &str,
    items: &[UnifiedDiagnostic],
    cx: &mut App,
) -> Option<(
    OverviewRulerDecorationCollection,
    GutterDecorationCollection,
)> {
    editor.update(cx, |state, cx| {
        let danger = cx.theme().danger;
        let warning = cx.theme().warning;
        let info = cx.theme().info;

        let mut overview_marks = Vec::new();
        let mut gutter_marks = Vec::new();
        let text = state.text().clone();

        if let Some(diag_set) = state.diagnostics_mut() {
            diag_set.clear();
            for item in items.iter().filter(|d| d.doc_id == doc_id) {
                let severity = match item.severity {
                    Severity::Error => DiagnosticSeverity::ERROR,
                    Severity::Warning => DiagnosticSeverity::WARNING,
                    Severity::Info => DiagnosticSeverity::INFORMATION,
                    Severity::Hint => DiagnosticSeverity::HINT,
                };
                let start = Position::new(
                    item.start_line.saturating_sub(1),
                    item.start_col.saturating_sub(1),
                );
                let end = Position::new(
                    item.end_line.saturating_sub(1),
                    item.end_col.saturating_sub(1),
                );
                let start_off = text.position_to_offset(&start);
                let end_off = text.position_to_offset(&end).max(start_off);
                let color = match item.severity {
                    Severity::Error => danger,
                    Severity::Warning => warning,
                    Severity::Info | Severity::Hint => info,
                };
                overview_marks.push(
                    OverviewRulerDecoration::new(start_off..end_off)
                        .with_lane(OverviewRulerLane::Right)
                        .with_color(color),
                );
                if matches!(item.severity, Severity::Error | Severity::Warning) {
                    gutter_marks.push(
                        GutterDecoration::new(start_off..end_off).with_color(color),
                    );
                }
                diag_set.push(Diagnostic {
                    range: Range::new(start, end),
                    severity: Some(severity),
                    source: Some(item.code.clone()),
                    message: item.message.clone(),
                    ..Diagnostic::default()
                });
            }
        }

        let overview = state.create_overview_ruler_decorations_collection(overview_marks, cx);
        let gutter = state.create_gutter_decorations_collection(gutter_marks, cx);
        Some((overview, gutter))
    })
}
