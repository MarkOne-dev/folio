//! Presentation/application state for the Authoring bounded context.

use crate::authoring::file_tree::FileTree;
use crate::authoring::pdf_studio::{DesignPreviewEntry, PDF_TOC_SENTINEL, PdfBundleEntry};
use crate::shell::FolioShell;
use folio_authoring::typst::{
    BundleInputFile, BundleItem, CalloutStyle, HeadingStyle, MarginPreset, PageOrientation,
    PaperSize, PdfBundleConfig, StyleCapabilities, TypstCliEngine, apply_design_slot_in_style,
    compile_bundle_items, discover_entry_typ, discover_style_template, export_bundle_items_pdf,
    inspect_style_typ, parse_active_design_libraries, parse_entry_typ, parse_style_typ,
    prune_missing_preset_imports, toggle_design_library_in_style, update_entry_typ,
    update_style_typ,
};
use folio_extensions::infrastructure::design_registry::{
    DesignLibraryPackage, design_preview_cache_path, download_design_preset_source,
    download_design_sample_source, fetch_design_catalog, prepare_sample_for_insertion,
};
use folio_authoring::workspace::Workspace;
use folio_kernel::{
    DocumentFormat, DocumentId, Severity,
};
use folio_settings::config::PdfProjectConfig;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::gpui::{
    ClickEvent, Context, Image, ImageFormat,
    Window,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::build_typst_resolver;

impl FolioShell {
    pub(crate) fn open_pdf_studio(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let manifest = PdfProjectConfig::load_for_workspace(ws.root()).unwrap_or_default();
        let style_template = discover_style_template(ws.root(), manifest.style_template.as_deref());
        let (ordered, entry_typ, include_toc) =
            Self::build_pdf_studio_entries(ws, &manifest, style_template.as_ref());

        if let Some(rel) = style_template.as_deref() {
            let disk_path = ws.root().join(rel);
            if let Ok(src) = std::fs::read_to_string(&disk_path) {
                let style_dir = disk_path.parent().unwrap_or_else(|| ws.root());
                let pruned = prune_missing_preset_imports(&src, style_dir);
                if pruned != src {
                    let _ = std::fs::write(&disk_path, &pruned);
                }
            }
        }
        self.pdf_studio.entries = ordered;
        let has_tex = self.pdf_studio.entries.iter().any(|e| {
            e.relative_path.extension().and_then(|x| x.to_str()) == Some("tex")
        });
        let has_typ = self.pdf_studio.entries.iter().any(|e| {
            e.relative_path.extension().and_then(|x| x.to_str()) == Some("typ")
        });
        let is_latex_style = style_template.as_deref().is_some_and(|p| {
            matches!(p.extension().and_then(|x| x.to_str()), Some("tex" | "sty"))
        });
        self.pdf_studio.active_engine = if is_latex_style || (has_tex && !has_typ) {
            "latex".to_owned()
        } else {
            "typst".to_owned()
        };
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
        self.pdf_studio.active_design_libs = style_template
            .as_deref()
            .and_then(|rel| {
                let id = DocumentId::from_path(rel);
                ws.buffer(&id)
                    .map(folio_authoring::workspace::DocumentBuffer::text)
                    .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok())
            })
            .map_or_else(std::collections::BTreeSet::new, |src| {
                parse_active_design_libraries(&src)
            });
        self.pdf_studio.design_catalog = self.design_catalog.clone();
        self.pdf_studio.design_refreshing = self.design_refreshing;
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
        if self.design_catalog.is_empty() {
            self.refresh_design_catalog(cx);
        }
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

    #[expect(clippy::too_many_lines)]
    pub(crate) fn recompile_pdf_studio(&mut self, cx: &mut Context<Self>) {
        self.persist_pdf_studio();
        self.pdf_studio.generation += 1;
        let generation = self.pdf_studio.generation;

        let Some(ws) = &self.workspace else {
            return;
        };
        if self.resolved_engine("typst").is_none() {
            self.pdf_studio.debounce_task = None;
            self.pdf_studio.compiling = false;
            self.pdf_studio.document = None;
            self.pdf_studio.page_count = 0;
            self.pdf_studio.clear_page_cache();
            self.pdf_studio.error = Some(
                "Typst engine is not installed. Install it in Settings → Engines."
                    .to_owned(),
            );
            cx.notify();
            return;
        }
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
        let typst_bin = self.engine_binary_slot("typst");
        let ws_root_shared = Arc::clone(&self.active_workspace_root);
        self.pdf_studio.compiling = true;
        self.pdf_studio.error = None;

        self.pdf_studio.debounce_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;

            let (result, elapsed_ms) = cx
                .background_executor()
                .spawn(async move {
                    let started = std::time::Instant::now();
                    let engine = TypstCliEngine::from_shared(typst_bin, ws_root_shared);
                    let res = compile_bundle_items(&engine, &items, &config, &resolver);
                    #[expect(clippy::cast_possible_truncation)]
                    let ms = started.elapsed().as_millis().max(1) as u64;
                    (res, ms)
                })
                .await;

            let _ = this.update(cx, |shell, cx| {
                if shell.pdf_studio.generation != generation {
                    return;
                }
                shell.pdf_studio.compiling = false;
                shell.pdf_studio.compile_history_ms.push(elapsed_ms);
                if shell.pdf_studio.compile_history_ms.len() > 12 {
                    shell.pdf_studio.compile_history_ms.remove(0);
                }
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
                            let zoom_pct = shell.pdf_studio.zoom_pct;
                            for idx in 0..count.min(24) {
                                if let Some(svg) = doc.render_page_svg(idx) {
                                    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg));
                                    shell.pdf_studio.cache_page(idx, zoom_pct, image);
                                }
                            }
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
        let zoom_pct = self.pdf_studio.zoom_pct;
        let start = range.start.saturating_sub(1);
        let end = (range.end + 1).min(total);

        for idx in start..end {
            let key = (idx, zoom_pct);
            let already_cached_any_zoom = self
                .pdf_studio
                .page_cache
                .keys()
                .any(|(p, _)| *p == idx);
            if already_cached_any_zoom || self.pdf_studio.in_flight_pages.contains(&key) {
                continue;
            }
            self.pdf_studio.in_flight_pages.insert(key);
            let doc_ref = Arc::clone(&doc);
            cx.spawn(async move |this, cx| {
                let svg_opt = cx
                    .background_executor()
                    .spawn(async move { doc_ref.render_page_svg(idx) })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.pdf_studio.generation != generation {
                        return;
                    }
                    shell.pdf_studio.in_flight_pages.remove(&key);
                    if let Some(svg) = svg_opt {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg));
                        shell.pdf_studio.cache_page(idx, zoom_pct, image);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(crate) fn apply_pdf_preset(&mut self, preset: &str, cx: &mut Context<Self>) {
        match preset {
            "academic" => {
                self.pdf_studio.config.paper = PaperSize::A4;
                self.pdf_studio.config.margin = MarginPreset::Normal;
                self.pdf_studio.config.font_size_tenths = 110;
                self.pdf_studio.config.leading_hundredths = 140;
                self.pdf_studio.config.justify = true;
                self.pdf_studio.config.show_header = true;
                self.pdf_studio.config.show_page_numbers = true;
                self.pdf_studio.config.heading_style = HeadingStyle::Numbered;
            }
            "book" => {
                self.pdf_studio.config.paper = PaperSize::A4;
                self.pdf_studio.config.margin = MarginPreset::Wide;
                self.pdf_studio.config.font_size_tenths = 105;
                self.pdf_studio.config.leading_hundredths = 145;
                self.pdf_studio.config.justify = true;
                self.pdf_studio.config.show_header = true;
                self.pdf_studio.config.show_page_numbers = true;
                self.pdf_studio.config.heading_style = HeadingStyle::Editorial;
            }
            "report" => {
                self.pdf_studio.config.paper = PaperSize::Letter;
                self.pdf_studio.config.margin = MarginPreset::Normal;
                self.pdf_studio.config.font_size_tenths = 105;
                self.pdf_studio.config.leading_hundredths = 135;
                self.pdf_studio.config.justify = false;
                self.pdf_studio.config.show_header = true;
                self.pdf_studio.config.show_page_numbers = true;
                self.pdf_studio.config.heading_style = HeadingStyle::Underlined;
            }
            _ => {
                self.pdf_studio.config.paper = PaperSize::A4;
                self.pdf_studio.config.margin = MarginPreset::Narrow;
                self.pdf_studio.config.font_size_tenths = 100;
                self.pdf_studio.config.leading_hundredths = 130;
                self.pdf_studio.config.justify = false;
                self.pdf_studio.config.show_header = false;
                self.pdf_studio.config.show_page_numbers = false;
                self.pdf_studio.config.heading_style = HeadingStyle::Clean;
            }
        }
        self.recompile_pdf_studio(cx);
        cx.notify();
    }

    pub(crate) fn export_pdf_studio(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pdf_studio.exporting {
            return;
        }
        let Some(ws) = &self.workspace else {
            return;
        };
        if self.resolved_engine("typst").is_none() {
            self.pdf_studio.debounce_task = None;
            self.pdf_studio.compiling = false;
            self.pdf_studio.document = None;
            self.pdf_studio.page_count = 0;
            self.pdf_studio.clear_page_cache();
            self.pdf_studio.error = Some(
                "Typst engine is not installed. Install it in Settings → Engines."
                    .to_owned(),
            );
            cx.notify();
            return;
        }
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
        let typst_bin = self.engine_binary_slot("typst");
        let ws_root_shared = Arc::clone(&self.active_workspace_root);
        let receiver = cx.prompt_for_new_path(&default_dir, Some(&default_name));

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = receiver.await else {
                return;
            };
            let _ = this.update(cx, |shell, cx| {
                shell.pdf_studio.exporting = true;
                shell.pdf_studio.error = None;
                cx.notify();
            });
            let dest_for_msg = dest.clone();
            let typst_bin_bg = Arc::clone(&typst_bin);
            let ws_root_bg = Arc::clone(&ws_root_shared);
            let result = cx
                .background_executor()
                .spawn(async move {
                    let engine = TypstCliEngine::from_shared(typst_bin_bg, ws_root_bg);
                    let bytes = export_bundle_items_pdf(&engine, &items, &config, &resolver)
                        .map_err(|err| err.to_string())?;
                    std::fs::write(&dest, bytes).map_err(|err| err.to_string())?;
                    Ok::<(), String>(())
                })
                .await;

            let _ = this.update(cx, |shell, cx| {
                shell.pdf_studio.exporting = false;
                match result {
                    Ok(()) => {
                        shell.pdf_studio.error = None;
                        shell.pdf_studio.last_exported_path = Some(dest_for_msg.clone());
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

    pub(crate) fn refresh_design_catalog(&mut self, cx: &mut Context<Self>) {
        if self.design_refreshing {
            return;
        }
        self.design_refreshing = true;
        self.pdf_studio.design_refreshing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { fetch_design_catalog() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.design_refreshing = false;
                shell.pdf_studio.design_refreshing = false;
                match res {
                    Ok(pkgs) => {
                        shell.design_catalog.clone_from(&pkgs);
                        shell.pdf_studio.design_catalog = pkgs;
                    }
                    Err(err) => {
                        shell.pdf_studio.error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_design_library(&mut self, pkg_id: &str, cx: &mut Context<Self>) {
        let Some(pkg) = self
            .design_catalog
            .iter()
            .find(|p| p.id == pkg_id)
            .cloned()
        else {
            return;
        };
        let Some(ws) = &self.workspace else {
            return;
        };
        let ws_root = ws.root().to_path_buf();
        let style_rel = self
            .pdf_studio
            .style_template
            .clone()
            .unwrap_or_else(|| PathBuf::from("templates/style.typ"));
        let enable = !self.pdf_studio.active_design_libs.contains(&pkg.id);
        let accent_hex = self.pdf_studio.config.accent_color.clone();

        if !enable {
            let disk_path = ws_root.join(&style_rel);
            let current = std::fs::read_to_string(&disk_path).unwrap_or_default();
            let updated = if pkg.is_slot() {
                apply_design_slot_in_style(
                    &current,
                    &pkg.category,
                    &pkg.id,
                    pkg.apply_fn.as_deref().unwrap_or("apply"),
                    "light",
                    &accent_hex,
                    false,
                )
                .0
            } else {
                toggle_design_library_in_style(&current, &pkg.id, "", false)
            };
            let _ = std::fs::write(&disk_path, &updated);
            let style_dir = disk_path.parent().unwrap_or(&ws_root);
            let ext = if pkg.engine == "latex" { "sty" } else { "typ" };
            let _ = std::fs::remove_file(style_dir.join("presets").join(format!("{}.{ext}", pkg.id)));
            if let Some(ws) = &mut self.workspace {
                let _ = ws.open_document(&style_rel);
            }
            self.pdf_studio.active_design_libs = parse_active_design_libraries(&updated);
            self.recompile_pdf_studio(cx);
            cx.notify();
            return;
        }

        let pkg_bg = pkg.clone();
        cx.spawn(async move |this, cx| {
            let src_res = cx
                .background_executor()
                .spawn(async move { download_design_preset_source(&pkg_bg) })
                .await;
            let _ = this.update(cx, |shell, cx| match src_res {
                Ok(source) => {
                    shell.install_downloaded_design_preset(
                        &pkg,
                        &source,
                        &style_rel,
                        &accent_hex,
                        cx,
                    );
                }
                Err(err) => {
                    shell.pdf_studio.error = Some(err.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn install_downloaded_design_preset(
        &mut self,
        pkg: &DesignLibraryPackage,
        source: &str,
        style_rel: &Path,
        accent_hex: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let disk_path = ws.root().join(style_rel);
        let style_dir = disk_path.parent().unwrap_or_else(|| ws.root());
        let presets_dir = style_dir.join("presets");
        let _ = std::fs::create_dir_all(&presets_dir);
        let ext = if pkg.engine == "latex" { "sty" } else { "typ" };
        if let Err(err) = std::fs::write(presets_dir.join(format!("{}.{ext}", pkg.id)), source) {
            self.pdf_studio.error = Some(format!("Failed writing preset: {err}"));
            cx.notify();
            return;
        }
        if pkg.engine == "typst" {
            let current = std::fs::read_to_string(&disk_path).unwrap_or_default();
            let current = prune_missing_preset_imports(&current, style_dir);
            let (updated, replaced_prev) = if pkg.is_slot() {
                apply_design_slot_in_style(
                    &current,
                    &pkg.category,
                    &pkg.id,
                    pkg.apply_fn.as_deref().unwrap_or("apply"),
                    "light",
                    accent_hex,
                    true,
                )
            } else {
                (
                    toggle_design_library_in_style(
                        &current,
                        &pkg.id,
                        &pkg.import_statement(),
                        true,
                    ),
                    None,
                )
            };
            if let Some(prev_id) = replaced_prev {
                let _ = std::fs::remove_file(presets_dir.join(format!("{prev_id}.typ")));
            }
            if let Some(parent) = disk_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(err) = std::fs::write(&disk_path, &updated) {
                self.pdf_studio.error =
                    Some(format!("Failed updating {}: {err}", style_rel.display()));
                cx.notify();
                return;
            }
            let _ = ws.open_document(style_rel);
            self.pdf_studio.active_design_libs = parse_active_design_libraries(&updated);
            if self.pdf_studio.style_template.is_none() {
                self.pdf_studio.style_template = Some(style_rel.to_path_buf());
            }
            self.recompile_pdf_studio(cx);
        } else {
            self.pdf_studio.active_design_libs.insert(pkg.id.clone());
            self.pdf_studio.status_note =
                Some(format!("Saved LaTeX preset presets/{}.sty", pkg.id));
        }
        cx.notify();
    }

    pub(crate) fn ensure_design_preview(&mut self, pkg_id: &str, cx: &mut Context<Self>) {
        if self.pdf_studio.design_previews.contains_key(pkg_id) {
            return;
        }
        let Some(pkg) = self
            .design_catalog
            .iter()
            .find(|p| p.id == pkg_id)
            .cloned()
        else {
            return;
        };
        self.pdf_studio
            .design_previews
            .insert(pkg_id.to_owned(), DesignPreviewEntry::Loading);
        cx.notify();

        let id_key = pkg.id.clone();
        cx.spawn(async move |this, cx| {
            let bytes_opt = cx
                .background_executor()
                .spawn(async move { load_design_preview_png(&pkg) })
                .await;

            let _ = this.update(cx, |shell, cx| {
                let entry = match bytes_opt {
                    Some(bytes) => {
                        let fmt = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                            ImageFormat::Png
                        } else {
                            ImageFormat::Jpeg
                        };
                        DesignPreviewEntry::Ready(Arc::new(Image::from_bytes(fmt, bytes)))
                    }
                    None => DesignPreviewEntry::Unavailable,
                };
                shell.pdf_studio.design_previews.insert(id_key, entry);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn insert_design_sample(
        &mut self,
        pkg_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pkg) = self
            .design_catalog
            .iter()
            .find(|p| p.id == pkg_id)
            .cloned()
        else {
            return;
        };
        let Some(ws) = &self.workspace else {
            return;
        };
        let target_rel = self
            .active_doc()
            .map(|id| PathBuf::from(id.as_str()))
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("typ") || e.eq_ignore_ascii_case("tex"))
            })
            .or_else(|| {
                self.pdf_studio
                    .entries
                    .iter()
                    .find(|e| !e.is_toc && e.included)
                    .map(|e| e.relative_path.clone())
            })
            .or_else(|| discover_entry_typ(ws.root()));

        let Some(target_rel) = target_rel else {
            self.pdf_studio.error = Some("Open or include a .typ/.tex file first.".to_owned());
            cx.notify();
            return;
        };

        let style_rel = self
            .pdf_studio
            .style_template
            .clone()
            .unwrap_or_else(|| PathBuf::from("templates/style.typ"));
        let style_dir = style_rel.parent().unwrap_or_else(|| Path::new(""));
        let preset_rel = style_dir.join("presets").join(format!("{}.typ", pkg.id));
        let rel_import = relative_posix_path(
            target_rel.parent().unwrap_or_else(|| Path::new("")),
            &preset_rel,
        );

        let win_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { download_design_sample_source(&pkg).map(|s| (pkg, s)) })
                .await;
            let _ = this.update(cx, |shell, cx| match res {
                Ok((pkg, raw_sample)) => {
                    shell.apply_inserted_design_sample(
                        &pkg,
                        &raw_sample,
                        &target_rel,
                        &rel_import,
                        win_handle,
                        cx,
                    );
                }
                Err(err) => {
                    shell.pdf_studio.error = Some(err.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_inserted_design_sample(
        &mut self,
        pkg: &DesignLibraryPackage,
        raw_sample: &str,
        target_rel: &Path,
        rel_import: &str,
        win_handle: gpui_kit::gpui::AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let snippet = prepare_sample_for_insertion(raw_sample, &pkg.engine, rel_import);
        let disk_path = ws.root().join(target_rel);
        let mut updated = std::fs::read_to_string(&disk_path).unwrap_or_default();
        if !updated.ends_with('\n') && !updated.is_empty() {
            updated.push('\n');
        }
        if !updated.is_empty() {
            updated.push('\n');
        }
        updated.push_str(&snippet);
        updated.push('\n');

        if let Err(err) = std::fs::write(&disk_path, &updated) {
            self.pdf_studio.error =
                Some(format!("Failed writing {}: {err}", target_rel.display()));
            cx.notify();
            return;
        }
        let _ = ws.open_document(target_rel);
        let doc_id = DocumentId::from_path(target_rel);
        let _ = win_handle.update(cx, |_, win, cx| {
            for pe in self.pane_editors.values() {
                if pe.doc_id.as_ref() == Some(&doc_id) {
                    pe.editor.update(cx, |state, cx| {
                        state.set_value(&updated, win, cx);
                    });
                }
            }
        });
        self.pdf_studio.status_note = Some(format!(
            "Inserted {} example into {}",
            pkg.name,
            target_rel.display()
        ));
        self.recompile_pdf_studio(cx);
        cx.notify();
    }
}

fn relative_posix_path(from_dir: &Path, to_file: &Path) -> String {
    let from_parts: Vec<_> = from_dir
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect();
    let to_parts: Vec<_> = to_file
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect();
    let common = from_parts
        .iter()
        .zip(to_parts.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = Vec::new();
    for _ in common..from_parts.len() {
        out.push("..".to_owned());
    }
    for comp in &to_parts[common..] {
        out.push(comp.as_os_str().to_string_lossy().into_owned());
    }
    out.join("/")
}

fn load_design_preview_png(pkg: &DesignLibraryPackage) -> Option<Vec<u8>> {
    let cache_path = design_preview_cache_path(&pkg.engine, &pkg.id, &pkg.version);
    if let Ok(existing) = std::fs::read(&cache_path)
        && !existing.is_empty()
    {
        return Some(existing);
    }
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let client = reqwest::blocking::Client::builder()
        .user_agent("Folio-IDE/1.0")
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()?;
    let resp = client.get(pkg.preview_url()).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?;
    if bytes.is_empty() {
        return None;
    }
    let vec = bytes.to_vec();
    let _ = std::fs::write(&cache_path, &vec);
    Some(vec)
}
