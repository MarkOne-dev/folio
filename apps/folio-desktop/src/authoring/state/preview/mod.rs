//! Presentation/application state for the Authoring bounded context.

mod lazy_pdf;
mod media;

use crate::authoring::pane_tree::PaneId;
use crate::authoring::preview::{
    MarkdownSegment, PreviewContent, PreviewImageContext,
    extract_remote_image_urls, parse_markdown_segments,
};
use crate::shell::FolioShell;
use folio_authoring::engines::generic_cli::{
    CliEngineDescriptor, CliInputMode, CliOutputKind, GenericCliEngine,
};
use folio_authoring::typst::{
    TypstCliEngine, discover_style_template, pandoc_markdown_to_typst, wrap_chapter_with_style,
};
use folio_extensions::infrastructure::engine_registry::{
    EngineInputMode, EngineOutputKind, EngineRegistryPackage, find_engine_for_extension,
};
use folio_intelligence::analyzer::default_analyzer;
use folio_kernel::{
    Analyzer as _, DocumentEngine, DocumentFormat, DocumentId, DocumentSnapshot,
    WorkspaceFileResolver,
};
use folio_settings::config::AutoSaveMode;
use gpui_kit::gpui::{
    Context, ScrollHandle, Window,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::build_typst_resolver;

impl FolioShell {
    pub(crate) fn refresh_preview_for_active(&mut self, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
            return;
        };
        self.refresh_preview_for_doc(&doc_id, cx);
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn refresh_preview_for_doc(&mut self, doc_id: &DocumentId, cx: &mut Context<Self>) {
        let is_active = self.active_doc().as_ref() == Some(doc_id);
        let Some(workspace) = &self.workspace else {
            if is_active {
                self.preview = PreviewContent::Error {
                    summary: "No workspace open".to_owned(),
                    detail: "Open a folder or project to preview documents.".to_owned(),
                };
                self.diagnostics.clear();
            }
            return;
        };
        let Some(snapshot) = workspace.snapshot(doc_id) else {
            if is_active {
                self.preview = PreviewContent::Error {
                    summary: "Document not loaded".to_owned(),
                    detail: "The active document could not be read from the workspace."
                        .to_owned(),
                };
            }
            return;
        };

        if snapshot.format() == &DocumentFormat::MARKDOWN {
            let text = snapshot.text().to_owned();
            let urls = extract_remote_image_urls(&text);
            let segments: Arc<[MarkdownSegment]> = parse_markdown_segments(&text).into();
            let preview_enabled = self.config.preview.fetch_remote_images;
            let typst_blocks_enabled = self.config.preview.render_typst_blocks;
            let blocks: Vec<(String, String)> = if typst_blocks_enabled {
                segments
                    .iter()
                    .filter_map(|seg| match seg {
                        MarkdownSegment::TypstBlock { key, source } => {
                            Some((key.clone(), source.clone()))
                        }
                        MarkdownSegment::Markdown(_)
                        | MarkdownSegment::CenteredMarkdown(_)
                        | MarkdownSegment::CenteredImage { .. }
                        | MarkdownSegment::HtmlBlock(_) => None,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let content = PreviewContent::Markdown(segments);
            self.doc_previews.insert(doc_id.clone(), content.clone());
            if is_active {
                self.preview = content;
            }
            let doc_dir = snapshot.path().parent().map(Path::to_path_buf);
            let resolver_arc: Arc<dyn WorkspaceFileResolver> =
                Arc::new(build_typst_resolver(workspace, doc_dir));
            let ws_root = workspace.root().to_path_buf();
            let analyzer_cfg = self.config.analyzer.clone();
            let diags = default_analyzer()
                .analyze(&snapshot, resolver_arc.as_ref(), &[])
                .into_iter()
                .filter(|d| match d.code().as_str() {
                    "folio.broken_link" => analyzer_cfg.broken_link_rule,
                    "folio.missing_asset" => analyzer_cfg.missing_asset_rule,
                    "folio.format_mismatch" => analyzer_cfg.format_mismatch_rule,
                    "folio.unclosed_block" => analyzer_cfg.unclosed_block_rule,
                    "folio.non_portable_path" => analyzer_cfg.non_portable_path_rule,
                    _ => true,
                })
                .collect();
            if is_active {
                self.diagnostics = diags;
                self.sync_all_editor_diagnostics(cx);
            }
            if self.markdown_engine_preview {
                let Some(pandoc_tc) = self.resolved_engine("pandoc") else {
                    let missing = PreviewContent::MissingEngine {
                        engine_id: "pandoc".to_owned(),
                        engine_name: "Pandoc".to_owned(),
                    };
                    self.doc_previews.insert(doc_id.clone(), missing.clone());
                    if is_active {
                        self.preview = missing;
                    }
                    return;
                };
                let Some(typst_pkg) = find_engine_for_extension(&self.engine_catalog, "typ").cloned() else {
                    return;
                };
                if self.resolved_engine("typst").is_none() {
                    let missing = PreviewContent::MissingEngine {
                        engine_id: typst_pkg.id,
                        engine_name: typst_pkg.name,
                    };
                    self.doc_previews.insert(doc_id.clone(), missing.clone());
                    if is_active {
                        self.preview = missing;
                    }
                    return;
                }

                let existing_pages = self
                    .doc_previews
                    .get(doc_id)
                    .is_some_and(|p| matches!(p, PreviewContent::Pages(_) | PreviewContent::LazyPdf { .. }));
                if !existing_pages {
                    self.doc_previews
                        .insert(doc_id.clone(), PreviewContent::Compiling);
                    if is_active {
                        self.preview = PreviewContent::Compiling;
                    }
                }
                let doc_rel = snapshot
                    .path()
                    .strip_prefix(&ws_root)
                    .unwrap_or_else(|_| snapshot.path());
                match pandoc_markdown_to_typst(
                    &pandoc_tc.binary_path,
                    snapshot.text(),
                    doc_rel.parent(),
                    Some(resolver_arc.as_ref()),
                ) {
                    Ok(typst_body) => {
                        let wrapped = if let Some(style_rel) =
                            discover_style_template(&ws_root, None)
                            && let Ok(style_src) =
                                std::fs::read_to_string(ws_root.join(&style_rel))
                        {
                            wrap_chapter_with_style(doc_rel, &typst_body, &style_rel, &style_src)
                        } else {
                            typst_body
                        };
                        let typ_snapshot = DocumentSnapshot::new(
                            snapshot.id().clone(),
                            PathBuf::from("__folio_pandoc_preview__.typ"),
                            DocumentFormat::TYPST,
                            snapshot.revision(),
                            wrapped,
                        );
                        self.spawn_lazy_pdf_preview_compile(
                            doc_id,
                            &typst_pkg,
                            typ_snapshot,
                            resolver_arc,
                            cx,
                        );
                    }
                    Err(err) => {
                        let error = PreviewContent::Error {
                            summary: "Pandoc conversion failed".to_owned(),
                            detail: err.to_string(),
                        };
                        self.doc_previews.insert(doc_id.clone(), error.clone());
                        if is_active {
                            self.preview = error;
                        }
                    }
                }
                return;
            }
            if preview_enabled {
                for url in urls {
                    self.ensure_markdown_image_loaded(&url, cx);
                }
            }
            for (key, source) in blocks {
                self.ensure_typst_block_compiled(key, &source, cx);
            }
            return;
        }

        let ext = snapshot
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if let Some(pkg) = find_engine_for_extension(&self.engine_catalog, ext).cloned() {
            if self.resolved_engine(&pkg.id).is_none() {
                let missing = PreviewContent::MissingEngine {
                    engine_id: pkg.id,
                    engine_name: pkg.name,
                };
                self.doc_previews.insert(doc_id.clone(), missing.clone());
                if is_active {
                    self.preview = missing;
                }
                return;
            }
            let existing_pages = self
                .doc_previews
                .get(doc_id)
                .is_some_and(|p| matches!(p, PreviewContent::Pages(_) | PreviewContent::LazyPdf { .. }));
            if !existing_pages {
                self.doc_previews
                    .insert(doc_id.clone(), PreviewContent::Compiling);
                if is_active {
                    self.preview = PreviewContent::Compiling;
                }
            }
            let doc_dir = snapshot.path().parent().map(Path::to_path_buf);
            let resolver: Arc<dyn WorkspaceFileResolver> =
                Arc::new(build_typst_resolver(workspace, doc_dir));
            let compiled_snapshot = if pkg.id == "typst"
                && let Some(style_rel) = discover_style_template(workspace.root(), None)
                && let Ok(style_src) = std::fs::read_to_string(workspace.root().join(&style_rel))
            {
                let doc_rel = snapshot
                    .path()
                    .strip_prefix(workspace.root())
                    .unwrap_or_else(|_| snapshot.path());
                let wrapped =
                    wrap_chapter_with_style(doc_rel, snapshot.text(), &style_rel, &style_src);
                if wrapped == snapshot.text() {
                    snapshot
                } else {
                    DocumentSnapshot::new(
                        snapshot.id().clone(),
                        snapshot.path().to_path_buf(),
                        snapshot.format().clone(),
                        snapshot.revision(),
                        wrapped,
                    )
                }
            } else {
                snapshot
            };
            self.spawn_lazy_pdf_preview_compile(doc_id, &pkg, compiled_snapshot, resolver, cx);
            return;
        }

        let unsupported = PreviewContent::Error {
            summary: if ext.is_empty() {
                "Unsupported file format".to_owned()
            } else {
                format!("Unsupported file format (.{ext})")
            },
            detail: if ext.is_empty() {
                "This file has no extension and no preview engine is registered for it.".to_owned()
            } else {
                format!("No preview engine is registered for '.{ext}' files.")
            },
        };
        self.doc_previews
            .insert(doc_id.clone(), unsupported.clone());
        if is_active {
            self.preview = unsupported;
        }
    }

    pub(crate) fn on_editor_changed(
        &mut self,
        pane_id: PaneId,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc_id) = self
            .pane_tree
            .active_tab_of(pane_id)
            .filter(|tab| tab.is_document())
            .map(|tab| tab.document_id().clone())
        else {
            return;
        };
        if let Some(workspace) = &mut self.workspace
            && let Some(buffer) = workspace.buffer_mut(&doc_id)
        {
            if buffer.text() == text {
                return;
            }
            buffer.set_text(text);
            self.status_error = None;
            self.syncing_editor = true;
            for (other_pane, pe) in &self.pane_editors {
                if *other_pane != pane_id && pe.doc_id.as_ref() == Some(&doc_id) {
                    pe.editor.update(cx, |state, cx| {
                        state.set_value(text, window, cx);
                    });
                }
            }
            self.syncing_editor = false;
            let abs_path = self
                .workspace
                .as_ref()
                .map(|ws| ws.root().join(doc_id.as_str()));
            if let Some(path) = abs_path {
                self.notify_lsp_document(&path, text, false, cx);
            }
            if self.config.preview.auto_compile {
                let delay_ms = u64::from(self.config.preview.debounce_ms.clamp(20, 2000));
                let target_doc = doc_id.clone();
                self.preview_debounce_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(delay_ms))
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        shell.refresh_preview_for_doc(&target_doc, cx);
                        cx.notify();
                    });
                }));
            }
            if self.pdf_studio.open {
                let rel_path = std::path::Path::new(doc_id.as_str());
                let is_studio_doc = self.pdf_studio.style_template.as_deref() == Some(rel_path)
                    || self.pdf_studio.entry_typ.as_deref() == Some(rel_path)
                    || self
                        .pdf_studio
                        .entries
                        .iter()
                        .any(|e| e.relative_path.as_path() == rel_path)
                    || matches!(
                        rel_path.extension().and_then(|e| e.to_str()),
                        Some("typ" | "md")
                    );
                if is_studio_doc {
                    self.recompile_pdf_studio(cx);
                }
            }
            if self.config.editor.effective_auto_save_mode() == AutoSaveMode::AfterDelay {
                let delay_ms = u64::from(self.config.editor.auto_save_delay_ms.clamp(250, 10_000));
                self.autosave_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(delay_ms))
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        shell.save_all_dirty_buffers(cx);
                    });
                }));
            }
            self.schedule_edit_prediction(&doc_id, pane_id, cx);
            cx.notify();
        }
    }

    pub(crate) fn set_preview_zoom(
        &mut self,
        next_pct: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clamped = next_pct.clamp(25, 250);
        self.preview_zoom_pct = clamped;
        self.syncing_preview_zoom = true;
        self.preview_zoom_input.update(cx, |state, cx| {
            state.set_value(clamped.to_string(), window, cx);
        });
        self.syncing_preview_zoom = false;
        cx.notify();
    }

    pub(crate) fn build_preview_image_context(
        &self,
        doc_dir: Option<PathBuf>,
        workspace_root: Option<PathBuf>,
        scroll_handle: ScrollHandle,
        cx: &Context<Self>,
    ) -> PreviewImageContext {
        let ent_out = cx.entity();
        let ent_in = cx.entity();
        let ent_reset = cx.entity();
        let ent_pages = cx.entity();
        let ent_send_err = cx.entity();
        let ent_mode_md = cx.entity();
        let ent_mode_eng = cx.entity();
        let is_markdown_doc = self
            .active_doc()
            .as_ref()
            .and_then(|id| self.workspace.as_ref().and_then(|ws| ws.snapshot(id)))
            .is_some_and(|snap| snap.format() == &DocumentFormat::MARKDOWN);
        PreviewImageContext {
            doc_dir,
            workspace_root,
            remote_images: Arc::clone(&self.markdown_remote_images),
            typst_blocks: Arc::clone(&self.typst_block_cache),
            scroll_handle,
            font_family: self.config.preview.font_family.clone(),
            font_size_px: self.config.preview.font_size_px,
            zoom_pct: self.preview_zoom_pct,
            zoom_input: Some(self.preview_zoom_input.clone()),
            on_zoom_out: Some(Rc::new(move |_, window, app| {
                ent_out.update(app, |this, cx| {
                    let next = this.preview_zoom_pct.saturating_sub(25);
                    this.set_preview_zoom(next, window, cx);
                });
            })),
            on_zoom_in: Some(Rc::new(move |_, window, app| {
                ent_in.update(app, |this, cx| {
                    let next = this.preview_zoom_pct.saturating_add(25);
                    this.set_preview_zoom(next, window, cx);
                });
            })),
            on_zoom_reset: Some(Rc::new(move |_, window, app| {
                ent_reset.update(app, |this, cx| {
                    this.set_preview_zoom(100, window, cx);
                });
            })),
            pdf_scroll_handle: self.preview_pdf_scroll.clone(),
            lazy_pdf_pages: Arc::clone(&self.preview_pdf_cache),
            on_request_pdf_pages: Some(Rc::new(move |doc_id, range, app| {
                ent_pages.update(app, |this, cx| {
                    this.request_editor_preview_pages(&doc_id, range, cx);
                });
            })),
            on_send_error_to_agent: Some(Rc::new(move |err_text, window, app| {
                ent_send_err.update(app, |this, cx| {
                    this.send_diagnostics_to_active_agent(&err_text, window, cx);
                });
            })),
            is_markdown_doc,
            markdown_engine_preview: self.markdown_engine_preview,
            on_select_markdown_mode: Some(Rc::new(move |_, _, app| {
                ent_mode_md.update(app, |this, cx| {
                    if this.markdown_engine_preview {
                        this.markdown_engine_preview = false;
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }
                });
            })),
            on_select_engine_mode: Some(Rc::new(move |_, _, app| {
                ent_mode_eng.update(app, |this, cx| {
                    if !this.markdown_engine_preview {
                        this.markdown_engine_preview = true;
                        this.refresh_preview_for_active(cx);
                        cx.notify();
                    }
                });
            })),
        }
    }

    pub(crate) fn build_preview_engine(&self, pkg: &EngineRegistryPackage) -> Arc<dyn DocumentEngine> {
        let bin_slot = self.engine_binary_slot(&pkg.id);
        let ws_root = Arc::clone(&self.active_workspace_root);
        if pkg.id == "typst" {
            return Arc::new(TypstCliEngine::from_shared(bin_slot, ws_root));
        }
        let formats = pkg
            .extensions
            .iter()
            .map(|ext| DocumentFormat::from_path(Path::new(&format!("doc.{ext}"))))
            .collect();
        let descriptor = CliEngineDescriptor {
            id: pkg.id.clone(),
            formats,
            extensions: pkg.extensions.clone(),
            input_mode: match pkg.invocation.input_mode {
                EngineInputMode::Stdin => CliInputMode::Stdin,
                EngineInputMode::TempFile => CliInputMode::TempFile,
            },
            output_kind: match pkg.invocation.output_kind {
                EngineOutputKind::SvgPages => CliOutputKind::SvgPages,
                EngineOutputKind::Pdf => CliOutputKind::Pdf,
                EngineOutputKind::Html => CliOutputKind::Html,
            },
            preview_args: pkg.invocation.preview_args.clone(),
            export_pdf_args: pkg.invocation.export_pdf_args.clone(),
        };
        Arc::new(GenericCliEngine::from_shared(descriptor, bin_slot, ws_root))
    }

}

pub(crate) fn insert_lru_bounded<V>(
    map: &mut std::collections::HashMap<String, V>,
    lru: &mut std::collections::VecDeque<String>,
    key: String,
    value: V,
    max_entries: usize,
) -> Vec<String> {
    lru.retain(|existing| existing != &key);
    lru.push_back(key.clone());
    map.insert(key, value);
    let mut evicted = Vec::new();
    while lru.len() > max_entries {
        if let Some(oldest) = lru.pop_front() {
            map.remove(&oldest);
            evicted.push(oldest);
        }
    }
    evicted
}
