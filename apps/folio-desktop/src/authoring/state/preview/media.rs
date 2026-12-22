//! Presentation/application state for the Authoring bounded context.

use super::insert_lru_bounded;
use crate::authoring::preview::TypstBlockRender;
use crate::avatars::{AvatarEntry, fetch_remote_image_cached};
use crate::shell::FolioShell;
use folio_authoring::typst::TypstCliEngine;
use folio_kernel::{
    DocumentEngine, DocumentFormat, DocumentId, DocumentSnapshot,
};
use folio_settings::config::PreviewModePreference;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::{
    Context, SharedString, point, px,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::build_typst_resolver;

impl FolioShell {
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

