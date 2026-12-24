use std::rc::Rc;

use super::super::*;
use crate::agent::panel::{
    AgentPanelLabels, render_agent_feed_scroller, render_composer_and_meter,
};
use crate::icons::acp_agent_icon_element;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::list::ListItem;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::gpui::{AnyElement, MouseButton, deferred};

impl FolioShell {
    pub(super) fn render_home_compose(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hero_title = self.t(&LocalizedMessage::new(keys::HOME_HERO_TITLE));
        let hero_subtitle = self.t(&LocalizedMessage::new(keys::HOME_HERO_SUBTITLE));
        let typst_note = self.t(&LocalizedMessage::new(keys::HOME_TYPST_INCLUDED));

        let hero = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                gpui_kit::svg()
                    .path("icons/folio/folio.svg")
                    .size(px(52.0))
                    .text_color(cx.theme().muted_foreground.opacity(0.32)),
            )
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(hero_title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .text_center()
                            .child(hero_subtitle),
                    ),
            );

        let bottom_composer = div()
            .w_full()
            .max_w(px(680.0))
            .v_flex()
            .items_center()
            .gap_2()
            .child(self.render_home_agent_and_composer(cx))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().success),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(typst_note),
                    ),
            );

        let active_thread = self.agent_panel.current_thread();
        let has_chat_activity = self.agent_panel.running
            || active_thread.is_some_and(|t| {
                !t.entries.is_empty()
                    || t.acp_connecting
                    || t.acp_auth_prompt.is_some()
                    || t.acp_trust_prompt.is_some()
            });

        let upper_area = if has_chat_activity {
            self.render_home_chat_feed(cx).into_any_element()
        } else {
            hero.into_any_element()
        };

        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_between()
            .child(upper_area)
            .child(bottom_composer)
    }

    fn render_home_chat_feed(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };
        let callbacks = Self::build_agent_panel_callbacks(cx);
        let feed = render_agent_feed_scroller(
            &self.agent_panel,
            &self.agent_scroller,
            &active_model,
            cx.theme().background,
            &Rc::new(callbacks.authenticate_acp),
            &Rc::new(callbacks.login_acp_terminal),
            &Rc::new(callbacks.cancel_acp_connect),
            &Rc::new(callbacks.trust_acp_workspace_terminal),
            &Rc::new(callbacks.toggle_skill),
            &Rc::new(callbacks.toggle_work_group),
            &Rc::new(callbacks.open_tool_diff),
            &Rc::new(callbacks.toggle_entry_expand),
            &Rc::new(callbacks.copy_text),
            &Rc::new(callbacks.respond_permission),
            cx,
        );
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(px(680.0))
            .child(feed)
    }

    fn render_home_agent_and_composer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_thread = self.agent_panel.current_thread();
        let active_kind = active_thread.map_or(ThreadKind::FolioAgent, |t| t.kind.clone());
        let active_provider = AgentProviderKind::from_id(&self.config.agent.provider);
        let active_model = if self.config.agent.model.trim().is_empty() {
            active_provider.default_model().to_owned()
        } else {
            self.config.agent.model.clone()
        };
        let configured_providers = self.configured_agent_providers();
        let labels = AgentPanelLabels {
            title: self.t(&LocalizedMessage::new(keys::AGENT_PANEL_TITLE)),
            send: self.t(&LocalizedMessage::new(keys::AGENT_SEND)),
            restore_checkpoint: self.t(&LocalizedMessage::new(keys::AGENT_RESTORE_CHECKPOINT)),
            model_badge: active_model.clone().into(),
        };

        let callbacks = Self::build_agent_panel_callbacks(cx);
        let (context_meter, prompt_box) = render_composer_and_meter(
            &self.agent_panel,
            &labels,
            &self.agent_prompt_input,
            &[],
            active_provider,
            &active_model,
            &configured_providers,
            active_thread,
            true,
            &Rc::new(callbacks.toggle_skill),
            &Rc::new(callbacks.attach_file),
            &Rc::new(callbacks.remove_attached_file),
            &Rc::new(callbacks.select_provider_model),
            &Rc::new(callbacks.toggle_diagnostics_ctx),
            &Rc::new(callbacks.toggle_selection_ctx),
            &Rc::new(callbacks.toggle_git_ctx),
            &Rc::new(callbacks.run_slash_command),
            &Rc::new(callbacks.select_acp_model),
            &Rc::new(callbacks.select_acp_mode),
            &Rc::new(callbacks.open_external_url),
            &Rc::new(callbacks.open_settings),
            &Rc::new(callbacks.set_acp_config_option),
            &Rc::new(callbacks.hover_acp_model),
            &Rc::new(callbacks.hover_usage),
            &Rc::new(callbacks.preview_attached_image),
            &Rc::new(callbacks.toggle_voice_playback),
            &Rc::new(callbacks.toggle_voice_recording),
            callbacks.compact_thread,
            callbacks.toggle_mode_picker,
            callbacks.toggle_model_picker,
            callbacks.cycle_voice_device,
            callbacks.discard_voice_recording,
            callbacks.toggle_attach_menu,
            callbacks.toggle_mode,
            callbacks.toggle_skills_popover,
            callbacks.composer_key_down,
            callbacks.send_or_stop,
            cx,
        );

        let top_bar = div()
            .w_full()
            .px_3()
            .h_flex()
            .items_center()
            .gap_1p5()
            .child(self.render_home_agent_selector(&active_kind, cx))
            .child(self.render_home_project_selector(cx))
            .child(self.render_home_branch_selector(cx));

        div()
            .w_full()
            .relative()
            .v_flex()
            .gap_1()
            .child(top_bar)
            .children(context_meter)
            .child(prompt_box)
    }

    fn render_home_agent_selector(
        &self,
        active_kind: &ThreadKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active_label: SharedString = match active_kind {
            ThreadKind::FolioAgent => "Folio AI".to_owned(),
            ThreadKind::AcpAgent { name, .. } | ThreadKind::ExternalAgent { name, .. } => {
                name.clone()
            }
            ThreadKind::Terminal => "Terminal".to_owned(),
        }
        .into();
        let active_icon = render_agent_kind_icon(active_kind, 15.0, cx);
        let options = self.collect_available_agent_options();

        let popover = self.home_agent_picker_open.then(|| {
            deferred(
                div()
                    .id("home-agent-picker-popover")
                    .absolute()
                    .bottom_full()
                    .left_0()
                    .mb_1()
                    .w(px(260.0))
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .p_1p5()
                    .shadow_lg()
                    .v_flex()
                    .gap_0p5()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(options.into_iter().enumerate().map(|(ix, opt)| {
                        let active = *active_kind == opt.kind;
                        let icon = render_agent_kind_icon(&opt.kind, 15.0, cx);
                        let kind = opt.kind;
                        ListItem::new(("home-agent-opt", ix))
                            .rounded(cx.theme().radius)
                            .selected(active)
                            .on_click(cx.listener(move |this, _, win, cx| {
                                this.start_new_agent_thread_kind(&kind, win, cx);
                                this.home_agent_picker_open = false;
                                this.agent_panel.model_picker_open = false;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(icon)
                                            .child(opt.label)
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(opt.badge),
                                            ),
                                    )
                                    .when(active, |el| {
                                        el.child(Icon::new(IconName::Check).xsmall())
                                    }),
                            )
                    })),
            )
            .with_priority(2)
        });

        div()
            .relative()
            .h_flex()
            .items_center()
            .gap_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(active_icon)
            .child(
                Button::new("home-agent-selector-btn")
                    .ghost()
                    .xsmall()
                    .label(format!("{active_label} ▾"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.home_agent_picker_open = !this.home_agent_picker_open;
                        this.home_project_picker_open = false;
                        this.home_branch_picker_open = false;
                        this.agent_panel.model_picker_open = false;
                        this.agent_panel.mode_picker_open = false;
                        cx.notify();
                    })),
            )
            .children(popover)
    }

    fn render_home_project_selector(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let project_label: SharedString = self
            .home_selected_project
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(
                || "No Project".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            )
            .into();

        let popover = self.render_home_project_popover(cx);

        div()
            .relative()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("home-project-selector-btn")
                    .ghost()
                    .xsmall()
                    .icon(IconName::FolderOpen)
                    .label(format!("{project_label} ▾"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.home_project_picker_open = !this.home_project_picker_open;
                        this.home_agent_picker_open = false;
                        this.home_branch_picker_open = false;
                        this.agent_panel.model_picker_open = false;
                        this.agent_panel.mode_picker_open = false;
                        cx.notify();
                    })),
            )
            .children(popover)
    }

    fn render_home_project_popover(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let recents = self.config.general.recent_workspaces.clone();
        let active_proj = self.home_selected_project.clone();

        self.home_project_picker_open.then(|| {
            deferred(
                div()
                    .id("home-project-picker-popover")
                    .absolute()
                    .bottom_full()
                    .left_0()
                    .mb_1()
                    .w(px(280.0))
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .p_1p5()
                    .shadow_lg()
                    .v_flex()
                    .gap_0p5()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(recents.into_iter().enumerate().map(|(ix, path)| {
                        let is_sel = active_proj.as_ref() == Some(&path);
                        let name = path.file_name().map_or_else(
                            || path.to_string_lossy().into_owned(),
                            |n| n.to_string_lossy().into_owned(),
                        );
                        ListItem::new(("home-proj-opt", ix))
                            .rounded(cx.theme().radius)
                            .selected(is_sel)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_home_project(Some(path.clone()), cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(Icon::new(IconName::FolderOpen).xsmall())
                                            .child(name),
                                    )
                                    .when(is_sel, |el| {
                                        el.child(Icon::new(IconName::Check).xsmall())
                                    }),
                            )
                    }))
                    .child(div().my_0p5().h(px(1.0)).bg(cx.theme().border))
                    .child(
                        render_project_action_row(
                            "home-proj-new",
                            IconName::Plus,
                            self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE)),
                            false,
                        )
                        .on_click(cx.listener(|this, ev, win, cx| {
                            this.home_project_picker_open = false;
                            this.open_new_project_modal(ev, win, cx);
                        })),
                    )
                    .child(
                        render_project_action_row(
                            "home-proj-open-folder",
                            IconName::FolderOpen,
                            self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER)),
                            false,
                        )
                        .on_click(cx.listener(|this, ev, win, cx| {
                            this.home_project_picker_open = false;
                            this.prompt_open_folder(ev, win, cx);
                        })),
                    )
                    .child(
                        render_project_action_row(
                            "home-proj-none",
                            IconName::Close,
                            "No Project",
                            active_proj.is_none(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.select_home_project(None, cx);
                        })),
                    ),
            )
            .with_priority(2)
        })
    }

    fn render_home_branch_selector(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let project_name: SharedString = self
            .home_selected_project
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(
                || "No Project".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            )
            .into();
        let has_branches =
            self.home_selected_project.is_some() && !self.home_project_branches.is_empty();
        let current_branch: String = if has_branches {
            self.home_project_branches
                .iter()
                .find(|b| b.is_current)
                .map_or_else(|| "main".to_owned(), |b| b.name.clone())
        } else {
            "No branch".to_owned()
        };
        let popover = self.render_home_branch_popover(has_branches, project_name, cx);

        div()
            .relative()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("home-branch-selector-btn")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::GitBranch)
                    .label(if has_branches {
                        format!("{current_branch} ▾")
                    } else {
                        current_branch
                    })
                    .disabled(!has_branches)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.home_branch_picker_open = !this.home_branch_picker_open;
                        this.home_agent_picker_open = false;
                        this.home_project_picker_open = false;
                        this.agent_panel.model_picker_open = false;
                        this.agent_panel.mode_picker_open = false;
                        cx.notify();
                    })),
            )
            .children(popover)
    }

    fn render_home_branch_popover(
        &self,
        has_branches: bool,
        project_name: SharedString,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        (self.home_branch_picker_open && has_branches).then(|| {
            let branches = self.home_project_branches.clone();
            deferred(
                div()
                    .id("home-branch-picker-popover")
                    .absolute()
                    .bottom_full()
                    .left_0()
                    .mb_1()
                    .w(px(250.0))
                    .max_h(px(240.0))
                    .overflow_y_scrollbar()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .p_1p5()
                    .shadow_lg()
                    .v_flex()
                    .gap_0p5()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(Icon::new(IconName::FolderOpen).xsmall())
                            .child(project_name),
                    )
                    .children(branches.into_iter().enumerate().map(|(ix, branch)| {
                        let bname = branch.name.clone();
                        ListItem::new(("home-branch-opt", ix))
                            .rounded(cx.theme().radius)
                            .selected(branch.is_current)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.checkout_home_project_branch(&bname, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(Icon::new(LucideIcon::GitBranch).xsmall())
                                            .child(branch.name),
                                    )
                                    .when(branch.is_current, |el| {
                                        el.child(Icon::new(IconName::Check).xsmall())
                                    }),
                            )
                    })),
            )
            .with_priority(2)
        })
    }
}

fn render_project_action_row(
    id: &'static str,
    icon: IconName,
    label: impl Into<SharedString>,
    selected: bool,
) -> ListItem {
    ListItem::new(id)
        .rounded(px(6.0))
        .selected(selected)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(Icon::new(icon).xsmall())
                .child(label.into()),
        )
}

fn render_agent_kind_icon(kind: &ThreadKind, size_px: f32, cx: &App) -> AnyElement {
    match kind {
        ThreadKind::AcpAgent { id, .. } => acp_agent_icon_element(id, size_px, cx),
        ThreadKind::FolioAgent => Icon::new(LucideIcon::Bot)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
        ThreadKind::ExternalAgent { .. } | ThreadKind::Terminal => Icon::new(LucideIcon::Terminal)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
    }
}
