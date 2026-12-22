//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

mod sidebar;
mod status_bar;


use std::time::Duration;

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
    Anchor, ClickEvent, Context, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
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
}
