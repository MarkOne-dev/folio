//! PDF Studio background compilation, page rasterization, presets, and PDF export.

use crate::shell::FolioShell;
use folio_authoring::typst::{
    HeadingStyle, MarginPreset, PaperSize, TypstCliEngine, compile_bundle_items,
    export_bundle_items_pdf,
};
use folio_kernel::Severity;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::gpui::{ClickEvent, Context, Image, ImageFormat, Window};
use std::sync::Arc;

use super::super::build_typst_resolver;

impl FolioShell {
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
                                    let fmt = if svg.starts_with(b"\x89PNG\r\n\x1a\n") {
                                        ImageFormat::Png
                                    } else {
                                        ImageFormat::Svg
                                    };
                                    let image = Arc::new(Image::from_bytes(fmt, svg));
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
                        let fmt = if svg.starts_with(b"\x89PNG\r\n\x1a\n") {
                            ImageFormat::Png
                        } else {
                            ImageFormat::Svg
                        };
                        let image = Arc::new(Image::from_bytes(fmt, svg));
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

}
