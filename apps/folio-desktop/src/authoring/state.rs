//! Presentation/application state for the Authoring bounded context.

use crate::authoring::file_tree::FileTree;
use crate::authoring::pane_tree::{DropPlacement, PaneId, PaneTab, SplitAxis};
use crate::authoring::pdf_studio::{PDF_TOC_SENTINEL, PdfBundleEntry};
use crate::authoring::preview::{
    MarkdownSegment, PreviewContent, TypstBlockRender, extract_remote_image_urls,
    parse_markdown_segments,
};
use crate::authoring::project_search::search_workspace;
use crate::avatars::{AvatarEntry, fetch_remote_image_cached};
use crate::icons::icon_theme_svg_element;
use crate::shell::{FolioShell, SidebarMode};
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::infrastructure::skills::discover_skills;
use folio_agent::infrastructure::threads::detect_external_agents;
use folio_authoring::runtime::RuntimeCommand;
use folio_authoring::typst::{
    BundleInputFile, BundleItem, CalloutStyle, HeadingStyle, MarginPreset, PageOrientation,
    PaperSize, PdfBundleConfig, StyleCapabilities, TypstEngine, compile_bundle_items,
    discover_entry_typ, discover_style_template, export_bundle_items_pdf, inspect_style_typ,
    parse_entry_typ, parse_style_typ, update_entry_typ, update_style_typ,
};
use folio_authoring::workspace::{Workspace, WorkspaceEvent, WorkspaceWatcher, scaffold_project};
use folio_intelligence::analyzer::default_analyzer;
use folio_kernel::{
    Analyzer as _, DocumentEngine as _, DocumentFormat, DocumentId, DocumentSnapshot, Severity,
    WorkspaceFileResolver,
};
use folio_settings::config::{AutoSaveMode, PdfProjectConfig, PreviewModePreference};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::{GitCliProvider, VcsProvider, layout_graph};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::{EditorState, InputEvent};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::gpui::{
    AppContext as _, ClickEvent, Context, Entity, Focusable as _, Image, ImageFormat,
    IntoElement, KeyDownEvent, ParentElement as _, PathPromptOptions, Render, SharedString,
    Styled as _, Subscription, Window, div, point, px,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) struct PaneEditor {
    pub(crate) doc_id: Option<DocumentId>,
    pub(crate) editor: Entity<EditorState>,
    pub(crate) _sub: Subscription,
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

impl FolioShell {
    pub(crate) fn refresh_preview_for_active(&mut self, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
            return;
        };
        self.refresh_preview_for_doc(&doc_id, cx);
    }

    pub(crate) fn refresh_preview_for_doc(&mut self, doc_id: &DocumentId, cx: &mut Context<Self>) {
        let is_active = self.active_doc().as_ref() == Some(doc_id);
        let Some(workspace) = &self.workspace else {
            if is_active {
                self.preview = PreviewContent::Empty;
                self.diagnostics.clear();
            }
            return;
        };
        let Some(snapshot) = workspace.snapshot(doc_id) else {
            if is_active {
                self.preview = PreviewContent::Empty;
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

        if snapshot.format() == &DocumentFormat::TYPST {
            let existing_pages = self
                .doc_previews
                .get(doc_id)
                .is_some_and(|p| matches!(p, PreviewContent::Pages(_)));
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
            let _ = self.runtime_handle.try_send(RuntimeCommand::Compile {
                document: snapshot,
                resolver,
            });
            return;
        }

        self.doc_previews
            .insert(doc_id.clone(), PreviewContent::Unsupported);
        if is_active {
            self.preview = PreviewContent::Unsupported;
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
            cx.notify();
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

    pub(crate) fn toggle_file_find(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.file_find_open = !self.file_find_open;
        if self.file_find_open {
            let placeholder = self.t(&LocalizedMessage::new(keys::EDITOR_FIND_PLACEHOLDER));
            self.file_find_input.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
                state.focus_handle(cx).focus(window, cx);
            });
        } else {
            self.file_find_query.clear();
        }
        cx.notify();
    }

    pub(crate) fn close_file_find(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.file_find_open = false;
        self.file_find_query.clear();
        cx.notify();
    }

    pub(crate) fn on_file_find_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.file_find_open = false;
            self.file_find_query.clear();
            cx.notify();
        }
    }

    pub(crate) fn count_file_find_matches(&self) -> usize {
        let needle = self.file_find_query.trim().to_lowercase();
        if needle.is_empty() {
            return 0;
        }
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .map_or(0, |buf| buf.text().to_lowercase().matches(&needle).count())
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

    pub(crate) fn open_new_project_modal(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.app_menu_open = false;
        self.new_project_open = true;
        self.new_project_error = None;
        let placeholder = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_NAME_PLACEHOLDER));
        self.new_project_name_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_new_project_modal(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.new_project_open = false;
        self.new_project_error = None;
        cx.notify();
    }

    pub(crate) fn on_new_project_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.new_project_open = false;
            self.new_project_error = None;
            cx.notify();
        }
    }

    pub(crate) fn browse_new_project_dir(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t(&LocalizedMessage::new(keys::PROJECT_NEW_LOCATION))),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |shell, cx| {
                    shell.new_project_parent_dir = dir;
                    shell.new_project_error = None;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn create_new_project(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_project_name_input.read(cx).value().to_string();
        let Some(template) = self.template_registry.find(&self.new_project_template_id) else {
            return;
        };
        match scaffold_project(
            &self.new_project_parent_dir,
            &name,
            template,
            self.new_project_init_git,
        ) {
            Ok(result) => {
                self.new_project_open = false;
                self.new_project_error = None;
                self.new_project_name_input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
                self.load_workspace(&result.root, window, cx);
                self.open_document_path(&result.entry_file, window, cx);
            }
            Err(err) => {
                self.new_project_error = Some(err.to_string());
                cx.notify();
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

        Arc::make_mut(&mut self.typst_block_cache).insert(key.clone(), TypstBlockRender::Loading);

        let task = cx.background_executor().spawn(async move {
            let engine = TypstEngine::new();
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
                Arc::make_mut(&mut shell.typst_block_cache).insert(key, entry);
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
        self.markdown_image_cache
            .insert(key.clone(), AvatarEntry::Loading);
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
                shell.markdown_image_cache.insert(key, entry);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn open_pdf_studio(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let manifest = PdfProjectConfig::load_for_workspace(ws.root()).unwrap_or_default();
        let style_template = discover_style_template(ws.root(), manifest.style_template.as_deref());
        let (ordered, entry_typ, include_toc) =
            Self::build_pdf_studio_entries(ws, &manifest, style_template.as_ref());

        self.pdf_studio.entries = ordered;
        self.pdf_studio.style_template.clone_from(&style_template);
        self.pdf_studio.style_caps = style_template
            .as_deref()
            .and_then(|rel| {
                let id = DocumentId::from_path(rel);
                ws.buffer(&id)
                    .map(folio_authoring::workspace::DocumentBuffer::text)
                    .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok())
            })
            .map_or_else(StyleCapabilities::all, |src| inspect_style_typ(&src));
        self.pdf_studio.entry_typ = entry_typ;
        let mut config =
            Self::bundle_config_from_manifest(ws, &manifest, style_template.as_deref());
        config.include_toc = include_toc;
        self.pdf_studio.config = config;
        self.pdf_studio.open = true;
        self.pdf_studio.status_note = None;
        self.settings_open = false;
        self.app_menu_open = false;
        self.active_diff = None;
        self.selected_commit = None;
        self.recompile_pdf_studio(cx);
        cx.notify();
    }

    pub(crate) fn build_pdf_studio_entries(
        ws: &Workspace,
        manifest: &PdfProjectConfig,
        style_template: Option<&PathBuf>,
    ) -> (Vec<PdfBundleEntry>, Option<PathBuf>, bool) {
        let mut by_path: HashMap<PathBuf, bool> = HashMap::new();
        for entry in ws.entries() {
            if entry.format() == &DocumentFormat::TYPST {
                by_path.insert(entry.relative_path().to_path_buf(), false);
            }
        }

        let is_pandoc_template = |rel: &Path, is_md: bool| {
            !is_md
                && (rel
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("template")
                    || std::fs::read_to_string(ws.root().join(rel))
                        .is_ok_and(|src| src.contains("$body$") || src.contains("$for(")))
        };

        by_path
            .retain(|rel, is_md| !is_pandoc_template(rel, *is_md) && style_template != Some(rel));

        let candidate_entry = discover_entry_typ(ws.root());
        let has_chapter_files = candidate_entry
            .as_ref()
            .is_some_and(|entry_rel| by_path.keys().any(|rel| rel != entry_rel));
        let entry_typ = candidate_entry.filter(|_| has_chapter_files);
        if let Some(entry_rel) = &entry_typ {
            by_path.remove(entry_rel);
        }

        let entry_parsed = entry_typ.as_ref().and_then(|entry_rel| {
            let entry_id = DocumentId::from_path(entry_rel);
            let src = ws
                .buffer(&entry_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(ws.root().join(entry_rel)).ok())?;
            Some(parse_entry_typ(&src, entry_rel))
        });

        let has_entry_includes = entry_parsed
            .as_ref()
            .is_some_and(|parsed| !parsed.includes.is_empty());
        let has_saved_order = !manifest.files.is_empty() || has_entry_includes;

        let mut ordered = Vec::new();
        let mut toc_inserted = false;
        let mut include_toc = manifest.include_toc;
        if let Some(parsed) = &entry_parsed
            && !parsed.includes.is_empty()
        {
            include_toc = parsed.include_toc;
            toc_inserted = Self::push_entries_from_parsed(parsed, &mut by_path, &mut ordered);
        } else {
            for saved_rel in &manifest.files {
                if saved_rel == PDF_TOC_SENTINEL {
                    ordered.push(PdfBundleEntry {
                        relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                        included: manifest.include_toc,
                        is_markdown: false,
                        is_toc: true,
                    });
                    toc_inserted = true;
                    continue;
                }
                let rel = PathBuf::from(saved_rel);
                if let Some(is_md) = by_path.remove(&rel) {
                    let included = !is_pandoc_template(&rel, is_md);
                    ordered.push(PdfBundleEntry {
                        relative_path: rel,
                        included,
                        is_markdown: is_md,
                        is_toc: false,
                    });
                }
            }
        }
        let mut remaining: Vec<_> = by_path.into_iter().collect();
        remaining.sort_by(|a, b| a.0.cmp(&b.0));
        for (rel, is_md) in remaining {
            let included = !has_saved_order && !is_pandoc_template(&rel, is_md);
            ordered.push(PdfBundleEntry {
                relative_path: rel,
                included,
                is_markdown: is_md,
                is_toc: false,
            });
        }
        if !toc_inserted {
            let pos = usize::from(!ordered.is_empty());
            ordered.insert(
                pos,
                PdfBundleEntry {
                    relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                    included: include_toc,
                    is_markdown: false,
                    is_toc: true,
                },
            );
        }

        (ordered, entry_typ, include_toc)
    }

    pub(crate) fn push_entries_from_parsed(
        parsed: &folio_authoring::typst::ParsedEntryTyp,
        by_path: &mut HashMap<PathBuf, bool>,
        ordered: &mut Vec<PdfBundleEntry>,
    ) -> bool {
        let mut toc_inserted = false;
        for (idx, inc_rel) in parsed.includes.iter().enumerate() {
            if parsed.include_toc && !toc_inserted && idx == parsed.toc_position {
                ordered.push(PdfBundleEntry {
                    relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                    included: true,
                    is_markdown: false,
                    is_toc: true,
                });
                toc_inserted = true;
            }
            if let Some(is_md) = by_path.remove(inc_rel) {
                ordered.push(PdfBundleEntry {
                    relative_path: inc_rel.clone(),
                    included: true,
                    is_markdown: is_md,
                    is_toc: false,
                });
            }
        }
        if parsed.include_toc && !toc_inserted {
            ordered.push(PdfBundleEntry {
                relative_path: PathBuf::from(PDF_TOC_SENTINEL),
                included: true,
                is_markdown: false,
                is_toc: true,
            });
            toc_inserted = true;
        }
        toc_inserted
    }

    pub(crate) fn bundle_config_from_manifest(
        ws: &Workspace,
        manifest: &PdfProjectConfig,
        style_template: Option<&Path>,
    ) -> PdfBundleConfig {
        let mut config = PdfBundleConfig {
            paper: match manifest.paper.as_str() {
                "letter" => PaperSize::Letter,
                "legal" => PaperSize::Legal,
                _ => PaperSize::A4,
            },
            orientation: match manifest.orientation.as_str() {
                "landscape" => PageOrientation::Landscape,
                _ => PageOrientation::Portrait,
            },
            margin: match manifest.margin.as_str() {
                "narrow" => MarginPreset::Narrow,
                "wide" => MarginPreset::Wide,
                _ => MarginPreset::Normal,
            },
            page_break_between_files: manifest.page_break_between_files,
            show_page_numbers: manifest.show_page_numbers,
            include_toc: manifest.include_toc,
            font_family: manifest.font_family.clone(),
            font_size_tenths: manifest.font_size_tenths,
            leading_hundredths: manifest.leading_hundredths,
            justify: manifest.justify,
            accent_color: manifest.accent_color.clone(),
            text_color: manifest.text_color.clone(),
            heading_style: HeadingStyle::parse(&manifest.heading_style),
            callout_style: CalloutStyle::parse(&manifest.callout_style),
            show_header: manifest.show_header,
        };
        if let Some(style_rel) = style_template {
            let style_id = DocumentId::from_path(style_rel);
            let style_src = ws
                .buffer(&style_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(ws.root().join(style_rel)).ok());
            if let Some(src) = style_src {
                parse_style_typ(&src, &mut config);
            }
        }
        config
    }

    pub(crate) fn close_pdf_studio(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pdf_studio.open = false;
        let paths_to_sync: Vec<PathBuf> = [
            self.pdf_studio.style_template.clone(),
            self.pdf_studio.entry_typ.clone(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(ws) = &self.workspace {
            self.syncing_editor = true;
            for rel in paths_to_sync {
                let doc_id = DocumentId::from_path(&rel);
                if let Some(text) = ws
                    .buffer(&doc_id)
                    .map(folio_authoring::workspace::DocumentBuffer::text)
                    .or_else(|| std::fs::read_to_string(ws.root().join(&rel)).ok())
                {
                    for pe in self.pane_editors.values() {
                        if pe.doc_id.as_ref() == Some(&doc_id) {
                            pe.editor.update(cx, |state, cx| {
                                state.set_value(&text, window, cx);
                            });
                        }
                    }
                }
            }
            self.syncing_editor = false;
        }
        cx.notify();
    }

    pub(crate) fn create_main_typ_for_pdf_studio(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let target_rel = if ws.root().join("typst").is_dir() {
            PathBuf::from("typst/main.typ")
        } else {
            PathBuf::from("main.typ")
        };
        let target_abs = ws.root().join(&target_rel);
        if !target_abs.exists() {
            if let Some(parent) = target_abs.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let title = ws.root().file_name().map_or_else(
                || "Document".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let starter = format!(
                "#set heading(numbering: \"1.\")\n\n= {title}\n\nStart writing your Typst document here.\n"
            );
            if std::fs::write(&target_abs, starter).is_err() {
                return;
            }
        }
        let _ = ws.refresh_index();
        let entries = ws
            .entries()
            .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
            .chain(
                ws.asset_paths()
                    .map(|path| (DocumentId::from_path(path), path.clone())),
            );
        let tree = FileTree::from_entries(entries);
        self.expanded_dirs = tree.all_dir_paths();
        self.file_tree = tree;
        self.open_document_path(&target_rel, window, cx);
        self.open_pdf_studio(&ClickEvent::default(), window, cx);
    }

    pub(crate) fn persist_pdf_studio(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let cfg = PdfProjectConfig {
            files: self
                .pdf_studio
                .entries
                .iter()
                .filter(|e| e.included)
                .map(|e| e.relative_path.to_string_lossy().into_owned())
                .collect(),
            paper: match self.pdf_studio.config.paper {
                PaperSize::A4 => "a4",
                PaperSize::Letter => "letter",
                PaperSize::Legal => "legal",
            }
            .to_owned(),
            orientation: match self.pdf_studio.config.orientation {
                PageOrientation::Portrait => "portrait",
                PageOrientation::Landscape => "landscape",
            }
            .to_owned(),
            margin: match self.pdf_studio.config.margin {
                MarginPreset::Normal => "normal",
                MarginPreset::Narrow => "narrow",
                MarginPreset::Wide => "wide",
            }
            .to_owned(),
            page_break_between_files: self.pdf_studio.config.page_break_between_files,
            show_page_numbers: self.pdf_studio.config.show_page_numbers,
            include_toc: self.pdf_studio.config.include_toc,
            font_family: self.pdf_studio.config.font_family.clone(),
            font_size_tenths: self.pdf_studio.config.font_size_tenths,
            style_template: self
                .pdf_studio
                .style_template
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            leading_hundredths: self.pdf_studio.config.leading_hundredths,
            justify: self.pdf_studio.config.justify,
            accent_color: self.pdf_studio.config.accent_color.clone(),
            text_color: self.pdf_studio.config.text_color.clone(),
            heading_style: self.pdf_studio.config.heading_style.as_str().to_owned(),
            callout_style: self.pdf_studio.config.callout_style.as_str().to_owned(),
            show_header: self.pdf_studio.config.show_header,
        };
        let _ = cfg.save_for_workspace(ws.root());
        self.sync_pdf_studio_templates();
    }

    pub(crate) fn sync_pdf_studio_templates(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };

        if let Some(style_rel) = &self.pdf_studio.style_template {
            let style_abs = ws.root().join(style_rel);
            let style_id = DocumentId::from_path(style_rel);
            let existing = ws
                .buffer(&style_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(&style_abs).ok());
            if let Some(src) = existing {
                let updated = update_style_typ(&src, &self.pdf_studio.config);
                if updated != src {
                    let _ = std::fs::write(&style_abs, &updated);
                    if let Some(buffer) = ws.buffer_mut(&style_id) {
                        buffer.set_text(&updated);
                        buffer.mark_saved();
                    }
                }
            }
        }

        if let Some(entry_rel) = &self.pdf_studio.entry_typ {
            let entry_abs = ws.root().join(entry_rel);
            let entry_id = DocumentId::from_path(entry_rel);
            let existing = ws
                .buffer(&entry_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(&entry_abs).ok());
            if let Some(src) = existing {
                let mut ordered_includes = Vec::new();
                let mut toc_position = 0usize;
                let mut saw_toc = false;
                for entry in &self.pdf_studio.entries {
                    if entry.is_toc {
                        saw_toc = true;
                        continue;
                    }
                    if entry.included {
                        if !saw_toc {
                            toc_position += 1;
                        }
                        ordered_includes.push(entry.relative_path.clone());
                    }
                }
                let updated = update_entry_typ(
                    &src,
                    entry_rel,
                    &ordered_includes,
                    self.pdf_studio.config.include_toc,
                    toc_position,
                    self.pdf_studio.config.page_break_between_files,
                );
                if updated != src {
                    let _ = std::fs::write(&entry_abs, &updated);
                    if let Some(buffer) = ws.buffer_mut(&entry_id) {
                        buffer.set_text(&updated);
                        buffer.mark_saved();
                    }
                }
            }
        }
    }

    pub(crate) fn collect_pdf_bundle_items(&self) -> Vec<BundleItem> {
        let Some(ws) = &self.workspace else {
            return Vec::new();
        };
        if let Some(entry_rel) = &self.pdf_studio.entry_typ {
            let doc_id = DocumentId::from_path(entry_rel);
            if let Some(content) = ws
                .buffer(&doc_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
                .or_else(|| std::fs::read_to_string(ws.root().join(entry_rel)).ok())
            {
                return vec![BundleItem::File(BundleInputFile {
                    relative_path: entry_rel.clone(),
                    content,
                    is_markdown: false,
                })];
            }
        }
        self.pdf_studio
            .entries
            .iter()
            .filter(|entry| entry.included)
            .filter_map(|entry| {
                if entry.is_toc {
                    return Some(BundleItem::TableOfContents);
                }
                let doc_id = DocumentId::from_path(&entry.relative_path);
                let content = ws
                    .buffer(&doc_id)
                    .map(folio_authoring::workspace::DocumentBuffer::text)
                    .or_else(|| {
                        std::fs::read_to_string(ws.root().join(&entry.relative_path)).ok()
                    })?;
                Some(BundleItem::File(BundleInputFile {
                    relative_path: entry.relative_path.clone(),
                    content,
                    is_markdown: entry.is_markdown,
                }))
            })
            .collect()
    }

    pub(crate) fn recompile_pdf_studio(&mut self, cx: &mut Context<Self>) {
        self.persist_pdf_studio();
        self.pdf_studio.generation += 1;
        let generation = self.pdf_studio.generation;

        let Some(ws) = &self.workspace else {
            return;
        };
        let items = self.collect_pdf_bundle_items();
        if items.is_empty() {
            self.pdf_studio.debounce_task = None;
            self.pdf_studio.document = None;
            self.pdf_studio.page_count = 0;
            self.pdf_studio.clear_page_cache();
            self.pdf_studio.error = None;
            self.pdf_studio.compiling = false;
            cx.notify();
            return;
        }
        let resolver = build_typst_resolver(ws, None);
        let config = self.pdf_studio.config.clone();
        self.pdf_studio.compiling = true;
        self.pdf_studio.error = None;

        self.pdf_studio.debounce_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(120))
                .await;

            let result = cx
                .background_executor()
                .spawn(async move { compile_bundle_items(&items, &config, &resolver) })
                .await;

            let _ = this.update(cx, |shell, cx| {
                if shell.pdf_studio.generation != generation {
                    return;
                }
                shell.pdf_studio.compiling = false;
                shell.pdf_studio.clear_page_cache();
                match result {
                    Ok(doc) => {
                        let count = doc.page_count();
                        if count == 0 && !doc.diagnostics.is_empty() {
                            let error_diags: Vec<_> = doc
                                .diagnostics
                                .iter()
                                .filter(|d| d.severity() == Severity::Error)
                                .collect();
                            let source_diags: Vec<_> = if error_diags.is_empty() {
                                doc.diagnostics.iter().collect()
                            } else {
                                error_diags
                            };
                            let msgs: Vec<String> = source_diags
                                .into_iter()
                                .take(5)
                                .map(|d| {
                                    let base = shell.t(d.message()).to_string();
                                    let offset = d.span().start();
                                    if offset > 0 && offset <= doc.typst_source.len() {
                                        let prefix = &doc.typst_source[..offset];
                                        let line_no =
                                            prefix.bytes().filter(|&b| b == b'\n').count() + 1;
                                        let snippet = doc
                                            .typst_source
                                            .lines()
                                            .nth(line_no.saturating_sub(1))
                                            .unwrap_or("")
                                            .trim();
                                        format!("L{line_no}: {base} — {snippet}")
                                    } else {
                                        base
                                    }
                                })
                                .collect();
                            shell.pdf_studio.error = Some(msgs.join("\n"));
                            shell.pdf_studio.document = None;
                            shell.pdf_studio.page_count = 0;
                        } else {
                            shell.pdf_studio.error = None;
                            shell.pdf_studio.page_count = count;
                            shell.pdf_studio.document = Some(Arc::new(doc));
                        }
                    }
                    Err(err) => {
                        shell.pdf_studio.error = Some(err.to_string());
                        shell.pdf_studio.document = None;
                        shell.pdf_studio.page_count = 0;
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn request_pdf_pages(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let Some(doc) = self.pdf_studio.document.clone() else {
            return;
        };
        let total = self.pdf_studio.page_count;
        if total == 0 {
            return;
        }
        let generation = self.pdf_studio.generation;
        let pixel_per_pt = 1.5 * (f32::from(self.pdf_studio.zoom_pct) / 100.0);
        let start = range.start.saturating_sub(1);
        let end = (range.end + 1).min(total);

        for idx in start..end {
            if self.pdf_studio.page_cache.contains_key(&idx)
                || self.pdf_studio.in_flight_pages.contains(&idx)
            {
                continue;
            }
            self.pdf_studio.in_flight_pages.insert(idx);
            let doc_ref = Arc::clone(&doc);
            cx.spawn(async move |this, cx| {
                let png_opt = cx
                    .background_executor()
                    .spawn(async move { doc_ref.render_page_png(idx, pixel_per_pt) })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.pdf_studio.generation != generation {
                        return;
                    }
                    shell.pdf_studio.in_flight_pages.remove(&idx);
                    if let Some(png) = png_opt {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
                        shell.pdf_studio.cache_page(idx, image);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(crate) fn export_pdf_studio(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let items = self.collect_pdf_bundle_items();
        if items.is_empty() {
            return;
        }
        let outputs_dir = ws.root().join("outputs");
        let default_dir = if outputs_dir.is_dir() {
            outputs_dir
        } else {
            ws.root().to_path_buf()
        };
        let default_name = ws.root().file_name().map_or_else(
            || "document.pdf".to_owned(),
            |n| format!("{}.pdf", n.to_string_lossy()),
        );
        let resolver = build_typst_resolver(ws, None);
        let config = self.pdf_studio.config.clone();
        let receiver = cx.prompt_for_new_path(&default_dir, Some(&default_name));

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = receiver.await else {
                return;
            };
            let dest_for_msg = dest.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let engine = TypstEngine::new();
                    let bytes = export_bundle_items_pdf(&engine, &items, &config, &resolver)
                        .map_err(|err| err.to_string())?;
                    std::fs::write(&dest, bytes).map_err(|err| err.to_string())?;
                    Ok::<(), String>(())
                })
                .await;

            let _ = this.update(cx, |shell, cx| {
                match result {
                    Ok(()) => {
                        shell.pdf_studio.error = None;
                        let msg = shell.t(&LocalizedMessage::new(keys::PDF_EXPORT_SUCCESS)
                            .with_arg("path", dest_for_msg.to_string_lossy().into_owned()));
                        shell.pdf_studio.status_note = Some(msg.to_string());
                    }
                    Err(err) => {
                        shell.pdf_studio.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // Required signature for `Context::listener`.
    #[expect(clippy::unused_self)]
    pub(crate) fn prompt_open_folder(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(root) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.load_workspace(&root, window, cx);
            });
        })
        .detach();
    }

    pub(crate) fn load_workspace(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(workspace) = Workspace::open(root) else {
            return;
        };

        let status = GitCliProvider::new().status(workspace.root()).ok();
        self.git_branch = status
            .as_ref()
            .and_then(|s| s.branch().map(ToOwned::to_owned));
        self.git_status = status;
        self.commit_graph = layout_graph(
            GitCliProvider::new()
                .commit_log(workspace.root(), 100)
                .unwrap_or_default(),
        );
        self.selected_commit = None;
        self.active_diff = None;
        self.pane_tree.clear();
        self.pane_editors.clear();
        self.pane_preview_scrolls.clear();
        self.doc_previews.clear();
        self.pending_editor_reloads.clear();
        self.diagnostics.clear();
        self.preview = PreviewContent::Empty;
        self.status_error = None;
        self.pty_sessions.retain(|k, _| {
            !k.starts_with("__bottom_terminal_") && !k.starts_with("__center_terminal_")
        });
        self.bottom_terminals.clear();
        self.active_bottom_terminal = 0;
        self.terminal_zoomed = false;
        self.workspace_watcher = WorkspaceWatcher::watch(workspace.root()).ok();
        self.watcher_task = self.workspace_watcher.as_ref().map(|_| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(300))
                        .await;
                    if this
                        .update(cx, |shell, cx| {
                            shell.poll_workspace_watcher(cx);
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
        let report = inspect_workspace_structure(workspace.root());
        self.migration_banner_visible = !report.is_folio_compliant;
        self.agent_panel.skills = discover_skills(workspace.root());
        self.agent_panel.external_agents =
            detect_external_agents(&self.config.agent.external_agents);
        self.agent_panel
            .thread_store
            .register_workspace(workspace.root());
        self.agent_panel.thread_store.save_default();
        self.agent_panel.attached_files.clear();
        self.workspace = Some(workspace);
        if let Some(ws) = &self.workspace {
            let entries = ws
                .entries()
                .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                .chain(
                    ws.asset_paths()
                        .map(|path| (DocumentId::from_path(path), path.clone())),
                );
            let tree = FileTree::from_entries(entries);
            self.expanded_dirs = tree.all_dir_paths();
            self.file_tree = tree;
        }
        self.sidebar_open = true;

        let first_doc = self.workspace.as_ref().and_then(|ws| {
            ws.entries()
                .next()
                .map(|entry| entry.relative_path().to_path_buf())
        });
        if let Some(rel_path) = first_doc {
            self.open_document_path(&rel_path, window, cx);
        }

        cx.notify();
    }

    pub(crate) fn poll_workspace_watcher(&mut self, cx: &mut Context<Self>) {
        let Some(watcher) = &self.workspace_watcher else {
            return;
        };
        let events: Vec<WorkspaceEvent> = watcher.events().try_iter().collect();
        if events.is_empty() {
            return;
        }

        let mut needs_tree_refresh = false;
        let mut changed_paths = BTreeSet::new();
        for event in events {
            match event {
                WorkspaceEvent::Created(p) | WorkspaceEvent::Removed(p) => {
                    needs_tree_refresh = true;
                    changed_paths.insert(p);
                }
                WorkspaceEvent::Modified(p) => {
                    changed_paths.insert(p);
                }
            }
        }

        let mut reloaded_docs = Vec::new();
        let mut pdf_needs_recompile = false;
        if let Some(ws) = &mut self.workspace {
            if needs_tree_refresh {
                let _ = ws.refresh_index();
                let entries = ws
                    .entries()
                    .map(|entry| (entry.id().clone(), entry.relative_path().to_path_buf()))
                    .chain(
                        ws.asset_paths()
                            .map(|path| (DocumentId::from_path(path), path.clone())),
                    );
                self.file_tree = FileTree::from_entries(entries);
            }

            for rel in &changed_paths {
                let doc_id = DocumentId::from_path(rel);
                if ws.reload_clean_buffer(&doc_id) {
                    reloaded_docs.push(doc_id.clone());
                    self.pending_editor_reloads.insert(doc_id);
                }
                if self.pdf_studio.open && rel.extension().and_then(|e| e.to_str()) == Some("typ") {
                    pdf_needs_recompile = true;
                    if self.pdf_studio.style_template.as_deref() == Some(rel.as_path()) {
                        let style_src = ws
                            .buffer(&DocumentId::from_path(rel))
                            .map(folio_authoring::workspace::DocumentBuffer::text)
                            .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok());
                        if let Some(src) = style_src {
                            self.pdf_studio.style_caps = inspect_style_typ(&src);
                            parse_style_typ(&src, &mut self.pdf_studio.config);
                        }
                    }
                }
            }
        }

        for doc_id in reloaded_docs {
            if self.preview_open {
                self.refresh_preview_for_doc(&doc_id, cx);
            }
        }
        if pdf_needs_recompile {
            self.recompile_pdf_studio(cx);
        }
        self.refresh_git_data(cx);
        cx.notify();
    }

    pub(crate) fn flush_pending_editor_reloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_editor_reloads.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_editor_reloads);
        let Some(ws) = &self.workspace else {
            return;
        };
        self.syncing_editor = true;
        for doc_id in pending {
            if let Some(text) = ws
                .buffer(&doc_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
            {
                for pe in self.pane_editors.values() {
                    if pe.doc_id.as_ref() == Some(&doc_id) {
                        pe.editor.update(cx, |state, cx| {
                            state.set_value(&text, window, cx);
                        });
                    }
                }
            }
        }
        self.syncing_editor = false;
    }

    pub(crate) fn open_document_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let Ok(doc_id) = workspace.open_document(relative_path) else {
            return;
        };
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        let pane_id = self.pane_tree.open_tab(PaneTab::Document(doc_id));
        self.sync_pane_editors(window, cx);
        if let Some(tab) = self.pane_tree.active_tab_of(pane_id).cloned() {
            self.activate_pane_tab(pane_id, &tab, window, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn open_image_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if !workspace.root().join(relative_path).is_file() {
            return;
        }
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        let image_id = DocumentId::from_path(relative_path);
        self.pane_tree.open_tab(PaneTab::Image(image_id));
        self.sync_pane_editors(window, cx);
        cx.notify();
    }

    pub(crate) fn activate_pane_tab(
        &mut self,
        pane_id: PaneId,
        tab: &PaneTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.config.editor.effective_auto_save_mode(),
            AutoSaveMode::OnFocusChange | AutoSaveMode::AfterDelay
        ) {
            self.save_all_dirty_buffers(cx);
        }
        self.active_diff = None;
        self.selected_commit = None;
        self.settings_open = false;
        self.status_error = None;
        self.pane_tree.activate_tab(pane_id, tab);
        self.sync_pane_editors(window, cx);
        if !tab.is_image() {
            self.refresh_preview_for_doc(tab.document_id(), cx);
        }
        cx.notify();
    }

    pub(crate) fn close_pane_tab(
        &mut self,
        pane_id: PaneId,
        tab: &PaneTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tab.is_terminal() {
            self.pty_sessions.remove(tab.document_id().as_str());
        }
        self.pane_tree.close_tab(pane_id, tab);
        self.sync_pane_editors(window, cx);
        if let Some(active) = self.active_doc() {
            self.refresh_preview_for_doc(&active, cx);
        } else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
        }
        cx.notify();
    }

    pub(crate) fn handle_tab_drop(
        &mut self,
        drag: DraggedTab,
        target_pane: PaneId,
        placement: DropPlacement,
        insert_index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_split_target = None;
        let new_pane = self.pane_tree.drop_tab(
            drag.source_pane,
            drag.tab,
            target_pane,
            placement,
            insert_index,
        );
        self.sync_pane_editors(window, cx);
        if let Some(tab) = self.pane_tree.active_tab_of(new_pane).cloned() {
            self.refresh_preview_for_doc(tab.document_id(), cx);
        }
        cx.notify();
    }

    pub(crate) fn split_pane_action(
        &mut self,
        pane_id: PaneId,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(new_pane) = self.pane_tree.split_active(pane_id, axis) {
            self.sync_pane_editors(window, cx);
            if let Some(tab) = self.pane_tree.active_tab_of(new_pane).cloned() {
                self.refresh_preview_for_doc(tab.document_id(), cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn open_preview_tab_for_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc_id) = self.active_doc() else {
            return;
        };
        let preview_tab = PaneTab::Preview(doc_id.clone());
        let focused = self.pane_tree.focused();
        let opened_pane = self.pane_tree.open_tab(preview_tab.clone());
        if Some(opened_pane) == focused {
            // Place the preview side-by-side when opened from the same code pane.
            let _ = self.pane_tree.drop_tab(
                opened_pane,
                preview_tab,
                opened_pane,
                DropPlacement::Right,
                None,
            );
        }
        self.sync_pane_editors(window, cx);
        self.refresh_preview_for_doc(&doc_id, cx);
        cx.notify();
    }

    pub(crate) fn sync_pane_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let valid_ids: BTreeSet<PaneId> = self.pane_tree.pane_ids().into_iter().collect();
        self.pane_editors.retain(|id, _| valid_ids.contains(id));
        self.pane_preview_scrolls
            .retain(|id, _| valid_ids.contains(id));

        for pane_id in valid_ids {
            let active_doc = self
                .pane_tree
                .active_tab_of(pane_id)
                .filter(|tab| tab.is_document())
                .map(|tab| tab.document_id().clone());

            let Some(doc_id) = active_doc else {
                continue;
            };

            let soft_wrap = self.config.editor.soft_wrap;
            self.pane_editors.entry(pane_id).or_insert_with(|| {
                let editor = cx.new(|cx| EditorState::new(window, cx).soft_wrap(soft_wrap));
                let sub = cx.subscribe_in(
                    &editor,
                    window,
                    move |this, entity, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::Change) && !this.syncing_editor {
                            let text = entity.read(cx).value().to_string();
                            this.on_editor_changed(pane_id, &text, window, cx);
                        }
                    },
                );
                PaneEditor {
                    doc_id: None,
                    editor,
                    _sub: sub,
                }
            });

            let needs_load = self
                .pane_editors
                .get(&pane_id)
                .is_some_and(|pe| pe.doc_id.as_ref() != Some(&doc_id));
            if needs_load
                && let Some(workspace) = &self.workspace
                && let Some(buffer) = workspace.buffer(&doc_id)
            {
                let text = buffer.text();
                let format = buffer.format().clone();
                let doc_path = buffer.path().to_path_buf();
                if let Some(pe) = self.pane_editors.get_mut(&pane_id) {
                    self.syncing_editor = true;
                    let text_clone = text.clone();
                    pe.editor.update(cx, |state, cx| {
                        let lang = editor_language_for(&format, Some(&doc_path));
                        state.set_value(text, window, cx);
                        state.set_highlighter(lang, cx);
                    });
                    pe.doc_id = Some(doc_id.clone());
                    self.syncing_editor = false;
                    let abs_path = self
                        .workspace
                        .as_ref()
                        .map(|ws| ws.root().join(doc_id.as_str()));
                    if let Some(path) = abs_path {
                        self.notify_lsp_document(&path, &text_clone, false, cx);
                    }
                    self.sync_all_editor_diagnostics(cx);
                }
            }
        }
    }

    pub(crate) fn toggle_auto_save(&mut self, cx: &mut Context<Self>) {
        let next = if self.config.editor.effective_auto_save_mode() == AutoSaveMode::Off {
            AutoSaveMode::AfterDelay
        } else {
            AutoSaveMode::Off
        };
        self.set_auto_save_mode(next, cx);
    }

    pub(crate) fn set_auto_save_mode(&mut self, next: AutoSaveMode, cx: &mut Context<Self>) {
        self.config.editor.auto_save_mode = next;
        self.config.editor.auto_save = next != AutoSaveMode::Off;
        if next == AutoSaveMode::Off {
            self.autosave_task = None;
        } else {
            self.save_all_dirty_buffers(cx);
        }
        self.persist_config();
        cx.notify();
    }

    pub(crate) fn save_all_dirty_buffers(&mut self, cx: &mut Context<Self>) {
        self.autosave_task = None;
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let dirty_ids = workspace.dirty_document_ids();
        if dirty_ids.is_empty() {
            return;
        }
        let mut saved_any = false;
        let mut first_error = None;
        for doc_id in dirty_ids {
            match workspace.save_document(&doc_id) {
                Ok(()) => saved_any = true,
                Err(err) if first_error.is_none() => first_error = Some(err.to_string()),
                Err(_) => {}
            }
        }
        if let Some(reason) = first_error {
            self.status_error = Some(
                self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED).with_arg("reason", reason))
                    .to_string(),
            );
        } else if saved_any {
            self.status_error = None;
        }
        if saved_any && self.config.git.auto_refresh_on_save {
            self.refresh_git_data(cx);
            self.persist_active_agent_thread();
        }
        cx.notify();
    }

    pub(crate) fn save_active_document(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_doc();
        let (Some(workspace), Some(doc_id)) = (&mut self.workspace, &active) else {
            return;
        };
        match workspace.save_document(doc_id) {
            Ok(()) => {
                self.status_error = None;
                let abs_path = workspace.root().join(doc_id.as_str());
                let text = workspace
                    .buffer(doc_id)
                    .map(folio_authoring::workspace::DocumentBuffer::text)
                    .unwrap_or_default();
                self.notify_lsp_document(&abs_path, &text, true, cx);
            }
            Err(err) => {
                self.status_error = Some(
                    self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED)
                        .with_arg("reason", err.to_string()))
                        .to_string(),
                );
            }
        }
        cx.notify();
    }

    pub(crate) fn active_is_dirty(&self) -> bool {
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .is_some_and(folio_authoring::workspace::DocumentBuffer::is_dirty)
    }

    pub(crate) fn active_format_label(&self) -> Option<String> {
        let active = self.active_doc();
        self.workspace
            .as_ref()
            .zip(active.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .map(|buf| buf.format().as_str().to_owned())
    }

    pub(crate) fn run_project_search(&mut self) {
        let Some(workspace) = &self.workspace else {
            self.search_results.clear();
            return;
        };
        self.search_results = search_workspace(workspace, &self.search_query, 100);
    }

    pub(crate) fn show_search(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::Search {
            self.sidebar_open = false;
        } else {
            let placeholder = self.t(&LocalizedMessage::new(keys::SEARCH_PLACEHOLDER));
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::Search;
            self.search_input.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
                state.focus_handle(cx).focus(window, cx);
            });
            self.run_project_search();
        }
        cx.notify();
    }

    pub(crate) fn toggle_dir(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.expanded_dirs.remove(path) {
            self.expanded_dirs.insert(path.to_path_buf());
        }
        cx.notify();
    }

    pub(crate) fn show_explorer(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer {
            self.sidebar_open = false;
        } else {
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::Explorer;
        }
        cx.notify();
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

