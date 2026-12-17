//! Presentation & application actions for Document Engine toolchains (`typst`, `tectonic`, `pandoc`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::shell::FolioShell;
use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, EngineInstallStage, EngineToolchainSource, ResolvedEngineToolchain,
    fetch_engine_catalog, install_engine_toolchain_with_progress,
    list_installed_engine_versions, resolve_active_engine, uninstall_engine_toolchain,
};
use folio_settings::config::EngineToolchainConfig;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Styled as _, div, px,
};

impl FolioShell {
    /// Resolves the active external toolchain for `engine_id` (no embedded fallback).
    #[must_use]
    pub(crate) fn resolved_engine(&self, engine_id: &str) -> Option<ResolvedEngineToolchain> {
        let cfg = self.config.engines.get(engine_id);
        resolve_active_engine(
            engine_id,
            cfg.and_then(|c| c.active_version.as_deref()),
            cfg.and_then(|c| c.custom_binary.as_deref()),
        )
    }

    /// Returns the shared binary slot for `engine_id`.
    #[must_use]
    pub(crate) fn engine_binary_slot(
        &self,
        engine_id: &str,
    ) -> std::sync::Arc<std::sync::RwLock<Option<std::path::PathBuf>>> {
        self.active_engine_binaries
            .get(engine_id)
            .cloned()
            .unwrap_or_else(|| std::sync::Arc::new(std::sync::RwLock::new(None)))
    }

    /// Synchronizes all shared dynamic binary slots and workspace root used by CLI engines.
    pub(crate) fn sync_active_engine_paths(&self) {
        for (engine_id, slot) in &self.active_engine_binaries {
            let resolved = self.resolved_engine(engine_id).map(|r| r.binary_path);
            if let Ok(mut guard) = slot.write() {
                *guard = resolved;
            }
        }
        let ws_root = self.workspace.as_ref().map(|w| w.root().to_path_buf());
        if let Ok(mut guard) = self.active_workspace_root.write() {
            *guard = ws_root;
        }
    }

