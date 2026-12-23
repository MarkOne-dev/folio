//! PDF Studio workspace discovery, manifest persistence, and bundle assembly.

mod compile;
mod designs;

use crate::authoring::file_tree::FileTree;
use crate::authoring::pdf_studio::{PDF_TOC_SENTINEL, PdfBundleEntry};
use crate::shell::FolioShell;
use folio_authoring::typst::{
    BundleInputFile, BundleItem, CalloutStyle, HeadingStyle, MarginPreset, PageOrientation,
    PaperSize, PdfBundleConfig, StyleCapabilities, discover_entry_typ, discover_style_template,
    inspect_style_typ, parse_active_design_libraries, parse_entry_typ, parse_style_typ,
    prune_missing_preset_imports, update_entry_typ, update_style_typ,
};
use folio_authoring::workspace::Workspace;
use folio_kernel::{DocumentFormat, DocumentId};
use folio_settings::config::PdfProjectConfig;
use gpui_kit::gpui::{ClickEvent, Context, Window};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
        let has_md = self.pdf_studio.entries.iter().any(|e| e.is_markdown);
        self.pdf_studio.active_engine = if is_latex_style || (has_tex && !has_typ) {
            "tectonic".to_owned()
        } else if !has_typ && has_md && self.resolved_engine("typst").is_none() {
            "pandoc".to_owned()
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

    #[expect(clippy::too_many_lines)]
    pub(crate) fn build_pdf_studio_entries(
        ws: &Workspace,
        manifest: &PdfProjectConfig,
        style_template: Option<&PathBuf>,
    ) -> (Vec<PdfBundleEntry>, Option<PathBuf>, bool) {
        let mut by_path: HashMap<PathBuf, bool> = HashMap::new();
        for entry in ws.entries() {
            let fmt = entry.format();
            if fmt == &DocumentFormat::TYPST
                || fmt == &DocumentFormat::LATEX
                || fmt == &DocumentFormat::MARKDOWN
                || fmt == &DocumentFormat::ASCIIDOC
            {
                by_path.insert(
                    entry.relative_path().to_path_buf(),
                    fmt == &DocumentFormat::MARKDOWN,
                );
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
            pandoc_bin: None,
            typst_bin: None,
            workspace_root: Some(ws.root().to_path_buf()),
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
        let tree = FileTree::from_workspace(ws);
        self.file_tree = tree;
        self.expand_ancestors_of(&target_rel);
        self.sync_explorer_tree(cx);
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
}
