//! Presentation/application state for the Authoring bounded context.

use crate::authoring::pane_tree::{PaneId, PaneTab};
use crate::icons::icon_theme_svg_element;
use folio_authoring::workspace::Workspace;
use folio_kernel::{
    DocumentFormat, DocumentId,
    WorkspaceFileResolver,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::{
    EditorState, GutterDecorationCollection, OverviewRulerDecorationCollection,
};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::gpui::{
    Context, Entity,
    IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window, div,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod edit_prediction;
mod panes;
mod pdf_studio;
mod preview;
pub(crate) use preview::insert_lru_bounded;
mod workspace;

pub(crate) struct PaneEditor {
    pub(crate) doc_id: Option<DocumentId>,
    pub(crate) editor: Entity<EditorState>,
    pub(crate) _sub: Subscription,
    pub(crate) overview_decos: Option<OverviewRulerDecorationCollection>,
    pub(crate) gutter_decos: Option<GutterDecorationCollection>,
}

#[derive(Clone)]
pub(crate) struct DraggedTab {
    pub(crate) source_pane: PaneId,
    pub(crate) tab: PaneTab,
    pub(crate) label: SharedString,
    pub(crate) icon_asset: Option<String>,
}

pub(crate) struct DragTabPreview {
    pub(crate) label: SharedString,
    pub(crate) is_preview: bool,
    pub(crate) is_image: bool,
    pub(crate) icon_asset: Option<String>,
}

impl Render for DragTabPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = if self.is_image {
            LucideIcon::Image
        } else if self.is_preview {
            LucideIcon::Eye
        } else {
            LucideIcon::FileText
        };
        let icon_el = self.icon_asset.as_deref().map_or_else(
            || Icon::new(icon).size_3().into_any_element(),
            |asset| icon_theme_svg_element(asset, 16.0, cx),
        );
        div()
            .px_3()
            .py_1()
            .h_flex()
            .items_center()
            .gap_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().drag_border)
            .bg(cx.theme().popover)
            .text_xs()
            .text_color(cx.theme().popover_foreground)
            .shadow_md()
            .child(icon_el)
            .child(self.label.clone())
    }
}

pub(crate) struct WorkspaceDiskResolver {
    root: PathBuf,
    canonical_root: Option<PathBuf>,
    doc_dir: Option<PathBuf>,
    open_buffers: BTreeMap<PathBuf, Vec<u8>>,
}

impl WorkspaceDiskResolver {
    fn read_confined(&self, candidate: &Path) -> Option<Vec<u8>> {
        let canonical_root = self.canonical_root.as_ref()?;
        let canonical_target = candidate.canonicalize().ok()?;
        if !canonical_target.starts_with(canonical_root) {
            return None;
        }
        std::fs::read(canonical_target).ok()
    }
}

impl WorkspaceFileResolver for WorkspaceDiskResolver {
    fn exists(&self, path: &Path) -> bool {
        let normalized = path.strip_prefix("/").unwrap_or(path);
        if self.open_buffers.contains_key(normalized) {
            return true;
        }
        let Some(canonical_root) = self.canonical_root.as_ref() else {
            return false;
        };
        if let Ok(target) = self.root.join(normalized).canonicalize()
            && target.starts_with(canonical_root)
            && target.is_file()
        {
            return true;
        }
        if let Some(ref dir) = self.doc_dir
            && let Ok(target) = self.root.join(dir).join(normalized).canonicalize()
            && target.starts_with(canonical_root)
            && target.is_file()
        {
            return true;
        }
        false
    }

    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, folio_kernel::CoreError> {
        let normalized = path.strip_prefix("/").unwrap_or(path);
        if let Some(bytes) = self.open_buffers.get(normalized) {
            return Ok(bytes.clone());
        }
        let root_candidate = self.root.join(normalized);
        if let Some(bytes) = self.read_confined(&root_candidate) {
            return Ok(bytes);
        }
        if let Some(ref dir) = self.doc_dir {
            let rel_candidate = self.root.join(dir).join(normalized);
            if let Some(bytes) = self.read_confined(&rel_candidate) {
                return Ok(bytes);
            }
        }
        Err(folio_kernel::CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("file not found: {}", path.display()),
        })
    }
}

pub(crate) fn build_typst_resolver(workspace: &Workspace, doc_dir: Option<PathBuf>) -> WorkspaceDiskResolver {
    let mut open_buffers = BTreeMap::new();
    for entry in workspace.entries() {
        if let Some(buf) = workspace.buffer(entry.id()) {
            open_buffers.insert(entry.relative_path().to_path_buf(), buf.text().into_bytes());
        }
    }
    let root = workspace.root().to_path_buf();
    let canonical_root = root.canonicalize().ok();
    WorkspaceDiskResolver {
        root,
        canonical_root,
        doc_dir,
        open_buffers,
    }
}

pub(crate) fn editor_language_for(format: &DocumentFormat, path: Option<&Path>) -> &'static str {
    if format == &DocumentFormat::MARKDOWN {
        return "markdown";
    }
    if format == &DocumentFormat::TYPST {
        return "typst";
    }
    if format == &DocumentFormat::ASCIIDOC {
        return "asciidoc";
    }
    let Some(ext) = path
        .and_then(Path::extension)
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return "";
    };
    match ext.as_str() {
        "md" | "markdown" | "qmd" => "markdown",
        "typ" => "typst",
        "html" | "htm" => "html",
        "css" => "css",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "jsx",
        "ts" | "mts" => "typescript",
        "tsx" => "tsx",
        "rs" => "rust",
        "py" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" => "cpp",
        "java" => "java",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sh" | "bash" | "zsh" => "bash",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "astro" => "astro",
        "svelte" => "svelte",
        "lua" => "lua",
        "zig" => "zig",
        _ => "",
    }
}

