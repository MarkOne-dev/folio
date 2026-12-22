//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.


use folio_settings::config::AutoSaveMode;
use folio_settings::i18n::locales::keys;
use folio_settings::i18n::LocalizedMessage;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::{
    App, ClickEvent, Context, ElementId, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

use crate::command_palette::PaletteCommand;


use super::FolioShell;

impl FolioShell {
    pub(crate) fn toggle_app_menu(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.app_menu_open = !self.app_menu_open;
        if self.app_menu_open {
            self.project_switcher_open = false;
            self.branch_switcher_open = false;
            self.palette_open = false;
        }
        cx.notify();
    }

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

    pub(crate) fn close_app_menu(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.app_menu_open = false;
        cx.notify();
    }

    pub(crate) fn open_palette(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_PLACEHOLDER));
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
            state.set_value("", window, cx);
            state.focus_handle(cx).focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_palette(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        self.palette_query.clear();
        cx.notify();
    }

    pub(crate) fn on_palette_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.palette_open = false;
            self.palette_query.clear();
            cx.notify();
        }
    }

    pub(crate) fn execute_command(
        &mut self,
        command: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_query.clear();
        let dummy = ClickEvent::default();
        match command {
            PaletteCommand::OpenFolder => self.prompt_open_folder(&dummy, window, cx),
            PaletteCommand::OpenRecentProjects => {
                self.toggle_project_switcher(&dummy, window, cx);
            }
            PaletteCommand::OpenInNewWindow => {
                self.prompt_open_folder_new_window(&dummy, window, cx);
            }
            PaletteCommand::NewWindow => self.open_new_window(&dummy, cx),
            PaletteCommand::SaveDocument => self.save_active_document(&dummy, window, cx),
            PaletteCommand::ToggleSidebar => self.toggle_sidebar(&dummy, window, cx),
            PaletteCommand::TogglePreview => self.toggle_preview(&dummy, window, cx),
            PaletteCommand::ToggleDiagnostics => self.toggle_diagnostics(&dummy, window, cx),
            PaletteCommand::ToggleGitView => self.toggle_git_view(&dummy, window, cx),
            PaletteCommand::SwitchBranch => self.open_branch_switcher(&dummy, window, cx),
            PaletteCommand::ExportPdf => self.open_pdf_studio(&dummy, window, cx),
            PaletteCommand::OpenSettings => self.toggle_settings(&dummy, window, cx),
            PaletteCommand::ToggleTheme => self.toggle_theme(&dummy, window, cx),
            PaletteCommand::SwitchLocale => self.toggle_locale(&dummy, window, cx),
            PaletteCommand::ManageWorkspaceTrust => self.open_workspace_trust_modal(cx),
            PaletteCommand::ClearTrustedWorkspaces => self.clear_all_trusted_workspaces(cx),
        }
    }

    pub(crate) fn render_command_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.palette_query.trim().to_lowercase();
        let empty_label = self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_EMPTY));

        let matches: Vec<(PaletteCommand, SharedString)> = PaletteCommand::ALL
            .iter()
            .copied()
            .map(|cmd| {
                let label: SharedString = cmd
                    .static_label()
                    .map_or_else(|| self.t(&LocalizedMessage::new(cmd.label_key())), SharedString::from);
                (cmd, label)
            })
            .filter(|(_, label)| query.is_empty() || label.to_lowercase().contains(&query))
            .collect();

        let mut list = div().v_flex().gap_1().w_full().py_1();
        if matches.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty_label),
            );
        } else {
            for (cmd, label) in matches {
                list = list.child(
                    div()
                        .id(ElementId::Name(cmd.id().into()))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .px_3()
                        .py_2()
                        .rounded(cx.theme().radius)
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .child(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_command(cmd, window, cx);
                        })),
                );
            }
        }

        div()
            .id("command-palette-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .v_flex()
            .items_center()
            .pt(px(88.0))
            .px_4()
            .bg(cx.theme().background.opacity(0.6))
            .on_key_down(cx.listener(Self::on_palette_key_down))
            .on_click(cx.listener(Self::close_palette))
            .child(
                div()
                    .id("command-palette-surface")
                    .w_full()
                    .max_w(px(520.0))
                    .v_flex()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .overflow_hidden()
                    .p_2()
                    .gap_2()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.palette_input))
                    .child(list),
            )
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_app_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut menu = div()
            .id("app-menu-surface")
            .absolute()
            .top(px(36.0))
            .left(px(8.0))
            .w(px(268.0))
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
            });

        let add_cmd_item = |menu: gpui_kit::Stateful<gpui_kit::Div>,
                            cmd: PaletteCommand,
                            elem_id: &'static str,
                            shortcut: &'static str,
                            this: &Self,
                            cx: &mut Context<Self>| {
            let label = cmd
                .static_label()
                .map_or_else(|| this.t(&LocalizedMessage::new(cmd.label_key())), gpui_kit::SharedString::from);
            menu.child(
                div()
                    .id(ElementId::Name(elem_id.into()))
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
                        this.app_menu_open = false;
                        this.execute_command(cmd, window, cx);
                    })),
            )
        };
        let divider = |cx: &App| div().w_full().h(px(1.0)).my_1().bg(cx.theme().border);

        let new_proj_label = self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE));
        menu = menu.child(
            div()
                .id("app-menu:new-project")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(new_proj_label)
                .on_click(cx.listener(Self::open_new_project_modal)),
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::OpenFolder,
            "app-menu:open-folder",
            "Ctrl-O",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::OpenInNewWindow,
            "app-menu:open-in-new-window",
            "",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::NewWindow,
            "app-menu:new-window",
            "",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::ExportPdf,
            "app-menu:export-pdf",
            "",
            self,
            cx,
        );
        let auto_save_title = self.t(&LocalizedMessage::new(keys::SETTINGS_EDITOR_AUTO_SAVE));
        let auto_save_active = self.config.editor.effective_auto_save_mode() != AutoSaveMode::Off;
        menu = menu.child(
            div()
                .id("app-menu:auto-save")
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
                .child(auto_save_title)
                .children(auto_save_active.then(|| {
                    Icon::new(LucideIcon::Check)
                        .xsmall()
                        .text_color(cx.theme().primary)
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_auto_save(cx);
                })),
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::OpenSettings,
            "app-menu:settings",
            "Ctrl-,",
            self,
            cx,
        );
        let open_file_label = self.t(&LocalizedMessage::new(keys::MENU_OPEN_SETTINGS_FILE));
        menu = menu.child(
            div()
                .id("app-menu:settings-file")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(open_file_label)
                .on_click(cx.listener(Self::open_global_settings_file)),
        );

        menu = menu.child(divider(cx));

        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleTheme,
            "app-menu:theme",
            "",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::SwitchLocale,
            "app-menu:locale",
            "",
            self,
            cx,
        );

        menu = menu.child(divider(cx));

        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleSidebar,
            "app-menu:explorer",
            "Ctrl-B",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::TogglePreview,
            "app-menu:preview",
            "",
            self,
            cx,
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleDiagnostics,
            "app-menu:diagnostics",
            "",
            self,
            cx,
        );
        let term_label = self.t(&LocalizedMessage::new(keys::TERMINAL_ACTION_TOGGLE));
        menu = menu.child(
            div()
                .id("app-menu:terminal")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(term_label)
                .on_click(cx.listener(|this, ev, window, cx| {
                    this.app_menu_open = false;
                    this.toggle_terminal(ev, window, cx);
                })),
        );
        menu = add_cmd_item(
            menu,
            PaletteCommand::ToggleGitView,
            "app-menu:git",
            "",
            self,
            cx,
        );

        menu = menu.child(divider(cx));

        let setup_label = if self.locale == crate::shell::UiLocale::Spanish {
            "Asistente de bienvenida…"
        } else {
            "Setup Wizard…"
        };
        menu = menu.child(
            div()
                .id("app-menu:onboarding")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(setup_label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.app_menu_open = false;
                    this.onboarding_step = 0;
                    this.onboarding_open = true;
                    cx.notify();
                })),
        );

        let quit_label = self.t(&LocalizedMessage::new(keys::MENU_QUIT));
        menu = menu.child(
            div()
                .id("app-menu:quit")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_sm()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .child(quit_label)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Ctrl-Q"),
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    cx.quit();
                })),
        );

        div()
            .id("app-menu-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .on_click(cx.listener(Self::close_app_menu))
            .child(menu)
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

    // Combines status metadata on the left with Zed-style dock buttons on the right.
}
