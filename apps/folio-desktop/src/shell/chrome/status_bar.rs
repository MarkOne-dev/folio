//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.


use std::time::Duration;

use folio_settings::config::DockSide;
use folio_settings::i18n::locales::keys;
use folio_settings::i18n::LocalizedMessage;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    Anchor, Context, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px,
};



use super::{FolioShell, SidebarMode};

impl FolioShell {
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
        let blame_badge = || {
            if !self.config.general.inline_blame_enabled {
                return None;
            }
            let active_doc = self.active_doc()?;
            let blame = self
                .active_blame
                .as_ref()
                .filter(|b| b.doc_id == active_doc.as_str())?;
            let label = format!("{}, {}", blame.author, blame.relative_time);
            let tooltip = if blame.uncommitted {
                "Uncommitted changes on this line".to_owned()
            } else {
                format!("{} ({})", blame.summary, blame.short_sha)
            };
            Some(
                Button::new("status-bar-git-blame")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::GitCommitHorizontal)
                    .label(SharedString::from(label))
                    .tooltip(tooltip),
            )
        };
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
                    .children(format_label)
                    .children(blame_badge()),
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
                    .children(format_label)
                    .children(blame_badge()),
                tools_dock,
            ),
        };

        StatusBar::new()
            .h(px(28.0))
            .w_full()
            .px_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .left(left_group)
            .right(right_group)
    }
}
