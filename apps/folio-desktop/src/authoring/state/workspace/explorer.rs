//! Presentation/application state for the Authoring bounded context.

use crate::authoring::file_tree::FileTree;
use crate::shell::{FolioShell, SidebarMode};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::gpui::{
    ClickEvent, Context, Focusable as _, Window,
};
use std::path::Path;


impl FolioShell {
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
            cx.open_url(&folio_kernel::path_to_file_uri(&dir));
        }
        cx.notify();
    }

}
