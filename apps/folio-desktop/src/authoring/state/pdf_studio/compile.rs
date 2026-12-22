//! PDF Studio background compilation, page rasterization, presets, and PDF export.

use crate::shell::FolioShell;
use folio_authoring::typst::{
    HeadingStyle, MarginPreset, PaperSize, compile_bundle_items, compile_snapshot_to_pdf_document,
    export_bundle_items_pdf,
};
use folio_extensions::infrastructure::engine_registry::find_engine_for_extension;
use folio_kernel::{
    DocumentEngine, DocumentFormat, DocumentId, DocumentSnapshot, ExportFormat, Severity,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::gpui::{
    ClipboardItem, ClickEvent, Context, Image, ImageFormat, Pixels, Point, ScrollStrategy, Window,
};
use std::sync::Arc;

use super::super::build_typst_resolver;

impl FolioShell {
    fn resolve_pdf_studio_engine(&self) -> Result<(String, Arc<dyn DocumentEngine>, bool), String> {
        let has_tex = self.pdf_studio.entries.iter().any(|e| {
            e.included && e.relative_path.extension().and_then(|x| x.to_str()) == Some("tex")
        });
        let has_typ = self.pdf_studio.entries.iter().any(|e| {
            e.included && e.relative_path.extension().and_then(|x| x.to_str()) == Some("typ")
        });
        let primary_ext = if has_tex && !has_typ {
            "tex"
        } else if !has_typ && self.resolved_engine("typst").is_none() {
            self.pdf_studio
                .entries
                .iter()
                .find(|e| e.included && !e.is_toc)
                .and_then(|e| e.relative_path.extension().and_then(|x| x.to_str()))
                .unwrap_or("typ")
        } else {
            "typ"
        };
        let pkg = find_engine_for_extension(&self.engine_catalog, primary_ext)
            .ok_or_else(|| format!("No engine registered for '.{primary_ext}' files."))?;
        if self.resolved_engine(&pkg.id).is_none() {
            return Err(format!(
                "{} engine is not installed. Install it in Settings → Engines.",
                pkg.name
            ));
        }
        let uses_typst_bundle = pkg.id == "typst";
        Ok((pkg.id.clone(), self.build_preview_engine(pkg), uses_typst_bundle))
    }

    fn primary_non_typst_snapshot(&self) -> Option<DocumentSnapshot> {
        let ws = self.workspace.as_ref()?;
        let rel = self
            .pdf_studio
            .entries
            .iter()
            .filter(|e| e.included && !e.is_toc)
            .find(|e| {
                e.relative_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n == "main.tex" || n == "index.md" || n == "main.md")
            })
            .or_else(|| self.pdf_studio.entries.iter().find(|e| e.included && !e.is_toc))?
            .relative_path
            .clone();
        let id = DocumentId::from_path(&rel);
        let text = ws
            .buffer(&id)
            .map(folio_authoring::workspace::DocumentBuffer::text)
            .or_else(|| std::fs::read_to_string(ws.root().join(&rel)).ok())?;
        let format = DocumentFormat::from_path(&rel);
        Some(DocumentSnapshot::new(id, rel, format, 0, text))
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn recompile_pdf_studio(&mut self, cx: &mut Context<Self>) {
        self.persist_pdf_studio();
        self.pdf_studio.generation += 1;
        let generation = self.pdf_studio.generation;

        let Some(ws) = &self.workspace else {
            return;
        };
        let (engine_id, engine, uses_typst_bundle) = match self.resolve_pdf_studio_engine() {
            Ok(resolved) => resolved,
            Err(msg) => {
                self.pdf_studio.debounce_task = None;
                self.pdf_studio.compiling = false;
                self.pdf_studio.document = None;
                self.pdf_studio.page_count = 0;
                self.pdf_studio.clear_page_cache();
                self.pdf_studio.error = Some(msg);
                cx.notify();
                return;
            }
        };
        self.pdf_studio.active_engine = engine_id;
        let items = self.collect_pdf_bundle_items();
        let non_typst_snapshot = (!uses_typst_bundle).then(|| self.primary_non_typst_snapshot()).flatten();
        if (uses_typst_bundle && items.is_empty()) || (!uses_typst_bundle && non_typst_snapshot.is_none()) {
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
                .timer(std::time::Duration::from_millis(200))
                .await;

            let (result, outline, elapsed_ms) = cx
                .background_executor()
                .spawn(async move {
                    let started = std::time::Instant::now();
                    let res = if uses_typst_bundle {
                        compile_bundle_items(engine.as_ref(), &items, &config, &resolver)
                    } else if let Some(snap) = non_typst_snapshot {
                        compile_snapshot_to_pdf_document(engine.as_ref(), &snap, &resolver)
                    } else {
                        unreachable!()
                    };
                    let outline = res
                        .as_ref()
                        .map(folio_authoring::typst::CompiledPdfDocument::extract_outline)
                        .unwrap_or_default();
                    #[expect(clippy::cast_possible_truncation)]
                    let ms = started.elapsed().as_millis().max(1) as u64;
                    (res, outline, ms)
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
                            shell.pdf_studio.outline_items.clear();
                            shell.pdf_studio.page_count = 0;
                        } else {
                            shell.pdf_studio.error = None;
                            shell.pdf_studio.page_count = count;
                            shell.pdf_studio.outline_items = outline;
                            shell.pdf_studio.document = Some(Arc::new(doc));
                            shell.request_pdf_pages(0..count.min(2), cx);
                        }
                    }
                    Err(err) => {
                        shell.pdf_studio.error = Some(err.to_string());
                        shell.pdf_studio.document = None;
                        shell.pdf_studio.outline_items.clear();
                        shell.pdf_studio.page_count = 0;
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn request_pdf_pages(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        const MAX_CONCURRENT_RASTERS: usize = 2;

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
        self.pdf_studio.last_visible_span = end.saturating_sub(start);
        if range.start < total {
            self.pdf_studio.active_page_0 = range.start;
        }

        for idx in start..end {
            if !self.pdf_studio.text_layers.contains_key(&idx)
                && !self.pdf_studio.text_in_flight.contains(&idx)
            {
                self.pdf_studio.text_in_flight.insert(idx);
                let doc_for_text = Arc::clone(&doc);
                cx.spawn(async move |this, cx| {
                    let layer_opt = cx
                        .background_executor()
                        .spawn(async move { doc_for_text.extract_page_text_layer(idx) })
                        .await;
                    let _ = this.update(cx, |shell, cx| {
                        if shell.pdf_studio.generation != generation {
                            return;
                        }
                        shell.pdf_studio.text_in_flight.remove(&idx);
                        if let Some(layer) = layer_opt {
                            shell.pdf_studio.text_layers.insert(idx, Arc::new(layer));
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            if self.pdf_studio.in_flight_pages.len() >= MAX_CONCURRENT_RASTERS {
                break;
            }
            let key = (idx, zoom_pct);
            let already_cached_any_zoom = self
                .pdf_studio
                .page_cache
                .keys()
                .any(|(p, _)| *p == idx);
            if already_cached_any_zoom
                || self.pdf_studio.in_flight_pages.contains(&key)
                || self.pdf_studio.failed_pages.contains(&key)
            {
                continue;
            }
            self.pdf_studio.in_flight_pages.insert(key);
            let doc_ref = Arc::clone(&doc);
            let dpi = ((u32::from(zoom_pct.max(50)) * 144) / 100).clamp(72, 288) as u16;
            cx.spawn(async move |this, cx| {
                let png_opt = cx
                    .background_executor()
                    .spawn(async move { doc_ref.render_page_png(idx, dpi) })
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.pdf_studio.generation != generation {
                        return;
                    }
                    shell.pdf_studio.in_flight_pages.remove(&key);
                    if let Some(png) = png_opt {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
                        shell.pdf_studio.cache_page(idx, zoom_pct, image);
                        cx.notify();
                    } else {
                        shell.pdf_studio.failed_pages.insert(key);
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

    pub(crate) fn export_pdf_studio(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.pdf_studio.exporting {
            return;
        }
        let Some(ws) = &self.workspace else {
            return;
        };
        let (_engine_id, engine, uses_typst_bundle) = match self.resolve_pdf_studio_engine() {
            Ok(resolved) => resolved,
            Err(msg) => {
                self.pdf_studio.debounce_task = None;
                self.pdf_studio.compiling = false;
                self.pdf_studio.document = None;
                self.pdf_studio.page_count = 0;
                self.pdf_studio.clear_page_cache();
                self.pdf_studio.error = Some(msg);
                cx.notify();
                return;
            }
        };
        let items = self.collect_pdf_bundle_items();
        let non_typst_snapshot = (!uses_typst_bundle).then(|| self.primary_non_typst_snapshot()).flatten();
        if (uses_typst_bundle && items.is_empty()) || (!uses_typst_bundle && non_typst_snapshot.is_none()) {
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

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(dest))) = receiver.await else {
                return;
            };
            let progress_pct = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(15));
            let progress_bg = std::sync::Arc::clone(&progress_pct);
            let _ = this.update(cx, |shell, cx| {
                shell.pdf_studio.exporting = true;
                shell.pdf_studio.export_progress_pct = Some(15.0);
                shell.pdf_studio.export_stage = Some("Preparing document…".to_owned());
                shell.pdf_studio.error = None;
                cx.notify();
            });
            let progress_ticker = Self::spawn_pdf_export_ticker(this.clone(), &progress_pct, cx);
            let dest_for_msg = dest.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    progress_bg.store(35, std::sync::atomic::Ordering::Relaxed);
                    let bytes = if uses_typst_bundle {
                        export_bundle_items_pdf(engine.as_ref(), &items, &config, &resolver)
                            .map_err(|err| err.to_string())?
                    } else if let Some(snap) = non_typst_snapshot {
                        engine
                            .export(&snap, &resolver, ExportFormat::Pdf)
                            .map_err(|err| err.to_string())?
                    } else {
                        unreachable!()
                    };
                    progress_bg.store(92, std::sync::atomic::Ordering::Relaxed);
                    std::fs::write(&dest, bytes).map_err(|err| err.to_string())?;
                    progress_bg.store(100, std::sync::atomic::Ordering::Relaxed);
                    Ok::<(), String>(())
                })
                .await;
            drop(progress_ticker);

            let _ = this.update_in(cx, |shell, window, cx| {
                shell.pdf_studio.exporting = false;
                shell.pdf_studio.export_progress_pct = None;
                shell.pdf_studio.export_stage = None;
                match result {
                    Ok(()) => {
                        shell.pdf_studio.error = None;
                        shell.pdf_studio.status_note = None;
                        shell.pdf_studio.last_exported_path = Some(dest_for_msg.clone());
                        let msg = shell.t(&LocalizedMessage::new(keys::PDF_EXPORT_SUCCESS)
                            .with_arg("path", dest_for_msg.to_string_lossy().into_owned()));
                        Self::push_pdf_export_notification(
                            &dest_for_msg,
                            msg.to_string(),
                            window,
                            cx,
                        );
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

    fn push_pdf_export_notification(
        dest: &std::path::Path,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::assets::IconName as LucideIcon;
        use gpui_kit::component::Sizable as _;
        use gpui_kit::component::WindowExt as _;
        use gpui_kit::component::button::{Button, ButtonVariants as _};
        use gpui_kit::component::notification::{Notification, NotificationType};
        use gpui_kit::gpui::{Anchor, IntoElement as _};

        struct PdfExportNotification;

        let open_url = format!("file://{}", dest.display());
        let folder_url = dest.parent().map_or_else(
            || open_url.clone(),
            |p| format!("file://{}", p.display()),
        );

        let notification = Notification::new()
            .id::<PdfExportNotification>()
            .with_type(NotificationType::Success)
            .placement(Anchor::BottomRight)
            .autohide(false)
            .title("PDF Exported")
            .message(message)
            .content(move |_, _, cx| {
                let url = folder_url.clone();
                let notif_entity = cx.entity();
                Button::new("pdf-export-notif-folder")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::FolderOpen)
                    .label("Folder")
                    .on_click(move |_, win, app| {
                        app.open_url(&url);
                        notif_entity.update(app, |notif, cx| notif.dismiss(win, cx));
                    })
                    .into_any_element()
            })
            .action(move |_, _, cx| {
                let url = open_url.clone();
                let notif_entity = cx.entity();
                Button::new("pdf-export-notif-open")
                    .primary()
                    .icon(LucideIcon::ExternalLink)
                    .label("Open PDF")
                    .on_click(move |_, win, app| {
                        app.open_url(&url);
                        notif_entity.update(app, |notif, cx| notif.dismiss(win, cx));
                    })
            });

        window.push_notification(notification, cx);
    }

    fn spawn_pdf_export_ticker(
        shell_entity: gpui_kit::WeakEntity<Self>,
        progress_pct: &std::sync::Arc<std::sync::atomic::AtomicU8>,
        cx: &gpui_kit::AsyncApp,
    ) -> gpui_kit::Task<()> {
        let ticker_pct = std::sync::Arc::clone(progress_pct);
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(120))
                    .await;
                let current = ticker_pct.load(std::sync::atomic::Ordering::Relaxed);
                if (35..85).contains(&current) {
                    let next = current.saturating_add(4).min(85);
                    ticker_pct.store(next, std::sync::atomic::Ordering::Relaxed);
                }
                let latest = ticker_pct.load(std::sync::atomic::Ordering::Relaxed);
                let stage = if latest >= 90 {
                    "Writing PDF file…"
                } else if latest >= 35 {
                    "Compiling PDF…"
                } else {
                    "Preparing document…"
                };
                if shell_entity
                    .update(cx, |shell, cx| {
                        if !shell.pdf_studio.exporting {
                            return;
                        }
                        shell.pdf_studio.export_progress_pct = Some(f32::from(latest));
                        shell.pdf_studio.export_stage = Some(stage.to_owned());
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    /// Toggles the Google Docs-style document outline sidebar in PDF Studio.
    pub(crate) fn toggle_pdf_outline(&mut self, cx: &mut Context<Self>) {
        self.pdf_studio.outline_open = !self.pdf_studio.outline_open;
        cx.notify();
    }

    /// Scrolls the PDF Studio viewport to `page_index_0`.
    pub(crate) fn jump_to_pdf_page(&mut self, page_index_0: usize, cx: &mut Context<Self>) {
        if self.pdf_studio.page_count == 0 {
            return;
        }
        let target = page_index_0.min(self.pdf_studio.page_count.saturating_sub(1));
        self.pdf_studio.active_page_0 = target;
        self.pdf_studio
            .sheet_scroll
            .scroll_to_item(target, ScrollStrategy::Top);
        self.request_pdf_pages(target..target.saturating_add(2), cx);
        cx.notify();
    }

    /// Copies the currently selected PDF text (if any) to the system clipboard.
    pub(crate) fn copy_pdf_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.pdf_studio.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Starts a text selection drag on `page_index` at window coordinates `position`.
    pub(crate) fn begin_pdf_text_selection(
        &mut self,
        page_index: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(word_idx) = self.hit_test_pdf_word(page_index, position) else {
            self.pdf_studio.text_selection = None;
            self.pdf_studio.dragging_text = false;
            cx.notify();
            return;
        };
        self.pdf_studio.text_selection = Some(crate::authoring::pdf_studio::PdfTextSelection {
            page_index,
            anchor_word: word_idx,
            focus_word: word_idx,
        });
        self.pdf_studio.dragging_text = true;
        cx.notify();
    }

    /// Updates the active text selection drag to the word nearest `position`.
    pub(crate) fn update_pdf_text_selection(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !self.pdf_studio.dragging_text {
            return;
        }
        let Some(mut sel) = self.pdf_studio.text_selection else {
            return;
        };
        if let Some(word_idx) = self.hit_test_pdf_word(sel.page_index, position)
            && sel.focus_word != word_idx
        {
            sel.focus_word = word_idx;
            self.pdf_studio.text_selection = Some(sel);
            cx.notify();
        }
    }

    /// Ends an active text selection drag.
    pub(crate) fn end_pdf_text_selection(&mut self, cx: &mut Context<Self>) {
        if self.pdf_studio.dragging_text {
            self.pdf_studio.dragging_text = false;
            cx.notify();
        }
    }

    fn hit_test_pdf_word(&self, page_index: usize, position: Point<Pixels>) -> Option<usize> {
        let bounds = *self.pdf_studio.page_bounds.borrow().get(&page_index)?;
        let bw: f32 = bounds.size.width.into();
        let bh: f32 = bounds.size.height.into();
        if bw <= 1.0 || bh <= 1.0 {
            return None;
        }
        let layer = self.pdf_studio.text_layers.get(&page_index)?;
        if layer.words.is_empty() {
            return None;
        }
        let local_x: f32 = (position.x - bounds.origin.x).into();
        let local_y: f32 = (position.y - bounds.origin.y).into();
        let x_pt = (local_x / bw) * layer.width_pt;
        let y_pt = (local_y / bh) * layer.height_pt;

        if let Some(exact) = layer.words.iter().position(|w| {
            x_pt >= w.x_min - 2.0
                && x_pt <= w.x_max + 2.0
                && y_pt >= w.y_min - 2.0
                && y_pt <= w.y_max + 2.0
        }) {
            return Some(exact);
        }

        layer
            .words
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = word_distance_sq(a, x_pt, y_pt);
                let db = word_distance_sq(b, x_pt, y_pt);
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    }
}

fn word_distance_sq(
    word: &folio_authoring::typst::PdfTextWord,
    x_pt: f32,
    y_pt: f32,
) -> f32 {
    let dx = if x_pt < word.x_min {
        word.x_min - x_pt
    } else if x_pt > word.x_max {
        x_pt - word.x_max
    } else {
        0.0
    };
    let dy = if y_pt < word.y_min {
        word.y_min - y_pt
    } else if y_pt > word.y_max {
        y_pt - word.y_max
    } else {
        0.0
    };
    // Bias vertical distance slightly so dragging horizontally stays on the same line.
    dx * dx + (dy * 2.5) * (dy * 2.5)
}
