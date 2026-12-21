//! Presentation/application state for the Authoring bounded context.

use crate::authoring::file_tree::FileTree;
use crate::authoring::preview::PreviewContent;
use crate::authoring::project_search::search_workspace;
use crate::shell::{FolioShell, SidebarMode};
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::infrastructure::hooks::ensure_workspace_cli_hooks_for_agents;
use folio_agent::infrastructure::skills::{discover_skills, ensure_essential_folio_skills};
use folio_agent::infrastructure::threads::detect_external_agents;
use folio_authoring::typst::{
    inspect_style_typ, parse_style_typ,
};
use folio_authoring::workspace::{
    ProjectArchitecture, Workspace, WorkspaceEvent, WorkspaceWatcher,
    scaffold_project_with_architecture,
};
use folio_kernel::{
    DocumentId,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::{GitCliProvider, VcsProvider, layout_graph};
use gpui_kit::gpui::{
    ClickEvent, Context, Focusable as _, KeyDownEvent, PathPromptOptions, Window,
};
use std::collections::BTreeSet;
use std::path::Path;


impl FolioShell {
    pub(crate) fn toggle_file_find(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pane_id) = self.pane_tree.focused()
            && let Some(pe) = self.pane_editors.get(&pane_id)
        {
            let handle = pe.editor.read(cx).focus_handle(cx);
            handle.focus(window, cx);
            window.dispatch_action(Box::new(gpui_kit::component::input::Search), cx);
        }
    }

    pub(crate) fn open_new_project_modal(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.app_menu_open = false;
        self.new_project_open = true;
        self.new_project_error = None;
        let placeholder = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_NAME_PLACEHOLDER));
        self.new_project_name_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_new_project_modal(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.new_project_open = false;
        self.new_project_error = None;
        cx.notify();
    }

    pub(crate) fn on_new_project_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.new_project_open = false;
            self.new_project_error = None;
            cx.notify();
        }
    }

    pub(crate) fn browse_new_project_dir(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t(&LocalizedMessage::new(keys::PROJECT_NEW_LOCATION))),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |shell, cx| {
                    shell.new_project_parent_dir = dir;
                    shell.new_project_error = None;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn create_new_project(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_project_name_input.read(cx).value().to_string();
        let engine_id = self.new_project_template_id.clone();
        let engine_name = self
            .template_registry
            .find(&engine_id)
            .map(|t| t.title().to_owned())
            .or_else(|| {
                self.engine_catalog
                    .iter()
                    .find(|p| p.id == engine_id)
                    .map(|p| p.name.clone())
            })
            .unwrap_or_else(|| engine_id.clone());
        let architecture = match engine_id.as_str() {
            "dual" | "hybrid" | "markdown" => ProjectArchitecture::Native,
            _ => self.new_project_architecture,
        };
        match scaffold_project_with_architecture(
            &self.new_project_parent_dir,
            &name,
            &engine_id,
            &engine_name,
            architecture,
            &self.template_registry,
            self.new_project_init_git,
        ) {
            Ok(result) => {
                self.new_project_open = false;
                self.new_project_error = None;
                self.new_project_name_input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
                self.load_workspace(&result.root, window, cx);
                self.open_document_path(&result.entry_file, window, cx);
            }
            Err(err) => {
                self.new_project_error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    #[expect(clippy::unused_self)]
    pub(crate) fn prompt_open_folder(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(root) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.load_workspace(&root, window, cx);
            });
        })
        .detach();
    }

    pub(crate) fn load_workspace(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(workspace) = Workspace::open(root) else {
            return;
        };

        let status = GitCliProvider::new().status(workspace.root()).ok();
        self.git_branch = status
            .as_ref()
            .and_then(|s| s.branch().map(ToOwned::to_owned));
        self.git_status = status;
        self.commit_graph = layout_graph(
            GitCliProvider::new()
                .commit_log(workspace.root(), 100)
                .unwrap_or_default(),
        );
        self.selected_commit = None;
        self.active_diff = None;
        self.git_graph_open = false;
        self.git_charts_open = false;
        self.repo_insights = None;
        self.insights_loading = false;
        self.uncommitted_view_open = false;
        self.git_collapsed_dirs.clear();
        self.git_can_uncommit = false;
        self.pane_tree.clear();
        self.pane_editors.clear();
        self.pane_preview_scrolls.clear();
        self.doc_previews.clear();
        self.pending_editor_reloads.clear();
        self.diagnostics.clear();
        self.preview = PreviewContent::Empty;
        self.status_error = None;
        self.pty_sessions.retain(|k, _| {
            !k.starts_with("__bottom_terminal_") && !k.starts_with("__center_terminal_")
        });
        self.bottom_terminals.clear();
        self.active_bottom_terminal = 0;
        self.terminal_zoomed = false;
        self.workspace_watcher = WorkspaceWatcher::watch(workspace.root()).ok();
        self.watcher_task = self.workspace_watcher.as_ref().map(|_| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(300))
                        .await;
                    if this
                        .update(cx, |shell, cx| {
                            shell.poll_workspace_watcher(cx);
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
        let report = inspect_workspace_structure(workspace.root());
        self.migration_banner_visible = !report.is_folio_compliant;
        self.migration_menu_open = false;
        self.trust_banner_dismissed = false;
        self.agent_panel.skills = discover_skills(workspace.root());
        self.refresh_external_agents(cx);
        if report.is_folio_compliant && self.is_workspace_trusted(workspace.root()) {
            let custom_agents = self.config.agent.external_agents.clone();
            Self::provision_workspace_guardrails(
                workspace.root().to_path_buf(),
                custom_agents,
                cx,
            );
        }
        self.agent_panel
            .thread_store
            .register_workspace(workspace.root());
        self.agent_panel.thread_store.save_default();
        self.agent_panel.attached_files.clear();
        self.workspace = Some(workspace);
        self.sync_active_engine_paths();
        if let Some(ws) = &self.workspace {
            let tree = FileTree::from_workspace(ws);
            self.expanded_dirs.clear();
            self.file_tree = tree;
        }
        self.sync_explorer_tree(cx);
        self.sidebar_open = true;

        let first_doc = self.workspace.as_ref().and_then(|ws| {
            ws.entries()
                .next()
                .map(|entry| entry.relative_path().to_path_buf())
        });
        if let Some(rel_path) = first_doc {
            self.expand_ancestors_of(&rel_path);
            self.open_document_path(&rel_path, window, cx);
        }

        cx.notify();
    }

    pub(crate) fn expand_ancestors_of(&mut self, relative_path: &Path) {
        let mut cur = relative_path.parent();
        while let Some(dir) = cur {
            if dir.as_os_str().is_empty() {
                break;
            }
            self.expanded_dirs.insert(dir.to_path_buf());
            cur = dir.parent();
        }
    }

    #[must_use]
    pub(crate) fn is_workspace_trusted(&self, root: &Path) -> bool {
        self.config.general.trust_all_workspaces || self.trusted_workspaces.is_trusted(root)
    }

    #[must_use]
    pub(crate) fn is_active_workspace_trusted(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|ws| self.is_workspace_trusted(ws.root()))
    }

    pub(crate) fn open_workspace_trust_modal(&mut self, cx: &mut Context<Self>) {
        self.workspace_trust_modal_open = true;
        cx.notify();
    }

    pub(crate) fn close_workspace_trust_modal(&mut self, cx: &mut Context<Self>) {
        self.workspace_trust_modal_open = false;
        cx.notify();
    }

    fn trust_path_and_activate(&mut self, trust_root: &Path, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        self.trusted_workspaces.trust(trust_root);
        self.trusted_workspaces.save_default();
        self.trust_banner_dismissed = true;
        self.workspace_trust_modal_open = false;
        let report = inspect_workspace_structure(&ws_root);
        if report.is_folio_compliant {
            let custom_agents = self.config.agent.external_agents.clone();
            Self::provision_workspace_guardrails(ws_root.clone(), custom_agents, cx);
        }
        let open_docs: Vec<(std::path::PathBuf, String)> = self
            .workspace
            .as_ref()
            .map(|ws| {
                self.pane_editors
                    .values()
                    .filter_map(|pe| {
                        let doc_id = pe.doc_id.as_ref()?;
                        let text = ws.buffer(doc_id)?.text();
                        Some((ws_root.join(doc_id.as_str()), text))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (abs_path, text) in open_docs {
            self.notify_lsp_document(&abs_path, &text, false, cx);
        }
        cx.notify();
    }

    pub(crate) fn trust_active_workspace(&mut self, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        self.trust_path_and_activate(&ws_root, cx);
    }

    pub(crate) fn trust_active_workspace_parent(&mut self, cx: &mut Context<Self>) {
        let Some(parent) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.root().parent().map(Path::to_path_buf))
        else {
            return;
        };
        self.trust_path_and_activate(&parent, cx);
    }

    pub(crate) fn revoke_active_workspace_trust(&mut self, cx: &mut Context<Self>) {
        let Some(ws_root) = self.workspace.as_ref().map(|ws| ws.root().to_path_buf()) else {
            return;
        };
        self.trusted_workspaces.untrust(&ws_root);
        self.trusted_workspaces.save_default();
        self.lsp_clients.clear();
        self.lsp_doc_versions.clear();
        self.trust_banner_dismissed = false;
        self.workspace_trust_modal_open = false;
        cx.notify();
    }

    pub(crate) fn clear_all_trusted_workspaces(&mut self, cx: &mut Context<Self>) {
        self.trusted_workspaces.clear();
        self.trusted_workspaces.save_default();
        self.lsp_clients.clear();
        self.lsp_doc_versions.clear();
        self.trust_banner_dismissed = false;
        self.workspace_trust_modal_open = false;
        cx.notify();
    }

    fn provision_workspace_guardrails(
        ws_root: std::path::PathBuf,
        custom_agents: Vec<folio_settings::infrastructure::config::ExternalAgentConfig>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let installed = cx
                .background_executor()
                .spawn(async move {
                    let installed_cmds: Vec<String> = detect_external_agents(&custom_agents)
                        .into_iter()
                        .filter(|a| a.installed)
                        .map(|a| a.command)
                        .collect();
                    let _ = ensure_workspace_cli_hooks_for_agents(&ws_root, &installed_cmds);
                    let added = ensure_essential_folio_skills(&ws_root);
                    (ws_root, added)
                })
                .await;
            if !installed.1.is_empty() {
                let _ = this.update(cx, |shell, cx| {
                    shell.agent_panel.skills = discover_skills(&installed.0);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn poll_workspace_watcher(&mut self, cx: &mut Context<Self>) {
        let Some(watcher) = &self.workspace_watcher else {
            return;
        };
        let events: Vec<WorkspaceEvent> = watcher.events().try_iter().collect();
        if events.is_empty() {
            return;
        }

        let mut needs_tree_refresh = false;
        let mut changed_paths = BTreeSet::new();
        for event in events {
            match event {
                WorkspaceEvent::Created(p) | WorkspaceEvent::Removed(p) => {
                    needs_tree_refresh = true;
                    changed_paths.insert(p);
                }
                WorkspaceEvent::Modified(p) => {
                    changed_paths.insert(p);
                }
            }
        }

        let mut reloaded_docs = Vec::new();
        let mut pdf_needs_recompile = false;
        let mut newly_compliant_root = None;
        if let Some(ws) = &mut self.workspace {
            if needs_tree_refresh {
                let _ = ws.refresh_index();
                self.file_tree = FileTree::from_workspace(ws);
                let report = inspect_workspace_structure(ws.root());
                self.migration_banner_visible = !report.is_folio_compliant;
                if report.is_folio_compliant
                    && !ws.root().join(".folio/hooks/guard-structure.sh").exists()
                {
                    newly_compliant_root = Some(ws.root().to_path_buf());
                }
            }

            for rel in &changed_paths {
                if Self::workspace_file_violates_policy(ws.root(), rel) {
                    self.migration_banner_visible = true;
                }
                let doc_id = DocumentId::from_path(rel);
                if ws.reload_clean_buffer(&doc_id) {
                    reloaded_docs.push(doc_id.clone());
                    self.pending_editor_reloads.insert(doc_id);
                }
                let ext = rel
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase);
                let is_studio_input = matches!(
                    ext.as_deref(),
                    Some("typ" | "md" | "markdown" | "tex" | "bib" | "png" | "jpg" | "jpeg" | "svg")
                );
                if self.pdf_studio.open && is_studio_input {
                    pdf_needs_recompile = true;
                    if self.pdf_studio.style_template.as_deref() == Some(rel.as_path()) {
                        let style_src = ws
                            .buffer(&DocumentId::from_path(rel))
                            .map(folio_authoring::workspace::DocumentBuffer::text)
                            .or_else(|| std::fs::read_to_string(ws.root().join(rel)).ok());
                        if let Some(src) = style_src {
                            self.pdf_studio.style_caps = inspect_style_typ(&src);
                            parse_style_typ(&src, &mut self.pdf_studio.config);
                        }
                    }
                }
            }
        }

        if needs_tree_refresh {
            self.sync_explorer_tree(cx);
        }
        let has_preview_tab = self.pane_tree.pane_ids().into_iter().any(|pid| {
            self.pane_tree
                .active_tab_of(pid)
                .is_some_and(crate::authoring::pane_tree::PaneTab::is_preview)
        });
        for doc_id in &reloaded_docs {
            if self.preview_open || has_preview_tab {
                self.refresh_preview_for_doc(doc_id, cx);
            }
        }
        if reloaded_docs.is_empty() && (self.preview_open || has_preview_tab) {
            self.refresh_preview_for_active(cx);
        }
        if let Some(ws_root) = newly_compliant_root
            && self.is_workspace_trusted(&ws_root)
        {
            let custom_agents = self.config.agent.external_agents.clone();
            Self::provision_workspace_guardrails(ws_root, custom_agents, cx);
        }
        if pdf_needs_recompile {
            self.recompile_pdf_studio(cx);
        }
        self.refresh_git_data(cx);
        cx.notify();
    }

    fn workspace_file_violates_policy(ws_root: &Path, rel: &Path) -> bool {
        let abs = ws_root.join(rel);
        let Ok(content) = std::fs::read_to_string(&abs) else {
            return false;
        };
        match folio_agent::application::guardrails::validate_workspace_write(
            ws_root, rel, &content,
        ) {
            folio_agent::application::guardrails::WritePolicyVerdict::Deny(_) => true,
            folio_agent::application::guardrails::WritePolicyVerdict::Allow { warnings } => {
                !warnings.is_empty()
            }
        }
    }

    pub(crate) fn flush_pending_editor_reloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_editor_reloads.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_editor_reloads);
        let Some(ws) = &self.workspace else {
            return;
        };
        self.syncing_editor = true;
        for doc_id in pending {
            if let Some(text) = ws
                .buffer(&doc_id)
                .map(folio_authoring::workspace::DocumentBuffer::text)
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

    pub(crate) fn sync_external_changes_on_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.poll_workspace_watcher(cx);
        let reloaded_docs = if let Some(ws) = &mut self.workspace {
            let _ = ws.refresh_index();
            self.file_tree = FileTree::from_workspace(ws);
            ws.reload_all_clean_buffers()
        } else {
            Vec::new()
        };
        self.sync_explorer_tree(cx);
        for doc_id in &reloaded_docs {
            self.pending_editor_reloads.insert(doc_id.clone());
        }
        self.flush_pending_editor_reloads(window, cx);
        if !reloaded_docs.is_empty() {
            for doc_id in &reloaded_docs {
                if self.preview_open {
                    self.refresh_preview_for_doc(doc_id, cx);
                }
            }
            if self.pdf_studio.open {
                self.recompile_pdf_studio(cx);
            }
            self.refresh_git_data(cx);
        }
    }

    pub(crate) fn run_project_search(&mut self) {
        let Some(workspace) = &self.workspace else {
            self.search_results.clear();
            return;
        };
        self.search_results = search_workspace(workspace, &self.search_query, 100);
    }

    pub(crate) fn show_search(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::Search {
            self.sidebar_open = false;
        } else {
            let placeholder = self.t(&LocalizedMessage::new(keys::SEARCH_PLACEHOLDER));
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::Search;
            self.search_input.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
                state.focus_handle(cx).focus(window, cx);
            });
            self.run_project_search();
        }
        cx.notify();
    }

    pub(crate) fn sync_explorer_tree(&mut self, cx: &mut Context<Self>) {
        let items = self.file_tree.to_tree_items(&self.expanded_dirs);
        self.explorer_tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
        });
    }

    pub(crate) fn toggle_dir(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.expanded_dirs.remove(path) {
            self.expanded_dirs.insert(path.to_path_buf());
        }
        self.sync_explorer_tree(cx);
        cx.notify();
    }

    pub(crate) fn show_explorer(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer {
            self.sidebar_open = false;
        } else {
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::Explorer;
        }
        cx.notify();
    }

    pub(crate) fn collapse_all_explorer_dirs(&mut self, cx: &mut Context<Self>) {
        self.expanded_dirs.clear();
        self.sync_explorer_tree(cx);
        cx.notify();
    }

    pub(crate) fn open_explorer_prompt(
        &mut self,
        kind: crate::shell::ExplorerPromptKind,
        initial: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer_context_menu = None;
        self.sidebar_open = true;
        self.sidebar_mode = SidebarMode::Explorer;
        if let crate::shell::ExplorerPromptKind::NewFile { parent_dir }
        | crate::shell::ExplorerPromptKind::NewFolder { parent_dir } = &kind
            && !parent_dir.as_os_str().is_empty()
        {
            self.expanded_dirs.insert(parent_dir.clone());
        }
        self.explorer_prompt = Some(kind);
        self.explorer_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder.to_owned(), window, cx);
            state.set_value(initial.to_owned(), window, cx);
            state.focus_handle(cx).focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn cancel_explorer_prompt(&mut self, cx: &mut Context<Self>) {
        self.explorer_prompt = None;
        cx.notify();
    }

    fn close_tabs_matching_path(
        &mut self,
        rel_path: &Path,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pane_tree.close_tabs_for_path(rel_path, is_dir);
        self.sync_pane_editors(window, cx);
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn confirm_explorer_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prompt) = self.explorer_prompt.clone() else {
            return;
        };
        let raw_name = self.explorer_input.read(cx).value().trim().to_owned();
        let Some(ws) = &mut self.workspace else {
            return;
        };

        match prompt {
            crate::shell::ExplorerPromptKind::NewFile { parent_dir } => {
                if raw_name.is_empty() {
                    return;
                }
                let rel = if parent_dir.as_os_str().is_empty() {
                    std::path::PathBuf::from(&raw_name)
                } else {
                    parent_dir.join(&raw_name)
                };
                match ws.create_file(&rel) {
                    Ok(_) => {
                        self.file_tree = FileTree::from_workspace(ws);
                        self.explorer_prompt = None;
                        self.status_error = None;
                        self.sync_explorer_tree(cx);
                        self.expand_ancestors_of(&rel);
                        self.open_document_path(&rel, window, cx);
                        self.refresh_git_data(cx);
                    }
                    Err(err) => {
                        self.status_error = Some(err.to_string());
                    }
                }
            }
            crate::shell::ExplorerPromptKind::NewFolder { parent_dir } => {
                if raw_name.is_empty() {
                    return;
                }
                let rel = if parent_dir.as_os_str().is_empty() {
                    std::path::PathBuf::from(&raw_name)
                } else {
                    parent_dir.join(&raw_name)
                };
                match ws.create_dir(&rel) {
                    Ok(()) => {
                        self.file_tree = FileTree::from_workspace(ws);
                        self.explorer_prompt = None;
                        self.status_error = None;
                        self.sync_explorer_tree(cx);
                        self.expand_ancestors_of(&rel);
                        self.expanded_dirs.insert(rel);
                        self.refresh_git_data(cx);
                    }
                    Err(err) => {
                        self.status_error = Some(err.to_string());
                    }
                }
            }
            crate::shell::ExplorerPromptKind::Rename { target, is_dir } => {
                if raw_name.is_empty() {
                    return;
                }
                let new_rel = match target.parent() {
                    Some(p) if !p.as_os_str().is_empty() => p.join(&raw_name),
                    _ => std::path::PathBuf::from(&raw_name),
                };
                if new_rel == target {
                    self.explorer_prompt = None;
                    cx.notify();
                    return;
                }
                match ws.rename_path(&target, &new_rel) {
                    Ok(()) => {
                        self.file_tree = FileTree::from_workspace(ws);
                        self.explorer_prompt = None;
                        self.status_error = None;
                        self.sync_explorer_tree(cx);
                        self.close_tabs_matching_path(&target, is_dir, window, cx);
                        if !is_dir {
                            self.open_document_path(&new_rel, window, cx);
                        }
                        self.refresh_git_data(cx);
                    }
                    Err(err) => {
                        self.status_error = Some(err.to_string());
                    }
                }
            }
            crate::shell::ExplorerPromptKind::DeleteConfirm { target, is_dir } => {
                match ws.delete_path(&target) {
                    Ok(()) => {
                        self.file_tree = FileTree::from_workspace(ws);
                        self.explorer_prompt = None;
                        self.status_error = None;
                        self.sync_explorer_tree(cx);
                        self.close_tabs_matching_path(&target, is_dir, window, cx);
                        self.refresh_git_data(cx);
                    }
                    Err(err) => {
                        self.status_error = Some(err.to_string());
                    }
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn duplicate_explorer_file(
        &mut self,
        rel_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer_context_menu = None;
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let stem = rel_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("copy");
        let ext = rel_path.extension().and_then(|e| e.to_str());
        let parent = rel_path.parent().unwrap_or_else(|| Path::new(""));
        let mut candidate = std::path::PathBuf::new();
        for n in 1..=99 {
            let suffix = if n == 1 {
                "copy".to_owned()
            } else {
                format!("copy-{n}")
            };
            let fname = match ext {
                Some(e) => format!("{stem}-{suffix}.{e}"),
                None => format!("{stem}-{suffix}"),
            };
            let rel = if parent.as_os_str().is_empty() {
                std::path::PathBuf::from(fname)
            } else {
                parent.join(fname)
            };
            if !ws.root().join(&rel).exists() {
                candidate = rel;
                break;
            }
        }
        if candidate.as_os_str().is_empty() {
            return;
        }
        let Ok(bytes) = std::fs::read(ws.root().join(rel_path)) else {
            return;
        };
        if let Err(err) = std::fs::write(ws.root().join(&candidate), bytes) {
            self.status_error = Some(err.to_string());
            cx.notify();
            return;
        }
        let _ = ws.refresh_index();
        self.file_tree = FileTree::from_workspace(ws);
        self.sync_explorer_tree(cx);
        self.open_document_path(&candidate, window, cx);
        self.refresh_git_data(cx);
        cx.notify();
    }

    pub(crate) fn reveal_in_file_manager(&mut self, rel_path: &Path, cx: &mut Context<Self>) {
        self.explorer_context_menu = None;
        if let Some(ws) = &self.workspace {
            let abs = ws.root().join(rel_path);
            let dir = if abs.is_dir() {
                abs
            } else {
                abs.parent().map_or_else(|| ws.root().to_path_buf(), Path::to_path_buf)
            };
            cx.open_url(&format!("file://{}", dir.display()));
        }
        cx.notify();
    }

}