    /// Refreshes available engine releases from GitHub Releases in the background.
    pub(crate) fn refresh_engine_catalog(&mut self, cx: &mut Context<Self>) {
        if self.engine_refreshing {
            return;
        }
        self.engine_refreshing = true;
        self.engine_status = Some("Checking GitHub Releases for engines…".to_owned());
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            fetch_engine_catalog()
        });

        cx.spawn(async move |this, cx| {
            let pkgs = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.engine_catalog = pkgs;
                shell.engine_refreshing = false;
                shell.engine_status = Some("Engine catalog updated.".to_owned());
                cx.notify();
            });
        })
        .detach();
    }

    /// Installs the latest (or specified) release of `engine_id` into `~/.folio/toolchains/`.
    pub(crate) fn install_engine_toolchain_action(
        &mut self,
        engine_id: String,
        preferred_version: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.engine_installing.contains(&engine_id) {
            return;
        }
        self.engine_installing.insert(engine_id.clone());
        self.engine_status = Some(format!("Installing {engine_id} toolchain…"));
        cx.notify();

        let cached_release = self
            .engine_catalog
            .iter()
            .find(|p| p.id == engine_id)
            .and_then(|p| {
                if let Some(ver) = preferred_version.as_deref() {
                    p.releases.iter().find(|r| r.version == ver).cloned()
                } else {
                    p.releases.first().cloned()
                }
            });

        let id_bg = engine_id.clone();
        let pref_bg = preferred_version;
        let progress_slot: Arc<Mutex<Option<EngineInstallProgress>>> = Arc::new(Mutex::new(None));
        let progress_bg = Arc::clone(&progress_slot);
        let done_flag = Arc::new(AtomicBool::new(false));
        let done_bg = Arc::clone(&done_flag);

        let task = cx.background_executor().spawn(async move {
            let release = if let Some(r) = cached_release {
                r
            } else {
                let fresh = fetch_engine_catalog();
                let pkg = fresh
                    .into_iter()
                    .find(|p| p.id == id_bg)
                    .ok_or_else(|| format!("Unknown engine '{id_bg}'"))?;
                if let Some(ver) = pref_bg.as_deref() {
                    pkg.releases
                        .into_iter()
                        .find(|r| r.version == ver)
                        .ok_or_else(|| format!("Release '{ver}' not found for '{id_bg}'"))?
                } else {
                    pkg.releases.into_iter().next().ok_or_else(|| {
                        format!("No compatible release found for '{id_bg}' on this OS/arch")
                    })?
                }
            };

            let res = install_engine_toolchain_with_progress(
                &id_bg,
                &release.version,
                &release.download_url,
                &release.asset_name,
                move |prog| {
                    if let Ok(mut g) = progress_bg.lock() {
                        *g = Some(prog);
                    }
                },
            )
            .map_err(|e| e.to_string());
            done_bg.store(true, Ordering::Release);
            res
        });

        cx.spawn(async move |this, cx| {
            while !done_flag.load(Ordering::Acquire) {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let latest = progress_slot.lock().ok().and_then(|g| *g);
                if let Some(prog) = latest {
                    let id_up = engine_id.clone();
                    let _ = this.update(cx, |shell, cx| {
                        shell.engine_install_progress.insert(id_up, prog);
                        cx.notify();
                    });
                }
            }
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.finish_engine_install(&engine_id, result, cx);
            });
        })
        .detach();
    }

    fn finish_engine_install(
        &mut self,
        engine_id: &str,
        result: Result<folio_extensions::infrastructure::engine_registry::EngineToolchainManifest, String>,
        cx: &mut Context<Self>,
    ) {
        self.engine_installing.remove(engine_id);
        self.engine_install_progress.remove(engine_id);
        match result {
            Ok(manifest) => {
                let entry = self
                    .config
                    .engines
                    .entry(engine_id.to_owned())
                    .or_default();
                entry.active_version = Some(manifest.version.clone());
                entry.custom_binary = None;
                self.persist_config();
                self.sync_active_engine_paths();
                self.engine_status = Some(format!(
                    "Installed {} {}",
                    manifest.engine_id, manifest.version
                ));
                self.refresh_preview_for_active(cx);
                if self.pdf_studio.open {
                    self.recompile_pdf_studio(cx);
                }
            }
            Err(err) => {
                self.engine_status = Some(format!("Install failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn uninstall_engine_version_action(
        &mut self,
        engine_id: &str,
        version: &str,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = uninstall_engine_toolchain(engine_id, version) {
            self.engine_status = Some(format!("Remove failed: {err}"));
            cx.notify();
            return;
        }
        if let Some(cfg) = self.config.engines.get_mut(engine_id)
            && cfg.active_version.as_deref() == Some(version)
        {
            cfg.active_version = None;
            self.persist_config();
        }
        self.sync_active_engine_paths();
        self.refresh_preview_for_active(cx);
        if self.pdf_studio.open {
            self.recompile_pdf_studio(cx);
        }
        self.engine_status = Some(format!("Removed {engine_id} {version}."));
        cx.notify();
    }

    #[expect(clippy::unused_self)]
    pub(crate) fn browse_custom_engine_binary(
        &mut self,
        engine_id: String,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(format!("Select {engine_id} executable").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |shell, cx| {
                let entry = shell
                    .config
                    .engines
                    .entry(engine_id.clone())
                    .or_insert_with(EngineToolchainConfig::default);
                entry.custom_binary = Some(path.clone());
                shell.persist_config();
                shell.sync_active_engine_paths();
                shell.refresh_preview_for_active(cx);
                if shell.pdf_studio.open {
                    shell.recompile_pdf_studio(cx);
                }
                shell.engine_status = Some(format!(
                    "Configured custom {engine_id} binary: {}",
                    path.display()
                ));
                cx.notify();
            });
        })
        .detach();
    }

    /// Renders the Document Engines toolchain manager inside Settings -> Languages & LSP.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_engines_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Document Engines (Toolchains)"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                self.engine_status
                                    .clone()
                                    .unwrap_or_else(|| {
                                        "Manage external compiler binaries in ~/.folio/toolchains (no embedded fallback).".to_owned()
                                    }),
                            ),
                    ),
            )
            .child(
                Button::new("engines-refresh-catalog")
                    .outline()
                    .xsmall()
                    .icon(LucideIcon::RefreshCw)
                    .label(if self.engine_refreshing {
                        "Refreshing…"
                    } else {
                        "Refresh"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_engine_catalog(cx);
                    })),
            );

        let mut list = div().w_full().v_flex().gap_2();
        if self.engine_refreshing && self.engine_catalog.iter().all(|p| p.releases.is_empty()) {
            for i in 0..3 {
                list = list.child(
                    div()
                        .id(ElementId::Name(format!("engine-skeleton-{i}").into()))
                        .w_full()
                        .p_3()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .v_flex()
                        .gap_2()
                        .child(Skeleton::new().w(px(140.0)).h(px(14.0)))
                        .child(Skeleton::new().w(px(260.0)).h(px(12.0))),
                );
            }
        } else {
            for pkg in &self.engine_catalog {
                let resolved = self.resolved_engine(&pkg.id);
                let installed_versions = list_installed_engine_versions(&pkg.id);
                let is_installing = self.engine_installing.contains(&pkg.id);
                let latest_ver = pkg.releases.first().map(|r| r.version.clone());

                let (status_text, status_color) = match &resolved {
                    Some(res) => {
                        let origin = match res.source {
                            EngineToolchainSource::Managed => "Folio",
                            EngineToolchainSource::CustomPath => "Custom",
                            EngineToolchainSource::SystemPath => "PATH",
                        };
                        (format!("● {} ({origin})", res.version), cx.theme().success)
                    }
                    None => ("○ Not Installed".to_owned(), cx.theme().warning),
                };

                let id_install = pkg.id.clone();
                let id_browse = pkg.id.clone();

                let mut card = div()
                    .id(ElementId::Name(format!("engine-card-{}", pkg.id).into()))
                    .w_full()
                    .v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_0p5()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(cx.theme().foreground)
                                                    .child(pkg.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded(px(4.0))
                                                    .bg(cx.theme().secondary)
                                                    .text_xs()
                                                    .text_color(status_color)
                                                    .child(status_text),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(pkg.description.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .children(is_installing.then(|| {
                                        let prog = self.engine_install_progress.get(&pkg.id);
                                        let (pct, indeterminate) = progress_metrics(prog);
                                        ProgressCircle::new(ElementId::Name(
                                            format!("engine-circle-{}", pkg.id).into(),
                                        ))
                                        .xsmall()
                                        .loading(indeterminate)
                                        .value(pct)
                                        .color(cx.theme().primary)
                                    }))
                                    .child(
                                        Button::new(ElementId::Name(
                                            format!("engine-install-{}", pkg.id).into(),
                                        ))
                                        .primary()
                                        .xsmall()
                                        .label(if is_installing {
                                            "Installing…".to_owned()
                                        } else if let Some(ver) = &latest_ver {
                                            format!("Install {ver}")
                                        } else {
                                            "Install Latest".to_owned()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.install_engine_toolchain_action(
                                                id_install.clone(),
                                                None,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(
                                        Button::new(ElementId::Name(
                                            format!("engine-browse-{}", pkg.id).into(),
                                        ))
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::FolderOpen)
                                        .label("Locate…")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.browse_custom_engine_binary(
                                                id_browse.clone(),
                                                cx,
                                            );
                                        })),
                                    ),
                            ),
                    );

                if is_installing {
                    let prog = self.engine_install_progress.get(&pkg.id);
                    let (pct, indeterminate) = progress_metrics(prog);
                    let stage_label = format_install_progress(prog);
                    card = card.child(
                        div()
                            .w_full()
                            .v_flex()
                            .gap_1()
                            .child(
                                Progress::new(ElementId::Name(
                                    format!("engine-progress-{}", pkg.id).into(),
                                ))
                                .xsmall()
                                .loading(indeterminate)
                                .value(pct)
                                .color(cx.theme().primary),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(stage_label),
                            ),
                    );
                }

                if let Some(res) = &resolved {
                    card = card.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(format!("Binary: {}", res.binary_path.display())),
                    );
                }

                if !installed_versions.is_empty() {
                    let mut chips = div().w_full().h_flex().flex_wrap().gap_1p5();
                    for man in installed_versions {
                        let id_rm = pkg.id.clone();
                        let ver_rm = man.version.clone();
                        let ver_label = man.version.clone();
                        let is_active = resolved
                            .as_ref()
                            .is_some_and(|r| r.version == man.version);
                        chips = chips.child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .px_1p5()
                                .py_0p5()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().secondary)
                                .border_1()
                                .border_color(if is_active {
                                    cx.theme().primary
                                } else {
                                    cx.theme().border
                                })
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(ver_label)
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("engine-rm-{}-{}", pkg.id, man.version).into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.uninstall_engine_version_action(
                                            &id_rm,
                                            &ver_rm,
                                            cx,
                                        );
                                    })),
                                ),
                        );
                    }
                    card = card.child(chips);
                }

                list = list.child(card);
            }
        }

        div().w_full().v_flex().gap_3().child(header).child(list)
    }
}

