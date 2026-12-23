//! Presentation/application state for the Intelligence bounded context.

use crate::intelligence::diagnostics::{UnifiedDiagnostic, unify_diagnostics};
use crate::intelligence::lsp_editor::{FolioLspEditorProvider, sync_unified_diagnostics_to_editor};
use crate::shell::FolioShell;
use folio_extensions::infrastructure::lsp_registry::{
    LspCompatibility, LspRegistryPackage, discover_installed_lsp_names,
    discover_installed_lsp_versions, fetch_lsp_registry, install_lsp_package,
    preferred_lsp_names_for_extension, resolve_lsp_command, uninstall_lsp_package,
};
use folio_intelligence::infrastructure::lsp::{LspClientHandle, LspEvent};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::gpui::{Anchor, ClickEvent, Context, ElementId, IntoElement as _, Window};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

impl FolioShell {
    pub(crate) fn toggle_diagnostics(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.diagnostics_open = !self.diagnostics_open;
        if self.diagnostics_open {
            self.terminal_open = false;
        }
        cx.notify();
    }

    pub(crate) fn set_diagnostics_filter(
        &mut self,
        filter: crate::intelligence::diagnostics_panel::DiagnosticsFilter,
        cx: &mut Context<Self>,
    ) {
        self.diagnostics_filter = filter;
        cx.notify();
    }

    pub(crate) fn toggle_diagnostics_active_file_only(&mut self, cx: &mut Context<Self>) {
        self.diagnostics_active_file_only = !self.diagnostics_active_file_only;
        cx.notify();
    }

    pub(crate) fn toggle_diagnostics_file_collapsed(
        &mut self,
        doc_id: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.diagnostics_collapsed_files.remove(doc_id) {
            self.diagnostics_collapsed_files.insert(doc_id.to_owned());
        }
        cx.notify();
    }

    pub(crate) fn jump_to_diagnostic(
        &mut self,
        doc_id: &str,
        line: u32,
        col: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_document_path(Path::new(doc_id), window, cx);
        if let Some(pane_id) = self.pane_tree.focused()
            && let Some(pe) = self.pane_editors.get(&pane_id)
        {
            pe.editor.update(cx, |state, cx| {
                state.set_cursor_position(
                    gpui_kit::component::input::Position::new(
                        line.saturating_sub(1),
                        col.saturating_sub(1),
                    ),
                    window,
                    cx,
                );
            });
        }
    }

