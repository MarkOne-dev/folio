//! Presentation/application state for the Authoring bounded context.

mod explorer;
mod trust;
mod watcher;

use crate::authoring::file_tree::FileTree;
use crate::authoring::preview::PreviewContent;
use crate::shell::FolioShell;
use folio_agent::application::migration::inspect_workspace_structure;
use folio_agent::infrastructure::skills::discover_skills;
use folio_authoring::workspace::{
    ProjectArchitecture, Workspace, WorkspaceWatcher,
    scaffold_project_with_architecture,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::{GitCliProvider, VcsProvider, layout_graph};
use gpui_kit::gpui::{
    ClickEvent, Context, Focusable as _, KeyDownEvent, PathPromptOptions, Window,
};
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
        folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
        self.sync_active_engine_paths();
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
        let result = if engine_id == "hybrid" {
            let active_preset = self
                .available_style_packs
                .iter()
                .find(|p| p.id == self.new_project_preset_id)
                .or_else(|| self.available_style_packs.first())
                .cloned()
                .unwrap_or_else(|| folio_authoring::workspace::StylePreset {
                    id: "default".to_owned(),
                    label: "Default".to_owned(),
                    style_typ_source: None,
                    paper: "a4".to_owned(),
                    margin: "normal".to_owned(),
                });
            folio_authoring::workspace::scaffold_preset_project(
                &self.new_project_parent_dir,
                &name,
                &active_preset,
                self.new_project_language,
                self.new_project_layout,
                self.new_project_init_git,
            )
        } else {
            scaffold_project_with_architecture(
                &self.new_project_parent_dir,
                &name,
                &engine_id,
                &engine_name,
                architecture,
                &self.template_registry,
                self.new_project_init_git,
            )
        };
        match result {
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

    pub(crate) fn prompt_open_folder(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt_folder_and_open(false, window, cx);
    }

    pub(crate) fn prompt_open_folder_new_window(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt_folder_and_open(true, window, cx);
    }

    #[expect(clippy::unused_self)]
    pub(crate) fn open_new_window(&mut self, _: &ClickEvent, cx: &mut Context<Self>) {
        crate::open_folio_window(None, cx);
    }

    #[expect(clippy::unused_self)]
    fn prompt_folder_and_open(
        &mut self,
        in_new_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                if in_new_window {
                    crate::open_folio_window(Some(root), cx);
                } else {
                    shell.load_workspace(&root, window, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn open_recent_workspace(
        &mut self,
        path: &Path,
        in_new_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.project_switcher_open = false;
        if in_new_window {
            crate::open_folio_window(Some(path.to_path_buf()), cx);
        } else {
            self.load_workspace(path, window, cx);
        }
        cx.notify();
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
        self.home_selected_project = Some(workspace.root().to_path_buf());
        self.home_project_branches = GitCliProvider::new()
            .list_branches(workspace.root())
            .unwrap_or_default();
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
        self.config.general.record_recent_workspace(workspace.root());
        let _ = self.config.save_global();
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
}
