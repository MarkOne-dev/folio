//! Presentation/application state for the Authoring bounded context.

use crate::authoring::preview::PreviewContent;
use crate::shell::FolioShell;
use folio_authoring::engines::pdf_rasterizer::{
    TempPdfFile, inspect_pdf_metadata, rasterize_pdf_page_png,
};
use folio_extensions::infrastructure::engine_registry::EngineRegistryPackage;
use folio_kernel::{
    DocumentId, DocumentSnapshot, ExportFormat,
    WorkspaceFileResolver,
};
use folio_settings::config::PreviewModePreference;
use gpui_kit::gpui::{
    ClickEvent, Context, Image, ImageFormat, Window,
};
use std::sync::Arc;


impl FolioShell {
    pub(super) fn spawn_lazy_pdf_preview_compile(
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

}
