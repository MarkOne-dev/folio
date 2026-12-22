//! Presentation views for the Authoring bounded context.


mod pdf_studio_host;
use crate::authoring::pane_tree::PaneTab;
use crate::authoring::preview::render_preview_pane;
use crate::avatars::{AvatarEntry, normalize_email};
use crate::shell::FolioShell;
use crate::vcs::CommitDiffStatus;
use crate::vcs::panel::{CommitDetailActions, CommitDetailLabels, render_commit_detail};
use folio_settings::config::PreviewModePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::base::{StyledExt as _};
use gpui_kit::component::diff::DiffMode;
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::{
    App, Context, FontWeight, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, px,
};
use std::path::Path;
use std::sync::Arc;

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_editor_area(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.settings_open {
            return self.render_settings_view(cx).into_any_element();
        }
        if self.pdf_studio.open {
            return self.render_pdf_studio_host(window, cx);
        }
        if let Some(detail) = self.selected_commit.clone() {
            let large_diff_warning = match &self.commit_diff_status {
                CommitDiffStatus::LargeSkipped { size_label } => self
                    .t(&LocalizedMessage::new(keys::GIT_DIFF_LARGE_WARNING)
                        .with_arg("size", size_label.to_string())),
                _ => SharedString::default(),
            };
            let labels = CommitDetailLabels {
                files_heading: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_FILES)),
                all_files: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_ALL_FILES)),
                copy_hash_tooltip: self.t(&LocalizedMessage::new(keys::GIT_COMMIT_COPY_HASH)),
                mode_unified: self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_UNIFIED)),
                mode_split: self.t(&LocalizedMessage::new(keys::GIT_DIFF_MODE_SPLIT)),
                empty_diff: self.t(&LocalizedMessage::new(keys::GIT_DIFF_EMPTY)),
                loading_diff: self.t(&LocalizedMessage::new(keys::GIT_DIFF_LOADING)),
                large_diff_warning,
                load_anyway: self.t(&LocalizedMessage::new(keys::GIT_DIFF_LOAD_ANYWAY)),
            };
            let selected_file = self.selected_commit_file.as_deref();
            let this_for_file = cx.entity();
            let this_for_mode = cx.entity();
            let actions = CommitDetailActions {
                select_file: move |file: Option<String>, _: &mut Window, cx: &mut App| {
                    this_for_file.update(cx, |this, cx| {
                        this.select_commit_file(file, cx);
                    });
                },
                set_mode: move |mode: DiffMode, _: &mut Window, cx: &mut App| {
                    this_for_mode.update(cx, |this, cx| {
                        this.set_diff_mode(mode, cx);
                    });
                },
                toggle_collapse: cx.listener(Self::toggle_commit_files_collapsed),
                load_large: cx.listener(Self::load_large_commit_diff),
                close: cx.listener(Self::close_commit_detail),
            };
            let author_avatar = self
                .avatar_cache
                .get(&normalize_email(&detail.summary.author_email))
                .and_then(|entry| match entry {
                    AvatarEntry::Loaded(img) => Some(Arc::clone(img)),
                    AvatarEntry::Loading | AvatarEntry::Missing => None,
                });
            return render_commit_detail(
                &detail,
                author_avatar,
                selected_file,
                self.commit_files_collapsed,
                &self.commit_diff_status,
                &self.diff_state,
                &labels,
                actions,
                cx,
            )
            .into_any_element();
        }
        if self.uncommitted_view_open {
            return self.render_uncommitted_detail_view(cx).into_any_element();
        }
        if let Some(active_diff) = self.active_diff.clone() {
            return self.render_diff_pane(&active_diff, cx).into_any_element();
        }
        if self.git_graph_open {
            return self.render_full_git_graph_view(cx).into_any_element();
        }
        if self.git_charts_open {
            return self.render_full_git_charts_view(cx).into_any_element();
        }
        if self.workspace.is_none() {
            return self.render_empty_canvas(cx).into_any_element();
        }

        let Some(root) = self.pane_tree.root() else {
            let title = self.t(&LocalizedMessage::new(keys::EDITOR_NO_FILE_OPEN));
            let hint = self.t(&LocalizedMessage::new(keys::EDITOR_SELECT_FILE_HINT));
            return div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_2()
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                )
                .into_any_element();
        };

        let editor_pane = self.render_pane_node(root, window, cx);
        let focused_is_image = self
            .pane_tree
            .focused()
            .and_then(|id| self.pane_tree.active_tab_of(id))
            .is_some_and(PaneTab::is_image);

        if self.config.preview.mode == PreviewModePreference::FollowFocus
            && self.preview_open
            && !focused_is_image
        {
            let workspace_root = self.workspace.as_ref().map(|ws| ws.root().to_path_buf());
            let active_doc = self.active_doc();
            let doc_dir = self
                .workspace
                .as_ref()
                .zip(active_doc.as_ref())
                .and_then(|(ws, id)| ws.buffer(id))
                .and_then(|buf| buf.path().parent().map(Path::to_path_buf))
                .and_then(|rel| workspace_root.as_ref().map(|root| root.join(rel)));
            let image_ctx = self.build_preview_image_context(
                doc_dir,
                workspace_root,
                self.preview_scroll.clone(),
                cx,
            );
            let preview_pane = render_preview_pane(
                &self.preview,
                &image_ctx,
                self.t(&LocalizedMessage::new(keys::PREVIEW_TITLE)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_EMPTY)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_UNSUPPORTED)),
                cx,
            );
            h_resizable("editor-preview-split")
                .child(resizable_panel().child(editor_pane))
                .child(
                    resizable_panel()
                        .size_range(px(260.0)..px(960.0))
                        .child(preview_pane),
                )
                .into_any_element()
        } else {
            editor_pane
        }
    }

}
