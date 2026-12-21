//! Presentation/application state for the VCS bounded context.

use crate::avatars::{AvatarEntry, fetch_avatar_image, normalize_email};
use crate::shell::{FolioShell, SidebarMode};
use crate::vcs::panel::{ActiveDiff, CommitDiffStatus};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use folio_vcs::{FileStatus, GitCliProvider, VcsProvider, layout_graph};
use gpui_kit::component::diff::{DiffFile, DiffMode};
use gpui_kit::gpui::{ClickEvent, Context, Focusable as _, KeyDownEvent, SharedString, Window};
use std::path::Path;

impl FolioShell {
    pub(crate) fn open_branch_switcher(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let placeholder = self.t(&LocalizedMessage::new(keys::GIT_BRANCH_PLACEHOLDER));
        self.branches = GitCliProvider::new()
            .list_branches(workspace.root())
            .unwrap_or_default();
        self.branch_switcher_open = true;
        self.palette_open = false;
        self.branch_query.clear();
        self.branch_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
            state.set_value("", window, cx);
            state.focus_handle(cx).focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_branch_switcher(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.branch_switcher_open = false;
        self.branch_query.clear();
        cx.notify();
    }

    pub(crate) fn on_branch_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.branch_switcher_open = false;
            self.branch_query.clear();
            cx.notify();
        }
    }

    pub(crate) fn switch_to_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if GitCliProvider::new()
            .checkout_branch(workspace.root(), name)
            .is_ok()
        {
            self.branch_switcher_open = false;
            self.branch_query.clear();
            self.refresh_git_status(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn create_new_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if GitCliProvider::new()
            .create_branch(workspace.root(), name)
            .is_ok()
        {
            self.branch_switcher_open = false;
            self.branch_query.clear();
            self.refresh_git_status(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn toggle_git_view(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl {
            self.sidebar_mode = SidebarMode::Explorer;
        } else {
            self.sidebar_open = true;
            self.sidebar_mode = SidebarMode::SourceControl;
            self.refresh_git_status(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn refresh_git_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.git_refreshing = true;
        let placeholder = self.t(&LocalizedMessage::new(keys::GIT_COMMIT_PLACEHOLDER));
        self.commit_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
        });
        self.refresh_git_data(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(450))
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.git_refreshing = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn refresh_git_data(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            self.git_status = None;
            self.git_branch = None;
            self.commit_graph.clear();
            return;
        };
        let provider = GitCliProvider::new();
        let status = provider.status(workspace.root()).ok();
        self.git_branch = status
            .as_ref()
            .and_then(|s| s.branch().map(ToOwned::to_owned));
        self.git_status = status;
        let commits = provider
            .commit_log(workspace.root(), 100)
            .unwrap_or_default();
        self.commit_graph = layout_graph(commits);
        let authors: Vec<(String, String)> = self
            .commit_graph
            .iter()
            .take(40)
            .map(|row| {
                (
                    row.commit.author_name.clone(),
                    row.commit.author_email.clone(),
                )
            })
            .collect();
        for (name, email) in authors {
            self.ensure_avatar_loaded(&name, &email, cx);
        }
    }

    pub(crate) fn select_commit(&mut self, hash: &str, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let repo_root = workspace.root().to_path_buf();
        let hash = hash.to_owned();
        self.commit_load_generation = self.commit_load_generation.wrapping_add(1);
        let generation = self.commit_load_generation;
        self.commit_diff_status = CommitDiffStatus::Loading;
        self.pending_large_patch = None;
        self.active_diff = None;
        self.uncommitted_view_open = false;
        self.settings_open = false;
        self.selected_commit_file = None;
        self.diff_state.update(cx, |state, cx| {
            state.set_files(Vec::new(), cx);
        });
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { GitCliProvider::new().commit_metadata(&repo_root, &hash) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.commit_load_generation != generation {
                    return;
                }
                let Ok(detail) = result else {
                    shell.commit_diff_status = CommitDiffStatus::Ready;
                    cx.notify();
                    return;
                };
                let first_file = detail.file_stats.first().map(|s| s.path.clone());
                let author_name = detail.summary.author_name.clone();
                let author_email = detail.summary.author_email.clone();
                shell.selected_commit = Some(detail);
                shell.ensure_avatar_loaded(&author_name, &author_email, cx);
                if let Some(first) = first_file {
                    shell.load_commit_patch_async(Some(first), false, cx);
                } else {
                    shell.commit_diff_status = CommitDiffStatus::Ready;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn select_commit_file(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        self.load_commit_patch_async(file, false, cx);
    }

    pub(crate) fn load_large_commit_diff(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(patch) = self.pending_large_patch.take() else {
            return;
        };
        self.commit_diff_status = CommitDiffStatus::Loading;
        let generation = self.commit_load_generation;
        cx.notify();

        let parse_task = cx
            .background_executor()
            .spawn(async move { DiffFile::parse(&patch).unwrap_or_default() });
        cx.spawn(async move |this, cx| {
            let files = parse_task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.commit_load_generation != generation {
                    return;
                }
                shell.diff_state.update(cx, |state, cx| {
                    state.set_files(files, cx);
                });
                shell.commit_diff_status = CommitDiffStatus::Ready;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_commit_patch_async(
        &mut self,
        file: Option<String>,
        allow_large: bool,
        cx: &mut Context<Self>,
    ) {
        let max_auto_patch_bytes = (self.config.git.large_patch_limit_kb.max(64) as usize) * 1024;

        let Some(detail) = self.selected_commit.clone() else {
            return;
        };
        let Some(workspace) = &self.workspace else {
            return;
        };
        let repo_root = workspace.root().to_path_buf();
        let hash = detail.summary.hash;
        self.commit_load_generation = self.commit_load_generation.wrapping_add(1);
        let generation = self.commit_load_generation;
        self.selected_commit_file.clone_from(&file);
        self.commit_diff_status = CommitDiffStatus::Loading;
        self.pending_large_patch = None;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let patch = if let Some(target) = file {
                GitCliProvider::new()
                    .commit_file_patch(&repo_root, &hash, &target)
                    .unwrap_or_default()
            } else {
                GitCliProvider::new()
                    .commit_detail(&repo_root, &hash)
                    .map(|d| d.patch)
                    .unwrap_or_default()
            };
            if !allow_large && patch.len() > max_auto_patch_bytes {
                return Err(patch);
            }
            Ok(DiffFile::parse(&patch).unwrap_or_default())
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.commit_load_generation != generation {
                    return;
                }
                match result {
                    Ok(files) => {
                        shell.diff_state.update(cx, |state, cx| {
                            state.set_files(files, cx);
                        });
                        shell.commit_diff_status = CommitDiffStatus::Ready;
                    }
                    Err(large_patch) => {
                        let kb = large_patch.len() / 1024;
                        let size_label = SharedString::from(format!("{kb} KB"));
                        shell.pending_large_patch = Some(large_patch);
                        shell.diff_state.update(cx, |state, cx| {
                            state.set_files(Vec::new(), cx);
                        });
                        shell.commit_diff_status = CommitDiffStatus::LargeSkipped { size_label };
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn ensure_avatar_loaded(
        &mut self,
        author_name: &str,
        email: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.config.git.fetch_remote_avatars {
            return;
        }
        let key = normalize_email(email);
        if key.is_empty() || self.avatar_cache.contains_key(&key) {
            return;
        }
        let _ = crate::authoring::state::insert_lru_bounded(
            &mut self.avatar_cache,
            &mut self.avatar_lru,
            key.clone(),
            AvatarEntry::Loading,
            128,
        );
        let name_owned = author_name.to_owned();
        let fetch_key = key.clone();
        let task = cx
            .background_executor()
            .spawn(async move { fetch_avatar_image(&name_owned, &fetch_key) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |shell, cx| {
                let entry = result.map_or(AvatarEntry::Missing, AvatarEntry::Loaded);
                let _ = crate::authoring::state::insert_lru_bounded(
                    &mut shell.avatar_cache,
                    &mut shell.avatar_lru,
                    key,
                    entry,
                    128,
                );
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_commit_files_collapsed(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_files_collapsed = !self.commit_files_collapsed;
        cx.notify();
    }

    pub(crate) fn set_diff_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        self.diff_state.update(cx, |state, cx| {
            state.set_mode(mode, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_commit_detail(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_load_generation = self.commit_load_generation.wrapping_add(1);
        self.selected_commit = None;
        self.selected_commit_file = None;
        self.commit_diff_status = CommitDiffStatus::Ready;
        self.pending_large_patch = None;
        cx.notify();
    }

    pub(crate) fn refresh_repo_insights(&mut self, cx: &mut Context<Self>) {
        if self.insights_loading {
            return;
        }
        let Some(workspace) = &self.workspace else {
            self.repo_insights = None;
            return;
        };
        let repo_root = workspace.root().to_path_buf();
        self.insights_loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { GitCliProvider::new().repo_insights(&repo_root, 120).ok() })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.insights_loading = false;
                if let Some(insights) = result {
                    for contributor in insights.contributors.iter().take(12) {
                        shell.ensure_avatar_loaded(&contributor.name, &contributor.email, cx);
                    }
                    shell.repo_insights = Some(insights);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn open_uncommitted_view(&mut self, cx: &mut Context<Self>) {
        self.uncommitted_view_open = true;
        self.selected_commit = None;
        self.settings_open = false;
        let first = self.git_status.as_ref().and_then(|status| {
            status.entries().iter().find_map(|e| {
                e.staged()
                    .map(|_| (e.path().to_path_buf(), true))
                    .or_else(|| e.unstaged().map(|_| (e.path().to_path_buf(), false)))
            })
        });
        if let Some((path, staged)) = first {
            self.open_git_diff(&path, staged, cx);
        } else {
            self.active_diff = None;
            cx.notify();
        }
    }

    pub(crate) fn open_git_diff(&mut self, relative_path: &Path, staged: bool, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let diff = GitCliProvider::new()
            .diff_file(workspace.root(), relative_path, staged)
            .ok();
        let files = diff
            .as_ref()
            .and_then(|d| DiffFile::parse(d.patch()).ok())
            .unwrap_or_default();
        self.diff_state.update(cx, |state, cx| {
            state.set_files(files, cx);
        });
        self.selected_commit = None;
        self.settings_open = false;
        self.active_diff = Some(ActiveDiff {
            path: relative_path.to_path_buf(),
            staged,
            label: relative_path.to_string_lossy().into_owned().into(),
        });
        cx.notify();
    }

    pub(crate) fn close_git_diff(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.active_diff = None;
        cx.notify();
    }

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
