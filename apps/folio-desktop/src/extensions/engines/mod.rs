//! Presentation & application actions for Document Engine toolchains (`typst`, `tectonic`, `pandoc`).

mod card;
mod views;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::shell::FolioShell;
use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, ResolvedEngineToolchain, fetch_engine_catalog,
    fetch_engine_releases_for_repo, install_engine_toolchain_with_progress,
    list_installed_engine_versions, resolve_active_engine, uninstall_engine_toolchain,
};
use folio_settings::config::EngineToolchainConfig;
use gpui_kit::gpui::{Context, PathPromptOptions};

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

        let task = cx
            .background_executor()
            .spawn(async move { fetch_engine_catalog() });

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
        result: Result<
            folio_extensions::infrastructure::engine_registry::EngineToolchainManifest,
            String,
        >,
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
            shell_retrigger_preview(self, cx);
        }
        self.engine_status = Some(format!("Cleared custom {engine_id} binary."));
        cx.notify();
    }

    /// Automatically installs missing required toolchains (`typst`, `pandoc`) and default fonts
    /// on startup so the workspace is ready out of the box across Windows, macOS, and Linux.
    pub(crate) fn bootstrap_required_toolchains(&mut self, cx: &mut Context<Self>) {
        for engine_id in ["typst", "pandoc"] {
            if self.resolved_engine(engine_id).is_none() {
                self.install_engine_toolchain_action(engine_id.to_owned(), None, cx);
            }
        }
        cx.background_executor()
            .spawn(async {
                ensure_default_fonts_installed();
            })
            .detach();
    }
}

fn shell_retrigger_preview(shell: &mut FolioShell, cx: &mut Context<FolioShell>) {
    if shell.pdf_studio.open {
        shell.recompile_pdf_studio(cx);
    }
}

fn ensure_default_fonts_installed() {
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let fonts_dir = home.join(".folio").join("fonts");
    if std::fs::create_dir_all(&fonts_dir).is_err() {
        return;
    }
    let has_fonts = std::fs::read_dir(&fonts_dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf")
                })
        })
    });
    if has_fonts {
        return;
    }

    let Ok(client) = reqwest::blocking::Client::builder()
        .user_agent("Folio-Desktop")
        .timeout(Duration::from_secs(30))
        .build()
    else {
        return;
    };
    let Ok(resp) = client
        .get("https://api.github.com/repos/rsms/inter/releases/latest")
        .send()
    else {
        return;
    };
    let Ok(json) = resp.json::<serde_json::Value>() else {
        return;
    };
    let Some(zip_url) = json
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let name = asset.get("name")?.as_str()?;
                if std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
                {
                    asset.get("browser_download_url")?.as_str().map(str::to_owned)
                } else {
                    None
                }
            })
        })
    else {
        return;
    };

    let Ok(zip_bytes) = client.get(&zip_url).send().and_then(reqwest::blocking::Response::bytes)
    else {
        return;
    };
    let tmp_dir = std::env::temp_dir().join(format!("folio-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    if std::fs::create_dir_all(&tmp_dir).is_err() {
        return;
    }
    let zip_path = tmp_dir.join("inter.zip");
    if std::fs::write(&zip_path, &zip_bytes).is_err() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return;
    }
    let extract_dir = tmp_dir.join("out");
    let _ = std::fs::create_dir_all(&extract_dir);

    let extracted = extract_zip_cross_platform(&zip_path, &extract_dir);
    if extracted {
        copy_font_files_recursive(&extract_dir, &fonts_dir);
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn extract_zip_cross_platform(zip_path: &std::path::Path, dest: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let src = zip_path.to_string_lossy().replace('\'', "''");
        let dst = dest.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Expand-Archive -LiteralPath '{src}' -DestinationPath '{dst}' -Force"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("tar")
            .arg("-xf")
            .arg(zip_path)
            .arg("-C")
            .arg(dest)
            .status()
            .is_ok_and(|s| s.success())
    }
}

fn copy_font_files_recursive(src: &std::path::Path, dst: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(src) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_font_files_recursive(&path, dst);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf"))
            && let Some(file_name) = path.file_name()
        {
            let _ = std::fs::copy(&path, dst.join(file_name));
        }
    }
}
