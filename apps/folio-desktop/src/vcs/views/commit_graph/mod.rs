//! Presentation views for the VCS bounded context.

mod uncommitted;

use crate::shell::FolioShell;
use crate::vcs::panel::{
    render_git_ref_badges, render_graph_lanes_sized,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};

impl FolioShell {
    /// Renders the visual branch graph tree with lanes and ref badges.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_git_graph_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.commit_graph.is_empty() {
            return div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::GIT_HISTORY_EMPTY)))
                .into_any_element();
        }

        let mut list = div().v_flex().w_full().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .pb_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} commits", self.commit_graph.len())),
                )
                .child(
                    Button::new("open-full-git-graph")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Maximize)
                        .label("Open Graph")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected_commit = None;
                            this.active_diff = None;
                            this.git_graph_open = true;
                            cx.notify();
                        })),
                ),
        );
        if let Some(uncommitted) = self.render_uncommitted_graph_section(14.0, 32.0, false, cx) {
            list = list.child(uncommitted);
        }
        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let is_selected = self
                .selected_commit
                .as_ref()
                .is_some_and(|d| d.summary.hash == hash);
            let bg = if is_selected {
                cx.theme().secondary
            } else {
                cx.theme().sidebar
            };
            let row_h = if row.commit.refs.is_empty() {
                40.0
            } else {
                60.0
            };
            let lanes = render_graph_lanes_sized(row, row_h, 14.0, cx);
            let subject: SharedString = row.commit.subject.clone().into();
            let meta: SharedString =
                format!("{} · {}", row.commit.author_name, row.commit.relative_date).into();
            let row_id = ElementId::Name(format!("git-commit:{hash}").into());
            let refs_strip = render_git_ref_badges(&row.commit.refs, 2, cx);

            list = list.child(
                div()
                    .id(row_id)
                    .w_full()
                    .h(px(row_h))
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .bg(bg)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit(&hash, cx);
                    }))
                    .child(lanes)
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(subject),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(meta),
                            )
                            .children((!row.commit.refs.is_empty()).then_some(refs_strip)),
                    ),
            );
        }

        list.into_any_element()
    }

    /// Renders a wide Zed-style Git Graph view in the center editor area.
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_full_git_graph_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(LucideIcon::GitBranch).small())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Git Graph"),
                    )
                    .children(self.git_branch.as_ref().map(|b| {
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().primary.opacity(0.15))
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child(SharedString::from(b.clone()))
                    })),
            )
            .child(
                Button::new("close-full-git-graph")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.git_graph_open = false;
                        cx.notify();
                    })),
            );

        let col_header = div()
            .w_full()
            .h_flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.4))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(div().w(px(120.0)).child("Graph"))
            .child(div().flex_1().min_w_0().child("Commit / Refs"))
            .child(div().w(px(140.0)).child("Author"))
            .child(div().w(px(72.0)).child("Hash"))
            .child(div().w(px(90.0)).text_right().child("Date"));

        let mut rows_col = div()
            .id("full-git-graph-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .v_flex()
            .overflow_y_scroll();

        if let Some(uncommitted) = self.render_uncommitted_graph_section(16.0, 32.0, true, cx) {
            rows_col = rows_col.child(uncommitted);
        }

        for row in &self.commit_graph {
            let hash = row.commit.hash.clone();
            let short_hash: SharedString = row.commit.short_hash.clone().into();
            let subject: SharedString = row.commit.subject.clone().into();
            let author: SharedString = row.commit.author_name.clone().into();
            let date: SharedString = row.commit.relative_date.clone().into();
            let lanes = render_graph_lanes_sized(row, 32.0, 16.0, cx);
            let refs_strip = render_git_ref_badges(&row.commit.refs, 4, cx);
            let has_refs = !row.commit.refs.is_empty();

            rows_col = rows_col.child(
                div()
                    .id(ElementId::Name(format!("full-git-row:{hash}").into()))
                    .w_full()
                    .h(px(32.0))
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border.opacity(0.4))
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary.opacity(0.6)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_commit(&hash, cx);
                    }))
                    .child(div().min_w(px(120.0)).h_flex().items_center().child(lanes))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .children(has_refs.then_some(refs_strip))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(subject),
                            ),
                    )
                    .child(
                        div()
                            .w(px(140.0))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(author),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child(short_hash),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .text_right()
                            .truncate()
                            .child(date),
                    ),
            );
        }

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .child(header)
            .child(col_header)
            .child(rows_col)
    }

}
