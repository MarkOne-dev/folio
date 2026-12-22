use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::{
    App, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::command_palette::PaletteCommand;
use super::super::FolioShell;

impl FolioShell {
    pub(crate) fn toggle_project_switcher(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.project_switcher_open = !self.project_switcher_open;
        if self.project_switcher_open {
            self.app_menu_open = false;
            self.branch_switcher_open = false;
            self.palette_open = false;
        }
        cx.notify();
    }

    pub(crate) fn close_project_switcher(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.project_switcher_open = false;
        cx.notify();
    }


    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_project_switcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::FontWeight;

        let divider = |cx: &App| div().w_full().h(px(1.0)).my_1().bg(cx.theme().border);
        let section_header = |title: &'static str, cx: &App| {
            div()
                .w_full()
                .px_2p5()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(title)
        };

        let current_root = self.workspace.as_ref().map(|ws| ws.root().to_path_buf());
        let current_name = current_root.as_ref().map(|root| {
            root.file_name()
                .map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned())
        });

        let recent_paths: Vec<std::path::PathBuf> = self
            .config
            .general
            .recent_workspaces
            .iter()
            .filter(|path| path.is_dir() && current_root.as_ref() != Some(*path))
            .cloned()
            .collect();

        let mut panel = div()
            .id("project-switcher-surface")
            .absolute()
            .top(px(36.0))
            .left(px(96.0))
            .w(px(300.0))
            .v_flex()
            .gap_0p5()
            .p_1p5()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius_lg)
            .shadow_lg()
            .on_click(|_, _, cx| {
                cx.stop_propagation();
            })
            .child(section_header("This Window", cx));

        if let Some(name) = current_name {
            panel = panel.child(
                div()
                    .id("project-switcher:current")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(div().truncate().child(name))
                    .child(
                        Icon::new(LucideIcon::Check)
                            .size_3p5()
                            .text_color(cx.theme().accent),
                    )
                    .on_click(cx.listener(Self::close_project_switcher)),
            );
        } else {
            panel = panel.child(
                div()
                    .px_2p5()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No folder open"),
            );
        }

        panel = panel
            .child(divider(cx))
            .child(section_header("Recent Projects", cx));

        if recent_paths.is_empty() {
            panel = panel.child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No recent projects"),
            );
        } else {
            let mut list = div().w_full().max_h(px(240.0)).v_flex().gap_0p5();
            for (idx, path) in recent_paths.into_iter().enumerate() {
                let name = path
                    .file_name()
                    .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                let parent_hint = path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let open_path = path.clone();
                let new_win_path = path;
                list = list.child(
                    div()
                        .id(ElementId::Name(format!("project-switcher:recent:{idx}").into()))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2p5()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                            let in_new_window =
                                ev.modifiers().control || ev.modifiers().platform;
                            this.open_recent_workspace(&open_path, in_new_window, window, cx);
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .v_flex()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(name),
                                )
                                .children((!parent_hint.is_empty()).then(|| {
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(parent_hint)
                                })),
                        )
                        .child(
                            div()
                                .id(ElementId::Name(format!("project-switcher:new-win:{idx}").into()))
                                .p_1()
                                .rounded(cx.theme().radius)
                                .text_color(cx.theme().muted_foreground)
                                .hover(|style| {
                                    style
                                        .bg(cx.theme().accent.opacity(0.15))
                                        .text_color(cx.theme().foreground)
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.open_recent_workspace(&new_win_path, true, window, cx);
                                }))
                                .child(Icon::new(LucideIcon::ExternalLink).size_3()),
                        ),
                );
            }
            panel = panel.child(list);
        }

        panel = panel.child(divider(cx));
        let add_footer_action = |parent: gpui_kit::Stateful<gpui_kit::Div>,
                                 id: &'static str,
                                 label: &'static str,
                                 shortcut: &'static str,
                                 cmd: PaletteCommand,
                                 cx: &mut Context<Self>| {
            parent.child(
                div()
                    .id(ElementId::Name(id.into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(label)
                    .children((!shortcut.is_empty()).then(|| {
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(shortcut)
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.project_switcher_open = false;
                        this.execute_command(cmd, window, cx);
                    })),
            )
        };
        panel = add_footer_action(
            panel,
            "project-switcher:open-folder",
            "Open Local Folder…",
            "Ctrl-O",
            PaletteCommand::OpenFolder,
            cx,
        );
        panel = add_footer_action(
            panel,
            "project-switcher:open-new-window",
            "Open in New Window…",
            "",
            PaletteCommand::OpenInNewWindow,
            cx,
        );
        panel = add_footer_action(
            panel,
            "project-switcher:new-window",
            "New Window",
            "",
            PaletteCommand::NewWindow,
            cx,
        );

        div()
            .id("project-switcher-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(Self::close_project_switcher))
            .child(panel)
    }

}