fn progress_metrics(prog: Option<&EngineInstallProgress>) -> (f32, bool) {
    let Some(p) = prog else {
        return (0.0, true);
    };
    match (p.stage, p.total_bytes) {
        (EngineInstallStage::Downloading, Some(total)) if total > 0 => {
            #[expect(clippy::cast_precision_loss)]
            let pct = ((p.downloaded_bytes as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
            (pct, false)
        }
        _ => (0.0, true),
    }
}

#[expect(clippy::cast_precision_loss)]
fn format_install_progress(prog: Option<&EngineInstallProgress>) -> String {
    let Some(p) = prog else {
        return "Connecting to GitHub Releases…".to_owned();
    };
    match p.stage {
        EngineInstallStage::Downloading => {
            let dl_mb = p.downloaded_bytes as f64 / (1024.0 * 1024.0);
            if let Some(total) = p.total_bytes.filter(|t| *t > 0) {
                let total_mb = total as f64 / (1024.0 * 1024.0);
                let pct = (p.downloaded_bytes as f64 / total as f64) * 100.0;
                format!("Downloading {pct:.0}% ({dl_mb:.1} / {total_mb:.1} MB)")
            } else {
                format!("Downloading ({dl_mb:.1} MB)…")
            }
        }
        EngineInstallStage::Extracting => "Extracting archive…".to_owned(),
        EngineInstallStage::Verifying => "Verifying binary…".to_owned(),
    }
}
