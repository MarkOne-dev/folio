//! PDF Studio design-preset catalog sync, installation, previews, and sample insertion.

use crate::authoring::pdf_studio::DesignPreviewEntry;
use crate::shell::FolioShell;
use folio_authoring::typst::{
    apply_design_slot_in_style, discover_entry_typ, parse_active_design_libraries,
    prune_missing_preset_imports, toggle_design_library_in_style,
};
use folio_extensions::infrastructure::design_registry::{
    DesignLibraryPackage, design_preview_cache_path, download_design_preset_source,
    download_design_sample_source, fetch_design_catalog, prepare_sample_for_insertion,
};
use folio_kernel::DocumentId;
use gpui_kit::gpui::{Context, Image, ImageFormat, Window};
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl FolioShell {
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
