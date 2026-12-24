use std::rc::Rc;

use super::super::*;
use crate::agent::panel::{AgentPanelLabels, render_composer_and_meter};
use crate::icons::{FolioIcon, acp_agent_icon_element};
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_settings::i18n::locales::keys;
use gpui_kit::component::Icon;
use gpui_kit::component::list::ListItem;
use gpui_kit::gpui::{AnyElement, ElementId};

impl FolioShell {
    pub(super) fn render_home_compose(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hero_title = self.t(&LocalizedMessage::new(keys::HOME_HERO_TITLE));
        let hero_subtitle = self.t(&LocalizedMessage::new(keys::HOME_HERO_SUBTITLE));
        let typst_note = self.t(&LocalizedMessage::new(keys::HOME_TYPST_INCLUDED));

        div()
            .w_full()
            .max_w(px(660.0))
            .v_flex()
            .items_center()
            .gap_5()
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_1p5()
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
            )
            .child(self.render_home_agent_and_composer(cx))
            .child(self.render_home_quick_actions(cx))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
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
            )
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

        let agent_selector = self.render_home_agent_selector(&active_kind, cx);

        div()
            .w_full()
            .relative()
            .v_flex()
            .gap_1p5()
            .child(agent_selector)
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
        let floating_menu = self.render_home_agent_floating_menu(active_kind, cx);

        div()
            .id("home-agent-selector-wrap")
            .relative()
            .px_3()
            .h_flex()
            .items_center()
            .justify_between()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered && this.home_agent_picker_open {
                    this.home_agent_picker_open = false;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .id("home-agent-selector-trigger")
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary.opacity(0.6))
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if *hovered && !this.home_agent_picker_open {
                            this.home_agent_picker_open = true;
                            this.agent_panel.model_picker_open = false;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.home_agent_picker_open = !this.home_agent_picker_open;
                        this.agent_panel.model_picker_open = false;
                        cx.notify();
                    }))
                    .child(active_icon)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(active_label),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .children(floating_menu)
    }

    fn render_home_agent_floating_menu(
        &self,
        active_kind: &ThreadKind,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.home_agent_picker_open.then(|| {
            let options = self.collect_available_agent_options();
            div()
                .id("home-agent-picker-floating")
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
                                .when(active, |el| el.child(Icon::new(IconName::Check).xsmall())),
                        )
                }))
        })
    }

    fn render_home_quick_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open_folder_title = self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER));
        let open_folder_desc = self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER_DESC));
        let new_project_title = self.t(&LocalizedMessage::new(keys::HOME_QUICK_NEW_PROJECT));
        let new_project_desc = self.t(&LocalizedMessage::new(keys::HOME_QUICK_NEW_PROJECT_DESC));
        let lang = self.default_document_language();

        div()
            .w_full()
            .px_3()
            .child(
                div()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().muted.opacity(0.35))
                    .overflow_hidden()
                    .v_flex()
                    .children(self.available_style_packs.iter().take(2).map(|preset| {
                        let pid = preset.id.clone();
                        let subtitle =
                            format!("{} · {}", preset.paper.to_uppercase(), preset.margin);
                        render_quick_action_row(
                            SharedString::from(format!("home-preset-{pid}")),
                            IconName::Plus,
                            preset.label.clone(),
                            subtitle,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, win, cx| {
                            this.open_home_style_pack(&pid, lang, win, cx);
                        }))
                    }))
                    .child(
                        render_quick_action_row(
                            "home-quick-new-project",
                            IconName::Settings,
                            new_project_title,
                            new_project_desc,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(Self::open_new_project_modal)),
                    )
                    .child(
                        render_quick_action_row(
                            "home-quick-open-folder",
                            IconName::FolderOpen,
                            open_folder_title,
                            open_folder_desc,
                            false,
                            cx,
                        )
                        .on_click(cx.listener(Self::prompt_open_folder)),
                    ),
            )
    }
}

fn render_agent_kind_icon(kind: &ThreadKind, size_px: f32, cx: &App) -> AnyElement {
    match kind {
        ThreadKind::AcpAgent { id, .. } => acp_agent_icon_element(id, size_px, cx),
        ThreadKind::FolioAgent => gpui_kit::svg()
            .path(FolioIcon::Gemini.asset_path())
            .size(px(size_px))
            .text_color(cx.theme().primary)
            .flex_shrink_0()
            .into_any_element(),
        ThreadKind::ExternalAgent { .. } | ThreadKind::Terminal => Icon::new(IconName::Settings)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
    }
}

fn render_quick_action_row(
    id: impl Into<ElementId>,
    icon: IconName,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    border_bottom: bool,
    cx: &App,
) -> ListItem {
    ListItem::new(id)
        .py_2p5()
        .px_3()
        .when(border_bottom, |el| {
            el.border_b_1().border_color(cx.theme().border)
        })
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .child(Icon::new(icon).small())
                        .child(
                            div()
                                .v_flex()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(cx.theme().foreground)
                                        .child(title.into()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(subtitle.into()),
                                ),
                        ),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .small()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}
