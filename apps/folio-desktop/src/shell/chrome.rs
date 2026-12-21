//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.


use std::time::Duration;

use folio_settings::config::DockSide;
use folio_settings::i18n::locales::keys;
use folio_settings::i18n::LocalizedMessage;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar,
};
use gpui_kit::{
    Anchor, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};



use super::{FolioShell, SidebarMode};

impl FolioShell {
    pub(crate) fn toggle_sidebar(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    pub(crate) fn render_title_bar_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let preview_tooltip = self.t(&LocalizedMessage::new(keys::PREVIEW_ACTION_TOGGLE));
        let theme_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME));
        let open_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));
        let search_tooltip = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let theme_icon = if cx.theme().mode.is_dark() {
            IconName::Sun
        } else {
            IconName::Moon
        };

        div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("shell-title-search")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Search)
                    .tooltip(search_tooltip)
                    .on_click(cx.listener(Self::show_search)),
            )
            .child(
                Button::new("shell-open-commands")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Command)
                    .tooltip(self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_OPEN)))
                    .on_click(cx.listener(Self::open_palette)),
            )
            .child(
                Button::new("shell-title-open-folder")
                    .ghost()
                    .xsmall()
                    .icon(IconName::FolderOpen)
                    .tooltip(open_tooltip)
                    .on_click(cx.listener(Self::prompt_open_folder)),
            )
            .child(
                Button::new("shell-toggle-preview")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::PanelRight)
                    .tooltip(preview_tooltip)
                    .on_click(cx.listener(Self::toggle_preview)),
            )
            .children(self.workspace.is_some().then(|| {
                Button::new("shell-open-pdf-studio")
                    .outline()
                    .xsmall()
                    .selected(self.pdf_studio.open)
                    .icon(LucideIcon::BookOpen)
                    .label("PDF Studio")
                    .tooltip(self.t(&LocalizedMessage::new(keys::PDF_ACTION_OPEN)))
                    .on_click(cx.listener(|this, ev, window, cx| {
                        if this.pdf_studio.open {
                            this.close_pdf_studio(ev, window, cx);
                        } else {
                            this.open_pdf_studio(ev, window, cx);
                        }
                    }))
            }))
            .child(
                Button::new("shell-toggle-locale")
                    .ghost()
                    .xsmall()
                    .label(self.locale.short_code())
                    .tooltip(self.t(&LocalizedMessage::new(keys::SHELL_ACTION_SWITCH_LOCALE)))
                    .on_click(cx.listener(Self::toggle_locale)),
            )
            .child(
                Button::new("shell-toggle-theme")
                    .ghost()
                    .xsmall()
                    .icon(theme_icon)
                    .tooltip(theme_tooltip)
                    .on_click(cx.listener(Self::toggle_theme)),
            )
    }

    fn render_title_bar_trust_badge(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_active_workspace_trusted() {
            Button::new("titlebar-workspace-trust")
                .ghost()
                .xsmall()
                .icon(LucideIcon::ShieldCheck)
                .tooltip("Trusted Workspace (click to manage)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_workspace_trust_modal(cx);
                }))
        } else {
            Button::new("titlebar-workspace-trust")
                .outline()
                .xsmall()
                .icon(LucideIcon::ShieldAlert)
                .label("Restricted")
                .tooltip("Restricted Mode: click to trust workspace")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_workspace_trust_modal(cx);
                }))
        }
    }

    pub(crate) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let app_name = self.t(&LocalizedMessage::new(keys::APP_NAME));
        let workspace_name: Option<SharedString> = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.root().file_name())
            .map(|name| name.to_string_lossy().into_owned().into());
        let sidebar_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_SIDEBAR));

        TitleBar::new().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("shell-toggle-sidebar")
                                .ghost()
                                .xsmall()
                                .icon(IconName::PanelLeft)
                                .tooltip(sidebar_tooltip)
                                .on_click(cx.listener(Self::toggle_sidebar)),
                        )
                        .child(
                            Button::new("shell-app-menu-button")
                                .ghost()
                                .xsmall()
                                .label(app_name)
                                .on_click(cx.listener(Self::toggle_app_menu)),
                        )
                        .children(workspace_name.map(|name| {
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(name)
                        }))
                        .children(
                            self.workspace
                                .as_ref()
                                .map(|_| self.render_title_bar_trust_badge(cx)),
                        )
                        .children(self.git_branch.as_deref().map(|branch| {
                            let branch_name = branch.to_owned();
                            let pending_changes = self.git_change_count();
                            let switch_label =
                                self.t(&LocalizedMessage::new(keys::GIT_BRANCH_SWITCH));
                            HoverCard::new("titlebar-branch-hover")
                                .anchor(Anchor::BottomLeft)
                                .open_delay(Duration::from_millis(350))
                                .close_delay(Duration::from_millis(150))
                                .trigger(
                                    Button::new("titlebar-branch-switcher")
                                        .ghost()
                                        .xsmall()
                                        .icon(LucideIcon::GitBranch)
                                        .label(SharedString::from(branch_name.clone()))
                                        .on_click(cx.listener(Self::open_branch_switcher)),
                                )
                                .content(move |_, _, cx| {
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .min_w(px(180.0))
                                        .child(
                                            div()
                                                .h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().popover_foreground)
                                                .child(Icon::new(LucideIcon::GitBranch).xsmall())
                                                .child(branch_name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(format!(
                                                    "{pending_changes} pending change(s) · {switch_label}"
                                                )),
                                        )
                                })
                        })),
                )
                .child(self.render_title_bar_actions(cx)),
        )
    }

    #[allow(dead_code)]
    pub(crate) fn render_dock_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let explorer_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer;
        let git_active = self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl;
        let changes = self.git_change_count();
        let explorer_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let git_tooltip = self.t(&LocalizedMessage::new(keys::GIT_TITLE));

        let explorer_color = if explorer_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let git_color = if git_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };

        let search_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Search;
        let search_color = if search_active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let search_tooltip = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let settings_color = if self.settings_open {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let settings_tooltip = self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE));

        div()
            .w(px(38.0))
            .h_full()
            .v_flex()
            .items_center()
            .justify_between()
            .py_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("dock-rail-explorer")
                            .ghost()
                            .small()
                            .icon(Icon::new(LucideIcon::FolderTree).text_color(explorer_color))
                            .tooltip(explorer_tooltip)
                            .on_click(cx.listener(Self::show_explorer)),
                    )
                    .child(
                        Button::new("dock-rail-search")
                            .ghost()
                            .small()
                            .icon(Icon::new(LucideIcon::Search).text_color(search_color))
                            .tooltip(search_tooltip)
                            .on_click(cx.listener(Self::show_search)),
                    )
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .child(
                                Button::new("dock-rail-git")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(LucideIcon::GitBranch).text_color(git_color))
                                    .tooltip(git_tooltip)
                                    .on_click(cx.listener(Self::toggle_git_view)),
                            )
                            .children((changes > 0).then(|| {
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().primary)
                                    .child(changes.to_string())
                            })),
                    ),
            )
            .child(
                Button::new("dock-rail-settings")
                    .ghost()
                    .small()
                    .icon(Icon::new(LucideIcon::Settings).text_color(settings_color))
                    .tooltip(settings_tooltip)
                    .on_click(cx.listener(Self::toggle_settings)),
            )
    }

    fn render_explorer_header(&self, title: SharedString, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h_flex()
            .items_center()
            .justify_between()
            .px_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .children(self.workspace.is_some().then(|| {
                div()
                    .h_flex()
                    .items_center()
                    .gap_0p5()
                    .child(
                        Button::new("explorer-new-file")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::FilePlus)
                            .tooltip("New File")
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.open_explorer_prompt(
                                    crate::shell::ExplorerPromptKind::NewFile {
                                        parent_dir: std::path::PathBuf::new(),
                                    },
                                    "",
                                    "filename.md",
                                    win,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("explorer-new-folder")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::FolderPlus)
                            .tooltip("New Folder")
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.open_explorer_prompt(
                                    crate::shell::ExplorerPromptKind::NewFolder {
                                        parent_dir: std::path::PathBuf::new(),
                                    },
                                    "",
                                    "folder-name",
                                    win,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("explorer-collapse-all")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::ChevronsDownUp)
                            .tooltip("Collapse All Folders")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.collapse_all_explorer_dirs(cx);
                            })),
                    )
            }))
    }

    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.sidebar_mode == SidebarMode::Search {
            return self.render_search_panel(cx).into_any_element();
        }
        if self.sidebar_mode == SidebarMode::SourceControl {
            return self.render_source_control(cx).into_any_element();
        }
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let content = if self.workspace.is_none() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_EMPTY)))
                .into_any_element()
        } else {
            let rows = self.file_tree.flatten(&self.expanded_dirs);
            if rows.is_empty() {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.t(&LocalizedMessage::new(keys::EXPLORER_NO_DOCUMENTS)))
                    .into_any_element()
            } else {
                let mut list = div()
                    .id("explorer-tree-scroll")
                    .size_full()
                    .v_flex()
                    .gap_0p5()
                    .overflow_y_scroll();
                for row in rows {
                    list = list.child(self.render_tree_row(row, cx));
                }
                list.into_any_element()
            }
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_2()
            .py_3()
            .gap_2()
            .overflow_hidden()
            .child(self.render_explorer_header(title, cx))
            .children(self.explorer_prompt.as_ref().map(|p| self.render_explorer_prompt_bar(p, cx)))
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state_label = if let Some(err) = &self.status_error {
            SharedString::from(err.clone())
        } else if self.active_doc().is_some() {
            let key = if self.active_is_dirty() {
                keys::EDITOR_UNSAVED
            } else {
                keys::EDITOR_SAVED
            };
            self.t(&LocalizedMessage::new(key))
        } else {
            self.t(&LocalizedMessage::new(keys::SHELL_STATUS_READY))
        };
        let format_label: Option<SharedString> = self.active_format_label().map(Into::into);
        let diag_count = self.unified_diagnostics().len();
        let git_count = self.git_change_count();
        let explorer_active = self.sidebar_open && self.sidebar_mode == SidebarMode::Explorer;
        let git_active = self.sidebar_open && self.sidebar_mode == SidebarMode::SourceControl;
        let settings_active = self.settings_open;

        let tools_dock = div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("status-dock-explorer")
                    .ghost()
                    .xsmall()
                    .selected(explorer_active)
                    .icon(LucideIcon::FolderTree)
                    .tooltip(self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE)))
                    .on_click(cx.listener(Self::show_explorer)),
            )
            .child(
                Button::new("status-dock-terminal")
                    .ghost()
                    .xsmall()
                    .selected(self.terminal_open)
                    .icon(LucideIcon::Terminal)
                    .tooltip(self.t(&LocalizedMessage::new(keys::TERMINAL_ACTION_TOGGLE)))
                    .on_click(cx.listener(Self::toggle_terminal)),
            )
            .child(
                Button::new("status-dock-edit-prediction")
                    .ghost()
                    .xsmall()
                    .selected(self.config.editor.edit_prediction_enabled)
                    .icon(LucideIcon::Sparkles)
                    .label(if self.config.editor.edit_prediction_enabled {
                        "Pred: On"
                    } else {
                        "Pred: Off"
                    })
                    .tooltip("Toggle AI Edit Prediction (Alt+\\ on demand)")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.config.editor.edit_prediction_enabled =
                            !this.config.editor.edit_prediction_enabled;
                        if !this.config.editor.edit_prediction_enabled {
                            this.edit_prediction_suggestion = None;
                            this.edit_prediction_loading = false;
                        }
                        this.persist_config();
                        cx.notify();
                    })),
            )
            .child({
                let diag_hint =
                    self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_ACTION_TOGGLE));
                HoverCard::new("status-dock-diagnostics-hover")
                    .anchor(Anchor::TopLeft)
                    .open_delay(Duration::from_millis(350))
                    .close_delay(Duration::from_millis(150))
                    .trigger(
                        div()
                            .relative()
                            .h_flex()
                            .items_center()
                            .child(
                                Button::new("status-dock-diagnostics")
                                    .ghost()
                                    .xsmall()
                                    .selected(self.diagnostics_open)
                                    .icon(LucideIcon::Bug)
                                    .on_click(cx.listener(Self::toggle_diagnostics)),
                            )
                            .children((diag_count > 0).then(|| {
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(cx.theme().danger)
                            })),
                    )
                    .content(move |_, _, cx| {
                        div()
                            .v_flex()
                            .gap_1()
                            .min_w(px(170.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().popover_foreground)
                                    .child(format!("{diag_count} active diagnostic(s)")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(diag_hint.clone()),
                            )
                    })
            })
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .child(
                        Button::new("status-dock-git")
                            .ghost()
                            .xsmall()
                            .selected(git_active)
                            .icon(LucideIcon::GitBranch)
                            .tooltip(self.t(&LocalizedMessage::new(keys::GIT_TITLE)))
                            .on_click(cx.listener(Self::toggle_git_view)),
                    )
                    .children((git_count > 0).then(|| {
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().primary)
                            .child(git_count.to_string())
                    })),
            )
            .child(
                Button::new("status-dock-settings")
                    .ghost()
                    .xsmall()
                    .selected(settings_active)
                    .icon(LucideIcon::Settings)
                    .tooltip(self.t(&LocalizedMessage::new(keys::SETTINGS_TITLE)))
                    .on_click(cx.listener(Self::toggle_settings)),
            );

        let agent_dock_btns = self.workspace.is_some().then(|| {
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("status-dock-agent-threads")
                        .ghost()
                        .xsmall()
                        .selected(self.agent_panel.threads_open)
                        .icon(LucideIcon::PanelLeft)
                        .tooltip("Threads sidebar")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.agent_panel.threads_open = !this.agent_panel.threads_open;
                            if this.agent_panel.threads_open {
                                this.agent_panel.open = true;
                            }
                            this.agent_panel.new_thread_menu_open = false;
                            this.agent_panel.settings_menu_open = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("status-dock-agent")
                        .ghost()
                        .xsmall()
                        .selected(self.agent_panel.open)
                        .icon(LucideIcon::Sparkles)
                        .tooltip(self.t(&LocalizedMessage::new(keys::AGENT_PANEL_TITLE)))
                        .on_click(cx.listener(Self::toggle_agent_panel)),
                )
        });

        let (left_group, right_group) = match self.config.agent.dock_side {
            DockSide::Right => (
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .child(tools_dock)
                    .child(state_label)
                    .children(format_label),
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .children(agent_dock_btns),
            ),
            DockSide::Left => (
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .children(agent_dock_btns)
                    .child(state_label)
                    .children(format_label),
                tools_dock,
            ),
        };

        div()
            .h(px(28.0))
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .px_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(left_group)
            .child(right_group)
    }
}
