//! Presentation/application state for the Authoring bounded context.

use crate::authoring::pane_tree::PaneId;
use crate::authoring::preview::{
    MarkdownSegment, PreviewContent, PreviewImageContext, TypstBlockRender,
    extract_remote_image_urls, parse_markdown_segments,
};
use crate::avatars::{AvatarEntry, fetch_remote_image_cached};
use crate::shell::FolioShell;
use folio_authoring::engines::generic_cli::{
    CliEngineDescriptor, CliInputMode, CliOutputKind, GenericCliEngine,
};
use folio_authoring::engines::pdf_rasterizer::{
    TempPdfFile, inspect_pdf_metadata, rasterize_pdf_page_png,
};
use folio_authoring::typst::{
    TypstCliEngine, discover_style_template, wrap_chapter_with_style,
};
use folio_extensions::infrastructure::engine_registry::{
    EngineInputMode, EngineOutputKind, EngineRegistryPackage, find_engine_for_extension,
};
use folio_intelligence::analyzer::default_analyzer;
use folio_kernel::{
    Analyzer as _, DocumentEngine, DocumentFormat, DocumentId, DocumentSnapshot, ExportFormat,
    WorkspaceFileResolver,
};
use folio_settings::config::{AutoSaveMode, PreviewModePreference};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::{
    ClickEvent, Context, Image, ImageFormat, ScrollHandle, SharedString, Window, point, px,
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
            let resolver = build_typst_resolver(workspace, doc_dir);
            let analyzer_cfg = self.config.analyzer.clone();
            let diags = default_analyzer()
                .analyze(&snapshot, &resolver, &[])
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

    fn spawn_lazy_pdf_preview_compile(
        &mut self,
        doc_id: &DocumentId,
        pkg: &EngineRegistryPackage,
        compiled_snapshot: DocumentSnapshot,
        resolver: Arc<dyn WorkspaceFileResolver>,
        cx: &mut Context<Self>,
    ) {
        let gen_entry = self
            .preview_compile_generation
            .entry(doc_id.clone())
            .or_insert(0);
        *gen_entry += 1;
        let generation = *gen_entry;
        let engine = self.build_preview_engine(pkg);
        let doc_key = doc_id.clone();
        let doc_for_task = doc_id.clone();

        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;

            let outcome = cx
                .background_executor()
                .spawn(async move {
                    match engine.export(&compiled_snapshot, resolver.as_ref(), ExportFormat::Pdf) {
                        Ok(pdf_bytes) => {
                            let pdf = Arc::new(
                                TempPdfFile::from_bytes(&pdf_bytes)
                                    .map_err(|e| (e.to_string(), Vec::new()))?,
                            );
                            let meta = inspect_pdf_metadata(pdf.path())
                                .map_err(|e| (e.to_string(), Vec::new()))?;
                            Ok((pdf, meta))
                        }
                        Err(err) => {
                            let diags = engine
                                .compile(&compiled_snapshot, resolver.as_ref())
                                .map(|c| c.diagnostics().to_vec())
                                .unwrap_or_default();
                            Err((err.to_string(), diags))
                        }
                    }
                })
                .await;

            let _ = this.update(cx, |shell, cx| {
                if shell.preview_compile_generation.get(&doc_for_task).copied() != Some(generation)
                {
                    return;
                }
                let is_active = shell.active_doc().as_ref() == Some(&doc_for_task);
                match outcome {
                    Ok((pdf, meta)) => {
                        Arc::make_mut(&mut shell.preview_pdf_cache)
                            .retain(|(id, _), _| id != &doc_for_task);
                        shell.preview_pdf_lru.retain(|(id, _)| id != &doc_for_task);
                        shell
                            .preview_pdf_in_flight
                            .retain(|(id, _)| id != &doc_for_task);
                        shell.preview_pdf_failed.retain(|(id, _)| id != &doc_for_task);

                        let content = PreviewContent::LazyPdf {
                            doc_id: doc_for_task.clone(),
                            pdf,
                            page_count: meta.page_count,
                            width_pt: meta.width_pt,
                            height_pt: meta.height_pt,
                        };
                        shell.doc_previews.insert(doc_for_task.clone(), content.clone());
                        if is_active {
                            shell.preview = content;
                            shell.diagnostics.clear();
                            shell.sync_all_editor_diagnostics(cx);
                        }
                        shell.request_editor_preview_pages(
                            &doc_for_task,
                            0..meta.page_count.min(2),
                            cx,
                        );
                    }
                    Err((err_msg, diags)) => {
                        let detail = diags
                            .first()
                            .map_or(err_msg, |d| shell.t(d.message()).to_string());
                        let err_content = PreviewContent::Error {
                            summary: "Preview could not be rendered".to_owned(),
                            detail,
                        };
                        shell
                            .doc_previews
                            .insert(doc_for_task.clone(), err_content.clone());
                        if is_active {
                            shell.preview = err_content;
                            shell.diagnostics = diags;
                            shell.sync_all_editor_diagnostics(cx);
                        }
                    }
                }
                cx.notify();
            });
        });

        self.preview_compile_tasks.insert(doc_key, task);
    }

    pub(crate) fn request_editor_preview_pages(
        &mut self,
        doc_id: &DocumentId,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) {
        const MAX_CONCURRENT_RASTERS: usize = 2;
        const MIN_CACHED_PAGES: usize = 24;

        let Some(PreviewContent::LazyPdf {
            pdf, page_count, ..
        }) = self.doc_previews.get(doc_id).cloned()
        else {
            return;
        };
        if page_count == 0 {
            return;
        }
        let generation = self
            .preview_compile_generation
            .get(doc_id)
            .copied()
            .unwrap_or(0);
        let start = range.start.saturating_sub(1);
        let end = (range.end + 1).min(page_count);
        self.preview_pdf_last_span = end.saturating_sub(start);
        let dpi = ((u32::from(self.preview_zoom_pct.max(50)) * 144) / 100).clamp(72, 288) as u16;

        for idx in start..end {
            if self.preview_pdf_in_flight.len() >= MAX_CONCURRENT_RASTERS {
                break;
            }
            let key = (doc_id.clone(), idx);
            if self.preview_pdf_cache.contains_key(&key)
                || self.preview_pdf_in_flight.contains(&key)
                || self.preview_pdf_failed.contains(&key)
            {
                continue;
            }
            self.preview_pdf_in_flight.insert(key.clone());
            let pdf_ref = Arc::clone(&pdf);
            let doc_for_task = doc_id.clone();
            cx.spawn(async move |this, cx| {
                let png_res = cx
                    .background_executor()
                    .spawn(async move { rasterize_pdf_page_png(pdf_ref.path(), idx, dpi) })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.preview_compile_generation.get(&doc_for_task).copied()
                        != Some(generation)
                    {
                        return;
                    }
                    shell.preview_pdf_in_flight.remove(&key);
                    if let Ok(png) = png_res {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
                        let cache = Arc::make_mut(&mut shell.preview_pdf_cache);
                        shell.preview_pdf_lru.retain(|k| k != &key);
                        shell.preview_pdf_lru.push_back(key.clone());
                        cache.insert(key, image);
                        let max_pages =
                            MIN_CACHED_PAGES.max(shell.preview_pdf_last_span.saturating_add(8));
                        while shell.preview_pdf_lru.len() > max_pages {
                            if let Some(oldest) = shell.preview_pdf_lru.pop_front() {
                                cache.remove(&oldest);
                            }
                        }
                        cx.notify();
                    } else {
                        shell.preview_pdf_failed.insert(key);
                    }
                });
            })
            .detach();
        }
    }

    pub(crate) fn toggle_preview(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.preview.mode == PreviewModePreference::IndependentTabs {
            self.open_preview_tab_for_focused(window, cx);
        } else {
            self.preview_open = !self.preview_open;
            cx.notify();
        }
    }

    pub(crate) fn sync_preview_scroll(&mut self, cx: &mut Context<Self>) {
        const EPSILON: f64 = 0.005;
        const ECHO_GUARD: std::time::Duration = std::time::Duration::from_millis(160);

        if !self.config.preview.sync_scroll
            || self.config.preview.mode != PreviewModePreference::FollowFocus
            || !self.preview_open
            || self.active_doc().is_none()
            || self.settings_open
        {
            return;
        }
        let Some(focused_editor) = self.focused_editor().cloned() else {
            return;
        };
        let (editor_y, editor_max) = {
            let state = focused_editor.read(cx);
            let viewport_h = state
                .visible_row_range()
                .zip(state.line_height())
                .map_or_else(
                    || f64::from(f32::from(self.preview_scroll.bounds().size.height)),
                    |(range, lh)| {
                        #[expect(clippy::cast_precision_loss)]
                        let rows = range.len() as f64;
                        rows * f64::from(f32::from(lh))
                    },
                );
            let content_h = state.content_height_f64();
            let max_scroll = (content_h - viewport_h).max(0.0);
            (-state.scroll_y_f64(), max_scroll)
        };
        let preview_y = f64::from(f32::from(-self.preview_scroll.offset().y));
        let preview_max = f64::from(f32::from(self.preview_scroll.max_offset().y)).max(0.0);

        if editor_max <= 1.0 && preview_max <= 1.0 {
            return;
        }

        let now = std::time::Instant::now();
        let editor_ratio = if editor_max > 1.0 {
            (editor_y / editor_max).clamp(0.0, 1.0)
        } else {
            self.last_editor_scroll_ratio
        };
        let preview_ratio = if preview_max > 1.0 {
            (preview_y / preview_max).clamp(0.0, 1.0)
        } else {
            self.last_preview_scroll_ratio
        };

        let editor_guarded = self
            .ignore_editor_sync_until
            .is_some_and(|until| now < until);
        let preview_guarded = self
            .ignore_preview_sync_until
            .is_some_and(|until| now < until);

        let editor_moved = (editor_ratio - self.last_editor_scroll_ratio).abs() > EPSILON;
        let preview_moved = (preview_ratio - self.last_preview_scroll_ratio).abs() > EPSILON;

        if preview_moved && !preview_guarded && editor_max > 1.0 {
            let target_y = -(preview_ratio * editor_max);
            focused_editor.update(cx, |state, cx| {
                state.set_scroll_y_f64(target_y, cx);
            });
            self.last_preview_scroll_ratio = preview_ratio;
            self.last_editor_scroll_ratio = preview_ratio;
            self.ignore_editor_sync_until = Some(now + ECHO_GUARD);
        } else if editor_moved && !editor_guarded && preview_max > 1.0 {
            let target_y = -(editor_ratio * preview_max);
            #[expect(clippy::cast_possible_truncation)]
            let target_px = px(target_y as f32);
            self.preview_scroll.set_offset(point(px(0.0), target_px));
            self.last_editor_scroll_ratio = editor_ratio;
            self.last_preview_scroll_ratio = editor_ratio;
            self.ignore_preview_sync_until = Some(now + ECHO_GUARD);
            cx.notify();
        } else {
            // Absorb stale/clamped echo while cooldown is active without bouncing back.
            if editor_guarded && editor_moved {
                self.last_editor_scroll_ratio = editor_ratio;
            }
            if preview_guarded && preview_moved {
                self.last_preview_scroll_ratio = preview_ratio;
            }
        }
    }

    pub(crate) fn ensure_typst_block_compiled(&mut self, key: String, source: &str, cx: &mut Context<Self>) {
        if self.typst_block_cache.contains_key(&key) {
            return;
        }
        let Some(workspace) = &self.workspace else {
            return;
        };
        let fg = cx.theme().foreground.to_rgb();
        let r = (fg.r.clamp(0.0, 1.0) * 255.0).round();
        let g = (fg.g.clamp(0.0, 1.0) * 255.0).round();
        let b = (fg.b.clamp(0.0, 1.0) * 255.0).round();
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let fg_hex = format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8);

        let font_line = self
            .config
            .preview
            .font_family
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|family| {
                let escaped = family.replace('\\', "\\\\").replace('"', "\\\"");
                format!("font: \"{escaped}\", ")
            })
            .unwrap_or_default();
        let wrapped = format!(
            "#set page(width: 720pt, height: auto, margin: (x: 0pt, y: 4pt), fill: none)\n#set text({font_line}fill: rgb(\"{fg_hex}\"))\n{source}\n"
        );
        let active_doc = self.active_doc();
        let doc_dir = active_doc
            .as_ref()
            .and_then(|id| workspace.buffer(id))
            .and_then(|buf| buf.path().parent().map(Path::to_path_buf));
        let resolver = build_typst_resolver(workspace, doc_dir);
        let snapshot = DocumentSnapshot::new(
            DocumentId::new("__folio_inline__"),
            PathBuf::from("__folio_inline__.typ"),
            DocumentFormat::TYPST,
            0,
            wrapped,
        );

        let evicted = insert_lru_bounded(
            Arc::make_mut(&mut self.typst_block_cache),
            &mut self.typst_block_lru,
            key.clone(),
            TypstBlockRender::Loading,
            96,
        );
        let _ = evicted;

        let typst_bin = self.engine_binary_slot("typst");
        let ws_root_shared = Arc::clone(&self.active_workspace_root);
        let task = cx.background_executor().spawn(async move {
            let engine = TypstCliEngine::from_shared(typst_bin, ws_root_shared);
            match engine.compile(&snapshot, &resolver) {
                Ok(compiled) => {
                    if let Some(page) = compiled.pages().first()
                        && let folio_kernel::RenderedContent::Svg(svg) = page.content()
                    {
                        Ok(Arc::new(gpui_kit::Image::from_bytes(
                            gpui_kit::ImageFormat::Svg,
                            svg.as_bytes().to_vec(),
                        )))
                    } else if let Some(first_diag) = compiled.diagnostics().first() {
                        Err(Ok(first_diag.message().clone()))
                    } else {
                        Err(Err("Typst produced no pages".to_owned()))
                    }
                }
                Err(err) => Err(Err(err.to_string())),
            }
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                let entry = match result {
                    Ok(image) => TypstBlockRender::Rendered(image),
                    Err(Ok(msg)) => TypstBlockRender::Error(shell.t(&msg)),
                    Err(Err(text)) => TypstBlockRender::Error(SharedString::from(text)),
                };
                let _ = insert_lru_bounded(
                    Arc::make_mut(&mut shell.typst_block_cache),
                    &mut shell.typst_block_lru,
                    key,
                    entry,
                    96,
                );
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn ensure_markdown_image_loaded(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.markdown_image_cache.contains_key(url) {
            return;
        }
        let key = url.to_owned();
        let _ = insert_lru_bounded(
            &mut self.markdown_image_cache,
            &mut self.markdown_image_lru,
            key.clone(),
            AvatarEntry::Loading,
            64,
        );
        let fetch_url = key.clone();
        let task = cx
            .background_executor()
            .spawn(async move { fetch_remote_image_cached(&fetch_url) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                let entry = match result {
                    Some(img) => {
                        Arc::make_mut(&mut shell.markdown_remote_images)
                            .insert(key.clone(), Arc::clone(&img));
                        AvatarEntry::Loaded(img)
                    }
                    None => AvatarEntry::Missing,
                };
                let evicted = insert_lru_bounded(
                    &mut shell.markdown_image_cache,
                    &mut shell.markdown_image_lru,
                    key,
                    entry,
                    64,
                );
                if !evicted.is_empty() {
                    let remote = Arc::make_mut(&mut shell.markdown_remote_images);
                    for old_key in evicted {
                        remote.remove(&old_key);
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
