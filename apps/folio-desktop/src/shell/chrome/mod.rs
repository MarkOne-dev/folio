//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

mod sidebar;
mod status_bar;


use std::time::Duration;

use folio_settings::config::WindowControlsLayout;
use folio_settings::i18n::locales::keys;
use folio_settings::i18n::LocalizedMessage;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, App, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, WindowControlArea, div, px,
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

    pub(crate) fn render_title_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let app_name = self.t(&LocalizedMessage::new(keys::APP_NAME));
        let workspace_name: Option<SharedString> = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.root().file_name())
            .map(|name| name.to_string_lossy().into_owned().into());
        let sidebar_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_SIDEBAR));

        let layout = self.config.general.window_controls_layout;
        let use_builtin_controls = cfg!(target_os = "macos") || layout == WindowControlsLayout::Auto;
        let custom_controls_left =
            !cfg!(target_os = "macos") && layout == WindowControlsLayout::Left;
        let custom_controls_right =
            !cfg!(target_os = "macos") && layout == WindowControlsLayout::Right;

        TitleBar::new().window_controls(use_builtin_controls).child(
            div()
                .w_full()
                .h_full()
                .h_flex()
                .items_center()
                .justify_between()
                .when(!custom_controls_left && !custom_controls_right, |this| {
                    this.px_2()
                })
                .when(custom_controls_left && !custom_controls_right, |this| {
                    this.pr_2()
                })
                .when(custom_controls_right && !custom_controls_left, |this| {
                    this.pl_2()
                })
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .when(custom_controls_left, |this| {
                            this.h_full()
                                .child(render_custom_window_controls(window, true, cx))
                        })
                        .child(
                            Button::new("shell-home-chat")
                                .ghost()
                                .xsmall()
                                .icon(IconName::ArrowUp)
                                .label("Chat")
                                .tooltip("Volver al Chat Agent-First")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.editor_workspace_mode = false;
                                    this.home_section = crate::shell::HomeSection::Compose;
                                    cx.notify();
                                })),
                        )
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
                        .child(
                            Button::new("titlebar-project-switcher")
                                .ghost()
                                .xsmall()
                                .selected(self.project_switcher_open)
                                .label(workspace_name.unwrap_or_else(|| SharedString::from("Open Project…")))
                                .tooltip("Open Recent Projects (Ctrl-Alt-O)")
                                .on_click(cx.listener(Self::toggle_project_switcher)),
                        )
                        .children(
                            self.workspace
                                .as_ref()
                                .map(|_| self.render_title_bar_trust_badge(cx)),
                        )
                        .children(self.render_title_bar_branch_switcher(cx)),
                )
                .child(
                    div()
                        .h_full()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(self.render_title_bar_actions(cx))
                        .when(custom_controls_right, |this| {
                            this.child(render_custom_window_controls(window, false, cx))
                        }),
                ),
        )
    }

    fn render_title_bar_branch_switcher(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let branch_name = self.git_branch.as_deref()?.to_owned();
        let pending_changes = self.git_change_count();
        let switch_label = self.t(&LocalizedMessage::new(keys::GIT_BRANCH_SWITCH));
        Some(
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
                }),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowControlKind {
    Minimize,
    MaximizeOrRestore(bool),
    Close,
}

pub(crate) fn render_custom_window_controls(
    window: &Window,
    close_first: bool,
    cx: &App,
) -> impl IntoElement {
    let is_maximized = window.is_maximized();
    let order = if close_first {
        [
            WindowControlKind::Close,
            WindowControlKind::Minimize,
            WindowControlKind::MaximizeOrRestore(is_maximized),
        ]
    } else {
        [
            WindowControlKind::Minimize,
            WindowControlKind::MaximizeOrRestore(is_maximized),
            WindowControlKind::Close,
        ]
    };

    div()
        .h_full()
        .h_flex()
        .items_center()
        .flex_shrink_0()
        .children(
            order
                .into_iter()
                .map(|kind| render_window_control_button(kind, cx)),
        )
}

fn render_window_control_button(kind: WindowControlKind, cx: &App) -> impl IntoElement {
    let (id, icon, area, is_close) = match kind {
        WindowControlKind::Minimize => (
            "folio-window-minimize",
            IconName::WindowMinimize,
            WindowControlArea::Min,
            false,
        ),
        WindowControlKind::MaximizeOrRestore(true) => (
            "folio-window-restore",
            IconName::WindowRestore,
            WindowControlArea::Max,
            false,
        ),
        WindowControlKind::MaximizeOrRestore(false) => (
            "folio-window-maximize",
            IconName::WindowMaximize,
            WindowControlArea::Max,
            false,
        ),
        WindowControlKind::Close => (
            "folio-window-close",
            IconName::WindowClose,
            WindowControlArea::Close,
            true,
        ),
    };

    let hover_background = if is_close {
        cx.theme().danger
    } else {
        cx.theme().secondary_hover
    };
    let hover_text = if is_close {
        cx.theme().danger_foreground
    } else {
        cx.theme().secondary_foreground
    };
    let active_bg = if is_close {
        cx.theme().danger_active
    } else {
        cx.theme().secondary_active
    };

    let mut el = div()
        .id(id)
        .flex()
        .w(px(34.0))
        .h_full()
        .flex_shrink_0()
        .justify_center()
        .items_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_background).text_color(hover_text))
        .active(move |style| style.bg(active_bg).text_color(hover_text))
        .child(Icon::new(icon).small());

    if cfg!(target_os = "windows") {
        el = el.window_control_area(area);
    } else {
        el = el
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                match kind {
                    WindowControlKind::Minimize => window.minimize_window(),
                    WindowControlKind::MaximizeOrRestore(_) => window.zoom_window(),
                    WindowControlKind::Close => window.remove_window(),
                }
            });
    }

    el
}
