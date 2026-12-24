use std::rc::Rc;
use std::time::Duration;

use super::super::*;
use crate::agent::panel::{AgentPanelLabels, render_composer_and_meter};
use crate::icons::acp_agent_icon_element;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::Icon;
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::list::ListItem;
use gpui_kit::gpui::{Anchor, AnyElement, ElementId};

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
        let options = self.collect_available_agent_options();
        let active_kind_owned = active_kind.clone();
        let shell_entity = cx.entity();

        let trigger = div()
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
            );

        div().px_3().h_flex().items_center().child(
            HoverCard::new("home-agent-selector-hover")
                .anchor(Anchor::TopLeft)
                .open_delay(Duration::from_millis(80))
                .close_delay(Duration::from_millis(220))
                .trigger(trigger)
                .content(move |_, _, cx| {
                    let opts = &options;
                    let active_k = &active_kind_owned;
                    let entity = shell_entity.clone();
                    div()
                        .w(px(260.0))
                        .v_flex()
                        .gap_0p5()
                        .children(opts.iter().enumerate().map(|(ix, opt)| {
                            let active = *active_k == opt.kind;
                            let icon = render_agent_kind_icon(&opt.kind, 15.0, cx);
                            let kind = opt.kind.clone();
                            let ent = entity.clone();
                            ListItem::new(("home-agent-opt", ix))
                                .rounded(cx.theme().radius)
                                .selected(active)
                                .on_click(move |_, win, app| {
                                    let k = kind.clone();
                                    ent.update(app, |this, cx| {
                                        this.start_new_agent_thread_kind(&k, win, cx);
                                        this.agent_panel.model_picker_open = false;
                                        cx.notify();
                                    });
                                })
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
                                                .child(opt.label.clone())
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
                        }))
                }),
        )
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
