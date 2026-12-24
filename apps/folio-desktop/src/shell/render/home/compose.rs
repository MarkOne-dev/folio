use std::rc::Rc;

use super::super::*;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_settings::i18n::locales::keys;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::list::ListItem;
use gpui_kit::gpui::{AnyElement, ElementId, Focusable as _};

impl FolioShell {
    pub(super) fn render_home_compose(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hero_title = self.t(&LocalizedMessage::new(keys::HOME_HERO_TITLE));
        let hero_subtitle = self.t(&LocalizedMessage::new(keys::HOME_HERO_SUBTITLE));
        let typst_note = self.t(&LocalizedMessage::new(keys::HOME_TYPST_INCLUDED));

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .items_center()
            .gap_6()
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
            .child(self.render_home_composer_card(window, cx))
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

    fn render_home_composer_card(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let composer_focused = self
            .agent_prompt_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let can_send = !self.agent_prompt_input.read(cx).value().trim().is_empty()
            || !self.agent_panel.attached_files.is_empty();

        let active_thread = self.agent_panel.current_thread();
        let active_kind = active_thread.map_or(ThreadKind::FolioAgent, |t| t.kind.clone());
        let active_agent_label: SharedString = match &active_kind {
            ThreadKind::FolioAgent => "Folio AI".to_owned(),
            ThreadKind::AcpAgent { name, .. } | ThreadKind::ExternalAgent { name, .. } => {
                name.clone()
            }
            ThreadKind::Terminal => "Terminal".to_owned(),
        }
        .into();

        let model_button_label = self.home_model_button_label(&active_kind);
        let attachments = self.render_home_attachments(cx);
        let agent_picker = self.render_home_agent_picker(&active_kind, cx);
        let model_picker = self.render_home_model_picker(&active_kind, &active_agent_label, cx);

        let toolbar = Self::render_home_composer_toolbar(
            &active_agent_label,
            model_button_label,
            can_send,
            cx,
        );

        div()
            .w_full()
            .v_flex()
            .gap_1()
            .child(
                div()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if composer_focused {
                        cx.theme().ring
                    } else {
                        cx.theme().border
                    })
                    .bg(cx.theme().background)
                    .p_3()
                    .v_flex()
                    .gap_2()
                    .shadow_sm()
                    .child(
                        div()
                            .w_full()
                            .min_h(px(64.0))
                            .max_h(px(180.0))
                            .child(Textarea::new(&self.agent_prompt_input).appearance(false)),
                    )
                    .children(attachments)
                    .child(toolbar),
            )
            .children(agent_picker)
            .children(model_picker)
    }

