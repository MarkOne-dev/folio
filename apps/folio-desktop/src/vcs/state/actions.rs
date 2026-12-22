//! Presentation/application state for the VCS bounded context.

use crate::shell::FolioShell;
use folio_vcs::{FileStatus, GitCliProvider, VcsProvider};
use gpui_kit::gpui::{ClickEvent, Context, Window};
use std::path::Path;

impl FolioShell {

    pub(crate) fn stage_git_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let _ = GitCliProvider::new().stage_file(workspace.root(), path);
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn unstage_git_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let _ = GitCliProvider::new().unstage_file(workspace.root(), path);
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn stage_all_git_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if let Err(err) = GitCliProvider::new().stage_all(workspace.root()) {
            self.status_error = Some(err.to_string());
        } else {
            self.status_error = None;
        }
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn unstage_all_git_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if let Err(err) = GitCliProvider::new().unstage_all(workspace.root()) {
            self.status_error = Some(err.to_string());
        } else {
            self.status_error = None;
        }
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn discard_git_file(
        &mut self,
        path: &Path,
        untracked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if let Err(err) = GitCliProvider::new().discard_file(workspace.root(), path, untracked) {
            self.status_error = Some(err.to_string());
        } else {
            self.status_error = None;
            if self
                .active_diff
                .as_ref()
                .is_some_and(|d| d.path == path && !d.staged)
            {
                self.active_diff = None;
            }
        }
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn uncommit_last_git_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if let Err(err) = GitCliProvider::new().uncommit_last(workspace.root()) {
            self.status_error = Some(err.to_string());
        } else {
            self.status_error = None;
            self.git_can_uncommit = false;
        }
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn push_git_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if let Err(err) = GitCliProvider::new().push(workspace.root()) {
            self.status_error = Some(err.to_string());
        } else {
            self.status_error = None;
        }
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn pull_git_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if let Err(err) = GitCliProvider::new().pull(workspace.root()) {
            self.status_error = Some(err.to_string());
        } else {
            self.status_error = None;
        }
        self.refresh_git_status(window, cx);
        cx.notify();
    }

    pub(crate) fn commit_git_changes(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let message = self.commit_input.read(cx).value().trim().to_owned();
        if message.is_empty() {
            return;
        }
        match GitCliProvider::new().commit(workspace.root(), &message) {
            Ok(_) => {
                self.status_error = None;
                self.git_can_uncommit = true;
                self.commit_input.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
                self.active_diff = None;
                self.refresh_git_status(window, cx);
                cx.notify();
            }
            Err(err) => {
                self.status_error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    pub(crate) fn git_status_for_path(&self, rel_path: &Path) -> Option<FileStatus> {
        self.git_status.as_ref().and_then(|status| {
            status
                .entries()
                .iter()
                .find(|entry| entry.path() == rel_path)
                .and_then(|entry| entry.unstaged().or_else(|| entry.staged()))
        })
    }

    pub(crate) fn git_change_count(&self) -> usize {
        self.git_status
            .as_ref()
            .map_or(0, |status| status.entries().len())
    }
}