    pub(crate) fn ensure_lsp_animation_ticker(&mut self, cx: &mut Context<Self>) {
        if self.lsp_anim_task.is_some() {
            return;
        }
        self.lsp_anim_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let keep_running = this
                    .update(cx, |shell, cx| {
                        let now = std::time::Instant::now();
                        shell
                            .lsp_recent_reactions
                            .retain(|_, (_, _, ts)| now.duration_since(*ts).as_millis() < 2400);
                        shell
                            .acp_recent_reactions
                            .retain(|_, (_, _, ts)| now.duration_since(*ts).as_millis() < 2400);
                        shell
                            .icon_theme_recent_reactions
                            .retain(|_, (_, _, ts)| now.duration_since(*ts).as_millis() < 2400);
                        let active = !shell.lsp_recent_reactions.is_empty()
                            || !shell.acp_recent_reactions.is_empty()
                            || !shell.icon_theme_recent_reactions.is_empty();
                        if active {
                            cx.notify();
                        } else {
                            shell.lsp_anim_task = None;
                        }
                        active
                    })
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    pub(crate) fn refresh_lsp_registry(&mut self, cx: &mut Context<Self>) {
        if self.lsp_refreshing {
            return;
        }
        self.lsp_refreshing = true;
        self.lsp_registry_status = Some("Fetching mason-registry…".to_owned());
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { fetch_lsp_registry() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.lsp_refreshing = false;
                match res {
                    Ok(pkgs) => {
                        shell.installed_lsp_names = discover_installed_lsp_names(&pkgs);
                        shell.installed_lsp_versions = discover_installed_lsp_versions();
                        shell.lsp_registry_status =
                            Some(format!("Loaded {} language servers", pkgs.len()));
                        shell.lsp_registry = pkgs;
                    }
                    Err(err) => {
                        shell.lsp_registry_status = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn install_lsp_server(&mut self, pkg: LspRegistryPackage, cx: &mut Context<Self>) {
        let name = pkg.name.clone();
        if self.installing_lsp_names.contains(&name) {
            return;
        }
        match pkg.check_compatibility() {
            LspCompatibility::Supported => {}
            LspCompatibility::UnsupportedPlatform { reason } => {
                self.lsp_registry_status = Some(format!("{name}: {reason}"));
                self.lsp_recent_reactions
                    .insert(name, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
            LspCompatibility::MissingTool { tool } => {
                let reason = format!("Requires `{tool}` on PATH");
                self.lsp_registry_status = Some(format!("{name}: {reason}"));
                self.lsp_recent_reactions
                    .insert(name, (false, Some(reason), std::time::Instant::now()));
                self.ensure_lsp_animation_ticker(cx);
                cx.notify();
                return;
            }
        }
        self.installing_lsp_names.insert(name.clone());
        self.lsp_install_progress
            .insert(name.clone(), (15.0, format!("Downloading {name}…")));
        self.lsp_registry_status = Some(format!("Installing {name}…"));
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();

        let name_tick = name.clone();
        cx.spawn(async move |this, cx| {
            for (pct, label) in [
                (35.0, format!("Downloading {name_tick}…")),
                (60.0, format!("Extracting {name_tick}…")),
                (85.0, format!("Configuring {name_tick}…")),
            ] {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(600))
                    .await;
                let keep_going = this
                    .update(cx, |shell, cx| {
                        if !shell.installing_lsp_names.contains(&name_tick) {
                            return false;
                        }
                        shell
                            .lsp_install_progress
                            .insert(name_tick.clone(), (pct, label));
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { install_lsp_package(&pkg) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.installing_lsp_names.remove(&name);
                shell.lsp_install_progress.remove(&name);
                match res {
                    Ok(_) => {
                        shell.installed_lsp_names =
                            discover_installed_lsp_names(&shell.lsp_registry);
                        shell.installed_lsp_versions = discover_installed_lsp_versions();
                        shell.lsp_registry_status = Some(format!("Installed {name}"));
                        shell
                            .lsp_recent_reactions
                            .insert(name, (true, None, std::time::Instant::now()));
                        shell.attach_lsp_to_open_editors(cx);
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        shell.lsp_registry_status = Some(format!("Failed {name}: {msg}"));
                        shell
                            .lsp_recent_reactions
                            .insert(name, (false, Some(msg), std::time::Instant::now()));
                    }
                }
                shell.ensure_lsp_animation_ticker(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn uninstall_lsp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        self.lsp_clients.remove(name);
        if let Err(err) = uninstall_lsp_package(name) {
            let msg = err.to_string();
            self.lsp_registry_status = Some(msg.clone());
            self.lsp_recent_reactions.insert(
                name.to_owned(),
                (false, Some(msg), std::time::Instant::now()),
            );
        } else {
            self.installed_lsp_names.remove(name);
            self.installed_lsp_versions.remove(name);
            self.lsp_registry_status = Some(format!("Removed {name}"));
            self.lsp_recent_reactions.insert(
                name.to_owned(),
                (true, Some("Removed".to_owned()), std::time::Instant::now()),
            );
        }
        self.ensure_lsp_animation_ticker(cx);
        cx.notify();
    }

    pub(crate) fn attach_lsp_to_open_editors(&mut self, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|w| w.root().to_path_buf()) else {
            return;
        };
        if !self.is_workspace_trusted(&ws_root) {
            return;
        }
        let open_docs: Vec<(PathBuf, String)> = self
            .pane_editors
            .values()
            .filter_map(|pe| {
                let doc_id = pe.doc_id.as_ref()?;
                let text = pe.editor.read(cx).value().to_string();
                Some((ws_root.join(doc_id.as_str()), text))
            })
            .collect();
        for (abs_path, text) in open_docs {
            self.notify_lsp_document(&abs_path, &text, false, cx);
        }
    }

    pub(crate) fn drain_lsp_events(&mut self, cx: &mut Context<Self>) {
        let mut updated_paths: Vec<PathBuf> = Vec::new();
        while let Ok(ev) = self.lsp_event_rx.try_recv() {
            match ev {
                LspEvent::Diagnostics {
                    server,
                    path,
                    items,
                } => {
                    if items.is_empty() {
                        self.lsp_diagnostics.remove(&path);
                    } else {
                        self.lsp_diagnostics.insert(
                            path.clone(),
                            items.into_iter().map(|i| (server.clone(), i)).collect(),
                        );
                    }
                    updated_paths.push(path);
                }
            }
        }
        if !updated_paths.is_empty() {
            self.sync_all_editor_diagnostics(cx);
        }
    }

    pub(crate) fn unified_diagnostics(&self) -> Vec<UnifiedDiagnostic> {
        let mut texts: HashMap<String, String> = HashMap::new();
        if let Some(ws) = &self.workspace {
            for diag in &self.diagnostics {
                let id_str = diag.document_id().as_str();
                if !texts.contains_key(id_str)
                    && let Some(buf) = ws.buffer(diag.document_id())
                {
                    texts.insert(id_str.to_owned(), buf.text());
                }
            }
        }
        let ws_root = self
            .workspace
            .as_ref()
            .map(folio_authoring::workspace::Workspace::root);
        unify_diagnostics(
            &self.diagnostics,
            &self.lsp_diagnostics,
            ws_root,
            |doc_id| texts.get(doc_id).map_or("", String::as_str),
            |msg| self.t(msg),
        )
    }

    pub(crate) fn sync_all_editor_diagnostics(&mut self, cx: &mut Context<Self>) {
        let unified = self.unified_diagnostics();
        let updates: Vec<_> = self
            .pane_editors
            .iter()
            .filter_map(|(pane_id, pe)| {
                let doc_id = pe.doc_id.as_ref()?;
                let decos = sync_unified_diagnostics_to_editor(
                    &pe.editor,
                    doc_id.as_str(),
                    &unified,
                    cx,
                );
                Some((*pane_id, decos))
            })
            .collect();
        for (pane_id, decos) in updates {
            if let Some(pe) = self.pane_editors.get_mut(&pane_id) {
                pe.overview_decos = decos;
            }
        }
    }

    pub(crate) fn notify_lsp_document(
        &mut self,
        abs_path: &Path,
        text: &str,
        is_save: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(ws_root) = self.workspace.as_ref().map(|w| w.root().to_path_buf()) else {
            return;
        };
        if !self.is_workspace_trusted(&ws_root) {
            return;
        }
        let ext = abs_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let candidates = preferred_lsp_names_for_extension(ext);
        if candidates.is_empty() {
            return;
        }
        let Some(pkg) = candidates.iter().find_map(|name| {
            self.lsp_registry
                .iter()
                .find(|p| p.name == *name && self.installed_lsp_names.contains(&p.name))
                .cloned()
        }) else {
            return;
        };
        let server_name = pkg.name.clone();
        if !self.lsp_clients.contains_key(&server_name)
            && let Some(cmd) = resolve_lsp_command(&pkg)
        {
            let handle = LspClientHandle::spawn(cmd, &ws_root, self.lsp_event_tx.clone());
            self.lsp_clients.insert(server_name.clone(), handle);
        }
        let Some(client) = self.lsp_clients.get(&server_name).cloned() else {
            return;
        };
        let path_owned = abs_path.to_path_buf();
        let entry = self.lsp_doc_versions.entry(path_owned.clone()).or_insert(0);
        if *entry == 0 {
            *entry = 1;
            client.did_open(path_owned.clone(), ext.to_owned(), text.to_owned());
        } else if is_save {
            client.did_save(path_owned.clone());
        } else {
            *entry += 1;
            client.did_change(path_owned.clone(), *entry, text.to_owned());
        }

        let provider = FolioLspEditorProvider::new(client, path_owned.clone());
        for pe in self.pane_editors.values() {
            if let Some(doc_id) = &pe.doc_id
                && ws_root.join(doc_id.as_str()) == path_owned
            {
                pe.editor.update(cx, |state, _cx| {
                    let lsp = state.lsp_mut();
                    lsp.completion_provider = Some(provider.clone());
                    lsp.hover_provider = Some(provider.clone());
                    lsp.definition_provider = Some(provider.clone());
                    lsp.semantic_tokens_provider = Some(provider.clone());
                });
            }
        }

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.drain_lsp_events(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn maybe_suggest_missing_lsp(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        struct MissingLspNotification;

        if !self.config.general.suggest_missing_lsp {
            return;
        }
        let Some(ext) = relative_path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|e| !e.is_empty())
        else {
            return;
        };
        if self.prompted_lsp_suggestions.contains(&ext)
            || self
                .config
                .general
                .ignored_lsp_suggestions
                .iter()
                .any(|ignored| ignored.eq_ignore_ascii_case(&ext))
        {
            return;
        }

        let candidates = preferred_lsp_names_for_extension(&ext);
        if candidates.is_empty() {
            return;
        }
        if candidates.iter().any(|name| {
            self.installed_lsp_names.contains(*name) || self.installing_lsp_names.contains(*name)
        }) {
            return;
        }

        let Some(pkg) = candidates.iter().find_map(|name| {
            self.lsp_registry
                .iter()
                .find(|p| p.name == *name)
                .cloned()
        }) else {
            return;
        };

        self.prompted_lsp_suggestions.insert(ext.clone());

        let shell_for_install = cx.weak_entity();
        let shell_for_ignore = cx.weak_entity();
        let pkg_for_install = pkg.clone();
        let pkg_name_label = pkg.name.clone();
        let ext_for_ignore = ext.clone();
        let ext_for_label = ext.clone();

        let notification = Notification::new()
            .id1::<MissingLspNotification>(ElementId::Name(format!("missing-lsp-{ext}").into()))
            .with_type(NotificationType::Info)
            .placement(Anchor::BottomRight)
            .title(format!("Language server for .{ext}"))
            .message(format!(
                "Install {} for diagnostics, hover, and autocomplete?",
                pkg.name
            ))
            .content(move |_, _, cx| {
                let shell_weak = shell_for_ignore.clone();
                let ext_ignore = ext_for_ignore.clone();
                let notif_entity = cx.entity();
                Button::new(ElementId::Name(
                    format!("missing-lsp-ignore-{ext_for_label}").into(),
                ))
                .ghost()
                .xsmall()
                .label(format!("Don't ask again for .{ext_for_label}"))
                .on_click(move |_, win, app| {
                    let ext_val = ext_ignore.clone();
                    let _ = shell_weak.update(app, |shell, _| {
                        if !shell
                            .config
                            .general
                            .ignored_lsp_suggestions
                            .iter()
                            .any(|s| s.eq_ignore_ascii_case(&ext_val))
                        {
                            shell.config.general.ignored_lsp_suggestions.push(ext_val);
                            shell.persist_config();
                        }
                    });
                    notif_entity.update(app, |notif, cx| notif.dismiss(win, cx));
                })
                .into_any_element()
            })
            .action(move |_, _, cx| {
                let shell_weak = shell_for_install.clone();
                let pkg_install = pkg_for_install.clone();
                let notif_entity = cx.entity();
                Button::new("missing-lsp-install-btn")
                    .primary()
                    .label(format!("Install {pkg_name_label}"))
                    .on_click(move |_, win, app| {
                        let pkg = pkg_install.clone();
                        let _ = shell_weak.update(app, |shell, cx| {
                            shell.install_lsp_server(pkg, cx);
                        });
                        notif_entity.update(app, |notif, cx| notif.dismiss(win, cx));
                    })
            });

        window.push_notification(notification, cx);
    }
}
