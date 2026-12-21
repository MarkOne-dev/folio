//! Presentation & application actions for Document Engine toolchains (`typst`, `tectonic`, `pandoc`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, EngineInstallStage, EngineRegistryPackage, EngineToolchainSource,
    ResolvedEngineToolchain, fetch_engine_catalog, fetch_engine_releases_for_repo,
    install_engine_toolchain_with_progress, list_installed_engine_versions, resolve_active_engine,
    system_install_command, uninstall_engine_toolchain,
};
use folio_settings::config::EngineToolchainConfig;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::Input;
use gpui_kit::component::marker::{Marker, MarkerContent, MarkerLoadingStyle};
use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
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

    /// Synchronizes all shared dynamic binary slots, in-memory toolchain caches, and workspace root.
    pub(crate) fn sync_active_engine_paths(&mut self) {
        self.engine_resolved_cache.clear();
        self.engine_installed_versions_cache.clear();
        for pkg in &self.engine_catalog {
            let resolved = self.resolved_engine(&pkg.id);
            let versions = list_installed_engine_versions(&pkg.id);
            self.engine_resolved_cache.insert(pkg.id.clone(), resolved);
            self.engine_installed_versions_cache
                .insert(pkg.id.clone(), versions);
        }
        for (engine_id, slot) in &self.active_engine_binaries {
            let resolved = self
                .engine_resolved_cache
                .get(engine_id)
                .and_then(|r| r.as_ref())
                .map(|r| r.binary_path.clone())
                .or_else(|| self.resolved_engine(engine_id).map(|r| r.binary_path));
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
        folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
        self.sync_active_engine_paths();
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
                shell.sync_active_engine_paths();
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
        if self.new_project_open {
            self.new_project_error = None;
        }
        cx.notify();

        let cached_pkg = self.engine_catalog.iter().find(|p| p.id == engine_id);
        let cached_repo = cached_pkg.map(|p| p.repo.clone());
        let cached_release = cached_pkg.and_then(|p| {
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
            struct DoneGuard(Arc<AtomicBool>);
            impl Drop for DoneGuard {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::Release);
                }
            }
            let _done_guard = DoneGuard(done_bg);

            let release = if let Some(r) = cached_release {
                r
            } else {
                let releases = if let Some(repo) = cached_repo.as_deref() {
                    fetch_engine_releases_for_repo(&id_bg, repo).0
                } else {
                    fetch_engine_catalog()
                        .into_iter()
                        .find(|p| p.id == id_bg)
                        .map(|p| p.releases)
                        .unwrap_or_default()
                };
                if let Some(ver) = pref_bg.as_deref() {
                    releases
                        .into_iter()
                        .find(|r| r.version == ver)
                        .ok_or_else(|| format!("Release '{ver}' not found for '{id_bg}'"))?
                } else {
                    releases.into_iter().next().ok_or_else(|| {
                        format!("No compatible release found for '{id_bg}' on this OS/arch")
                    })?
                }
            };

            install_engine_toolchain_with_progress(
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
            .map_err(|e| e.to_string())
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
                folio_extensions::infrastructure::engine_registry::invalidate_installed_engine_cache(
                    &manifest.engine_id,
                );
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
                let msg = format!("Install failed: {err}");
                if self.new_project_open {
                    self.new_project_error = Some(format!("Install failed ({engine_id}): {err}"));
                }
                self.engine_status = Some(msg);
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

    pub(crate) fn clear_custom_engine_binary(&mut self, engine_id: &str, cx: &mut Context<Self>) {
        if let Some(cfg) = self.config.engines.get_mut(engine_id) {
            cfg.custom_binary = None;
            self.persist_config();
        }
        self.sync_active_engine_paths();
        self.refresh_preview_for_active(cx);
        if self.pdf_studio.open {
            self.recompile_pdf_studio(cx);
        }
        self.engine_status = Some(format!("Cleared custom {engine_id} binary."));
        cx.notify();
    }

    /// Renders the Document Engines toolchain manager inside Settings -> Engines & LSP,
    /// matching the LSP & ACP registry card layout.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_engines_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.engine_catalog.len();
        let installed_count = self
            .engine_catalog
            .iter()
            .filter(|p| {
                self.engine_resolved_cache
                    .get(&p.id)
                    .is_some_and(Option::is_some)
            })
            .count();
        let needle = self.engine_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&EngineRegistryPackage> = self
            .engine_catalog
            .iter()
            .filter(|pkg| {
                let is_installed = self
                    .engine_resolved_cache
                    .get(&pkg.id)
                    .is_some_and(Option::is_some);
                let matches_tab = match self.engine_only_installed {
                    None => true,
                    Some(want) => is_installed == want,
                };
                let matches_query = needle.is_empty()
                    || pkg.name.to_ascii_lowercase().contains(&needle)
                    || pkg.id.to_ascii_lowercase().contains(&needle)
                    || pkg.description.to_ascii_lowercase().contains(&needle)
                    || pkg.repo.to_ascii_lowercase().contains(&needle)
                    || pkg
                        .extensions
                        .iter()
                        .any(|e| e.to_ascii_lowercase().contains(&needle));
                matches_tab && matches_query
            })
            .take(50)
            .collect();

        let refresh_btn = if self.engine_refreshing {
            Button::new("engines-refresh-catalog")
                .outline()
                .xsmall()
                .loading(true)
                .label("Refreshing…")
        } else {
            Button::new("engines-refresh-catalog")
                .outline()
                .xsmall()
                .icon(LucideIcon::RefreshCw)
                .label("Refresh")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_engine_catalog(cx);
                }))
        };

        let mut list = div().w_full().v_flex().gap_2();
        if self.engine_refreshing && self.engine_catalog.iter().all(|p| p.releases.is_empty()) {
            for i in 0..4 {
                list = list.child(
                    div()
                        .id(ElementId::Name(format!("engine-skeleton-{i}").into()))
                        .w_full()
                        .p_3()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .v_flex()
                                .gap_2()
                                .child(Skeleton::new().w(px(160.0)).h(px(14.0)).rounded(cx.theme().radius))
                                .child(Skeleton::new().secondary().w_3_4().h(px(11.0)).rounded(cx.theme().radius)),
                        )
                        .child(Skeleton::new().w(px(72.0)).h(px(24.0)).rounded(cx.theme().radius)),
                );
            }
        } else if filtered.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .p_6()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No matching document engines found. Click Refresh to sync from aqua-registry."),
            );
        } else {
            for pkg in filtered {
                list = list.child(self.render_engine_card(pkg, cx));
            }
        }

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{total} document engines · {installed_count} installed"
                            )),
                    )
                    .child(refresh_btn),
            )
            .children(self.engine_status.as_ref().map(|msg| {
                let is_busy = self.engine_refreshing || !self.engine_installing.is_empty();
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().primary.opacity(0.08))
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .children(is_busy.then(|| {
                        ProgressCircle::new("engine-status-progress")
                            .xsmall()
                            .loading(true)
                            .color(cx.theme().primary)
                    }))
                    .child(msg.clone())
            }))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.engine_filter_input)))
                    .child(
                        Button::new("engine-filter-all")
                            .outline()
                            .xsmall()
                            .selected(self.engine_only_installed.is_none())
                            .label("All")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine_only_installed = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("engine-filter-installed")
                            .outline()
                            .xsmall()
                            .selected(self.engine_only_installed == Some(true))
                            .label("Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine_only_installed = Some(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("engine-filter-missing")
                            .outline()
                            .xsmall()
                            .selected(self.engine_only_installed == Some(false))
                            .label("Not Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine_only_installed = Some(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
    }

    #[expect(clippy::too_many_lines)]
    fn render_engine_card(
        &self,
        pkg: &EngineRegistryPackage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let resolved = self
            .engine_resolved_cache
            .get(&pkg.id)
            .and_then(|r| r.as_ref());
        let installed_versions = self
            .engine_installed_versions_cache
            .get(&pkg.id)
            .map_or(&[][..], Vec::as_slice);
        let is_installing = self.engine_installing.contains(&pkg.id);
        let latest_ver = pkg.releases.first().map(|r| r.version.clone());

        let (border_color, card_bg) = if is_installing {
            (
                cx.theme().primary.opacity(0.60),
                cx.theme().primary.opacity(0.05),
            )
        } else {
            (cx.theme().border, cx.theme().secondary)
        };

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(pkg.name.clone()),
            );

        if let Some(ver) = resolved
            .as_ref()
            .map(|r| r.version.clone())
            .or_else(|| latest_ver.clone())
        {
            title_row = title_row.child(Tag::secondary().outline().xsmall().child(ver));
        }

        title_row = title_row.child(Tag::secondary().outline().xsmall().child(pkg.source.clone()));

        for ext in pkg.extensions.iter().take(3) {
            title_row = title_row.child(
                Tag::secondary()
                    .outline()
                    .xsmall()
                    .child(format!(".{ext}")),
            );
        }

        let mut os_icons = div().h_flex().items_center().gap_1();
        if pkg.platforms.linux {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Linux)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if pkg.platforms.macos {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::MacOs)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        if pkg.platforms.windows {
            os_icons = os_icons.child(
                Icon::new(FolioIcon::Windows)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            );
        }

        let origin_tag = match resolved.as_ref().map(|r| r.source) {
            Some(EngineToolchainSource::Managed) => Some(
                Tag::success()
                    .outline()
                    .rounded_full()
                    .xsmall()
                    .child("Installed · Folio"),
            ),
            Some(EngineToolchainSource::CustomPath) => Some(
                Tag::info()
                    .outline()
                    .rounded_full()
                    .xsmall()
                    .child("Custom"),
            ),
            Some(EngineToolchainSource::SystemPath) => Some(
                Tag::success()
                    .outline()
                    .rounded_full()
                    .xsmall()
                    .child("Installed · PATH"),
            ),
            None => None,
        };

        let mut meta_row = div()
            .h_flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .child(os_icons)
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(pkg.repo.clone()),
            );

        if let Some(tag) = origin_tag {
            meta_row = meta_row.child(tag);
        }

        let is_system_installed =
            resolved.is_some_and(|r| r.source == EngineToolchainSource::SystemPath);
        let is_custom_path =
            resolved.is_some_and(|r| r.source == EngineToolchainSource::CustomPath);
        let id_install = pkg.id.clone();
        let id_browse = pkg.id.clone();
        let id_clear = pkg.id.clone();

        let mut card = div()
            .id(ElementId::Name(format!("engine-card-{}", pkg.id).into()))
            .w_full()
            .v_flex()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .v_flex()
                            .gap_1()
                            .child(title_row)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(pkg.description.clone()),
                            )
                            .child(meta_row),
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
                            .children(system_install_command(&pkg.id).map(|sys| {
                                let pkg_id_sys = pkg.id.clone();
                                let (sys_cmd, hover_title) = if is_system_installed {
                                    (
                                        sys.uninstall_command,
                                        format!("Uninstall via {} ({})", sys.os_label, sys.manager),
                                    )
                                } else {
                                    (
                                        sys.install_command,
                                        format!("Install via {} ({})", sys.os_label, sys.manager),
                                    )
                                };
                                let btn_base = Button::new(ElementId::Name(
                                    format!("engine-sys-pkg-{pkg_id_sys}").into(),
                                ));
                                let btn = if is_system_installed {
                                    btn_base
                                        .danger()
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::Trash)
                                        .label(sys.manager)
                                } else {
                                    btn_base
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::Terminal)
                                        .label(sys.manager)
                                };
                                let hover_cmd = sys_cmd.clone();
                                let btn = btn.on_click(cx.listener(move |this, _, window, cx| {
                                    folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
                                    this.settings_open = false;
                                    this.run_command_in_bottom_terminal(&sys_cmd, window, cx);
                                }));
                                HoverCard::new(ElementId::Name(
                                    format!("engine-sys-hover-{pkg_id_sys}").into(),
                                ))
                                .trigger(btn)
                                .content(move |_, _, cx| {
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .p_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().foreground)
                                                .child(hover_title.clone()),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded(cx.theme().radius)
                                                .bg(cx.theme().muted)
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(hover_cmd.clone()),
                                        )
                                        .into_any_element()
                                })
                            }))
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
                            )
                            .children(is_custom_path.then(|| {
                                Button::new(ElementId::Name(
                                    format!("engine-clear-{}", pkg.id).into(),
                                ))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .label("Clear")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.clear_custom_engine_binary(&id_clear, cx);
                                }))
                            })),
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
                        Marker::new()
                            .id(ElementId::Name(
                                format!("engine-marker-{}", pkg.id).into(),
                            ))
                            .loading(true)
                            .with_loading_style(MarkerLoadingStyle::Shimmer)
                            .content(MarkerContent::new().text(stage_label)),
                    ),
            );
        }

        if let Some(res) = resolved {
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
                let is_active = resolved.is_some_and(|r| r.version == man.version);
                chips = chips.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().background)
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

        card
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
