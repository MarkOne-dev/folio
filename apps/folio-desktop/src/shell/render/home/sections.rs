use super::super::*;
use crate::shell::HomeSection;
use folio_settings::i18n::locales::keys;
use gpui_kit::component::Icon;
use gpui_kit::component::list::ListItem;
use gpui_kit::gpui::ClickEvent;

impl FolioShell {
    pub(super) fn render_home_projects(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::HOME_NAV_PROJECTS));
        let empty = self.t(&LocalizedMessage::new(keys::HOME_PROJECTS_EMPTY));
        let open_label = self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER));
        let new_label = self.t(&LocalizedMessage::new(keys::HOME_QUICK_NEW_PROJECT));
        let recents = self.config.general.recent_workspaces.clone();

        let actions = div()
            .h_flex()
            .gap_2()
            .child(
                Button::new("home-projects-open")
                    .outline()
                    .small()
                    .icon(IconName::FolderOpen)
                    .label(open_label)
                    .on_click(cx.listener(Self::prompt_open_folder)),
            )
            .child(
                Button::new("home-projects-new")
                    .primary()
                    .small()
                    .icon(IconName::Plus)
                    .label(new_label)
                    .on_click(cx.listener(Self::open_new_project_modal)),
            );

        let list = div()
            .w_full()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .v_flex()
            .when(recents.is_empty(), |el| {
                el.child(
                    div()
                        .p_6()
                        .text_sm()
                        .text_center()
                        .text_color(cx.theme().muted_foreground)
                        .child(empty),
                )
            })
            .children(recents.into_iter().enumerate().map(|(ix, path)| {
                let name = path.file_name().map_or_else(
                    || path.to_string_lossy().into_owned(),
                    |n| n.to_string_lossy().into_owned(),
                );
                let full = path.display().to_string();
                ListItem::new(("home-recent-project", ix))
                    .py_2p5()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_home_project(Some(path.clone()), cx);
                        this.home_section = HomeSection::Compose;
                        cx.notify();
                    }))
                    .child(render_section_row(name, full, false, cx))
            }));

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .gap_4()
            .child(render_section_header(title, actions, cx))
            .child(list)
    }

    pub(super) fn render_home_styles(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::HOME_NAV_STYLES));
        let lang = self.default_document_language();

        let action = Button::new("home-styles-settings")
            .outline()
            .small()
            .label(self.t(&LocalizedMessage::new(keys::HOME_NAV_SETTINGS)))
            .on_click(cx.listener(|this, _, win, cx| {
                this.settings_category = SettingsCategory::Appearance;
                this.toggle_settings(&ClickEvent::default(), win, cx);
            }));

        let list = div()
            .w_full()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .v_flex()
            .children(self.available_style_packs.iter().map(|preset| {
                let pid = preset.id.clone();
                let subtitle = format!("{} · {}", preset.paper.to_uppercase(), preset.margin);
                ListItem::new(SharedString::from(format!("home-style-{pid}")))
                    .py_2p5()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .on_click(cx.listener(move |this, _, win, cx| {
                        this.open_home_style_pack(&pid, lang, win, cx);
                    }))
                    .child(render_section_row(preset.label.clone(), subtitle, false, cx))
            }));

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .gap_4()
            .child(render_section_header(title, action, cx))
            .child(list)
    }

    pub(super) fn render_home_agents(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::HOME_NAV_AGENTS));
        let options = self.collect_available_agent_options();
        let active_kind = self
            .agent_panel
            .current_thread()
            .map(|t| t.kind.clone());

        let action = Button::new("home-agents-settings")
            .outline()
            .small()
            .icon(IconName::Settings)
            .label(self.t(&LocalizedMessage::new(keys::HOME_NAV_SETTINGS)))
            .on_click(cx.listener(|this, _, win, cx| {
                this.settings_category = SettingsCategory::Agent;
                this.toggle_settings(&ClickEvent::default(), win, cx);
            }));

        let list = div()
            .w_full()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .v_flex()
            .children(options.into_iter().enumerate().map(|(ix, opt)| {
                let active = active_kind.as_ref() == Some(&opt.kind);
                let kind = opt.kind;
                ListItem::new(("home-agent-row", ix))
                    .py_2p5()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .selected(active)
                    .on_click(cx.listener(move |this, _, win, cx| {
                        this.start_new_agent_thread_kind(&kind, win, cx);
                        this.home_section = HomeSection::Compose;
                        cx.notify();
                    }))
                    .child(render_section_row(opt.label, opt.badge.to_owned(), active, cx))
            }));

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .gap_4()
            .child(render_section_header(title, action, cx))
            .child(list)
    }
}

fn render_section_header(
    title: SharedString,
    right: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    div()
        .h_flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground)
                .child(title),
        )
        .child(right)
}

fn render_section_row(
    title: String,
    subtitle: String,
    checked: bool,
    cx: &App,
) -> impl IntoElement {
    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .v_flex()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(Icon::new(if checked { IconName::Check } else { IconName::ChevronRight }).small())
}