    fn render_home_composer_toolbar(
        active_agent_label: &SharedString,
        model_button_label: Option<SharedString>,
        can_send: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .child(
                Button::new("home-composer-attach")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .tooltip("Attach files")
                    .on_click(cx.listener(|_, _, _, cx| {
                        Self::attach_home_file_dialog(cx);
                    })),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("home-composer-agent")
                            .ghost()
                            .small()
                            .label(active_agent_label.clone())
                            .icon(IconName::ChevronDown)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.home_agent_picker_open = !this.home_agent_picker_open;
                                this.agent_panel.model_picker_open = false;
                                cx.notify();
                            })),
                    )
                    .children(model_button_label.map(|model_label| {
                        Button::new("home-composer-model")
                            .ghost()
                            .small()
                            .label(model_label)
                            .icon(IconName::ChevronDown)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.agent_panel.model_picker_open =
                                    !this.agent_panel.model_picker_open;
                                this.home_agent_picker_open = false;
                                cx.notify();
                            }))
                    }))
                    .child(
                        Button::new("home-composer-send")
                            .primary()
                            .small()
                            .icon(IconName::ArrowUp)
                            .disabled(!can_send)
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.submit_home_prompt(win, cx);
                            })),
                    ),
            )
    }

    fn home_model_button_label(&self, active_kind: &ThreadKind) -> Option<SharedString> {
        let active_thread = self.agent_panel.current_thread();
        match active_kind {
            ThreadKind::AcpAgent { .. } => {
                let connecting = active_thread.is_some_and(|t| t.acp_connecting);
                let current_id = active_thread.and_then(|t| t.acp_current_model.as_deref());
                let label = if connecting {
                    "Connecting…".to_owned()
                } else if let Some(id) = current_id {
                    active_thread
                        .and_then(|t| t.acp_models.iter().find(|m| m.model_id == id))
                        .map_or_else(|| id.to_owned(), |m| m.name.clone())
                } else {
                    "Model".to_owned()
                };
                Some(label.into())
            }
            ThreadKind::FolioAgent => {
                let provider = AgentProviderKind::from_id(&self.config.agent.provider);
                let configured = self.configured_agent_providers();
                let label = if configured.contains(&provider) {
                    if self.config.agent.model.trim().is_empty() {
                        provider.default_model().to_owned()
                    } else {
                        self.config.agent.model.clone()
                    }
                } else {
                    "Configure API key".to_owned()
                };
                Some(label.into())
            }
            ThreadKind::ExternalAgent { .. } | ThreadKind::Terminal => None,
        }
    }

    fn render_home_attachments(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        (!self.agent_panel.attached_files.is_empty()).then(|| {
            div()
                .w_full()
                .h_flex()
                .flex_wrap()
                .gap_1p5()
                .children(
                    self.agent_panel
                        .attached_files
                        .iter()
                        .enumerate()
                        .map(|(ix, path)| {
                            let label = path.file_name().map_or_else(
                                || path.to_string_lossy().into_owned(),
                                |n| n.to_string_lossy().into_owned(),
                            );
                            Button::new(("home-attached-chip", ix))
                                .outline()
                                .xsmall()
                                .label(label)
                                .icon(IconName::Close)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if ix < this.agent_panel.attached_files.len() {
                                        this.agent_panel.attached_files.remove(ix);
                                        cx.notify();
                                    }
                                }))
                        }),
                )
        })
    }

    fn render_home_agent_picker(
        &self,
        active_kind: &ThreadKind,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.home_agent_picker_open.then(|| {
            let options = self.collect_available_agent_options();
            div()
                .id("home-agent-picker-menu")
                .mt_1()
                .w_full()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .p_1()
                .shadow_md()
                .v_flex()
                .gap_0p5()
                .children(options.into_iter().enumerate().map(|(ix, opt)| {
                    let active = *active_kind == opt.kind;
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

    fn render_home_model_picker(
        &self,
        active_kind: &ThreadKind,
        active_agent_label: &SharedString,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.agent_panel.model_picker_open.then(|| {
            let callbacks = Self::build_agent_panel_callbacks(cx);
            if matches!(active_kind, ThreadKind::AcpAgent { .. }) {
                let active_thread = self.agent_panel.current_thread();
                let models = active_thread.map_or(&[][..], |t| t.acp_models.as_slice());
                let current_id = active_thread.and_then(|t| t.acp_current_model.as_deref());
                let cfg_opts = active_thread.map_or(&[][..], |t| t.acp_config_options.as_slice());
                let token_usage =
                    active_thread.map_or((0, 0), |t| (t.input_tokens, t.output_tokens));
                let acp_tier = active_thread.and_then(|t| t.acp_tier.as_ref());
                crate::agent::panel::render_acp_model_picker_popover(
                    models,
                    current_id,
                    cfg_opts,
                    Some(active_agent_label.as_ref()),
                    acp_tier,
                    token_usage,
                    self.agent_panel.acp_quota.as_ref(),
                    self.agent_panel.acp_quota_loading,
                    self.agent_panel.hovered_acp_model_id.as_deref(),
                    self.agent_panel.hovered_usage,
                    &Rc::new(callbacks.select_acp_model),
                    &Rc::new(callbacks.set_acp_config_option),
                    &Rc::new(callbacks.hover_acp_model),
                    &Rc::new(callbacks.hover_usage),
                    &Rc::new(callbacks.open_external_url),
                    cx,
                )
                .into_any_element()
            } else {
                let provider = AgentProviderKind::from_id(&self.config.agent.provider);
                let model = if self.config.agent.model.trim().is_empty() {
                    provider.default_model().to_owned()
                } else {
                    self.config.agent.model.clone()
                };
                let configured = self.configured_agent_providers();
                crate::agent::panel::render_model_picker_popover(
                    provider,
                    &model,
                    &configured,
                    &self.agent_panel.discovered_models,
                    &Rc::new(callbacks.select_provider_model),
                    &Rc::new(callbacks.open_settings),
                    cx,
                )
                .into_any_element()
            }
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
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted.opacity(0.35))
            .overflow_hidden()
            .v_flex()
            .children(self.available_style_packs.iter().take(2).map(|preset| {
                let pid = preset.id.clone();
                let subtitle = format!("{} · {}", preset.paper.to_uppercase(), preset.margin);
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
            )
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
