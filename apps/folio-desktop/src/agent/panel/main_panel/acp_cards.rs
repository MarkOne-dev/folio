use std::rc::Rc;

use folio_extensions::infrastructure::acp_registry::AcpAuthMethod;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::shimmer::ShimmerText;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, IntoElement, ParentElement as _, Styled as _, div,
};

use super::super::types::{AgentArgCb, AgentClickCb};

pub(super) fn render_acp_connecting_card(
    title: &str,
    cancel_cb: Rc<AgentClickCb>,
    app: &App,
) -> AnyElement {
                                        div()
                        .w_full()
                        .p_3()
                        .rounded(app.theme().radius)
                        .border_1()
                        .border_color(app.theme().border)
                        .bg(app.theme().background)
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            ShimmerText::new(format!("Connecting to {title}…"))
                                .id("acp-connecting-shimmer")
                                .text_xs(),
                        )
                        .child(
                            Button::new("acp-connect-cancel")
                                .outline()
                                .xsmall()
                                .label("Cancel")
                                .on_click(move |ev, win, app| cancel_cb(ev, win, app)),
                        )
                        .into_any_element()
}

pub(super) fn render_acp_auth_prompt_card(
    agent_name: &str,
    methods: &[AcpAuthMethod],
    login_term: Rc<AgentClickCb>,
    auth_acp: &Rc<AgentArgCb<String>>,
    app: &App,
) -> AnyElement {
                    let mut buttons_row = div().w_full().h_flex().flex_wrap().gap_1p5();
                    let term_cb = login_term;
                    buttons_row = buttons_row.child(
                        Button::new("acp-auth-terminal")
                            .outline()
                            .xsmall()
                            .label("Log in from the terminal")
                            .on_click(move |ev, win, app| term_cb(ev, win, app)),
                    );
                    for (idx, method) in methods.iter().enumerate() {
                        let cb = Rc::clone(auth_acp);
                        let method_id = method.id.clone();
                        let is_primary = idx == 0;
                        buttons_row = buttons_row.child(
                            if is_primary {
                                Button::new(ElementId::Name(format!("acp-auth-opt-{idx}").into()))
                                    .primary()
                            } else {
                                Button::new(ElementId::Name(format!("acp-auth-opt-{idx}").into()))
                                    .outline()
                            }
                            .xsmall()
                            .label(method.name.clone())
                            .on_click(move |_, win, app| cb(method_id.clone(), win, app)),
                        );
                    }
                    let descriptions: Vec<String> = methods
                        .iter()
                        .filter_map(|m| m.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
                        .map(str::to_owned)
                        .collect();
                    let mut card = div()
                        .w_full()
                        .v_flex()
                        .gap_2()
                        .p_3()
                        .rounded(app.theme().radius_lg)
                        .border_1()
                        .border_color(app.theme().border)
                        .bg(app.theme().background)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(app.theme().foreground)
                                .child(Icon::new(LucideIcon::Info).xsmall())
                                .child(format!("Authenticate to {agent_name}")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(app.theme().muted_foreground)
                                .child("Choose one of the following authentication options:"),
                        );
                    for desc in descriptions {
                        card = card.child(
                            div()
                                .text_xs()
                                .text_color(app.theme().muted_foreground)
                                .child(desc),
                        );
                    }
                    card.child(buttons_row).into_any_element()
}

pub(super) fn render_acp_trust_prompt_card(
    agent_name: &str,
    workspace_path: &str,
    trust_acp: Rc<AgentClickCb>,
    cancel_acp: &Rc<AgentClickCb>,
    app: &App,
) -> AnyElement {
                    let trust_cb = trust_acp;
                    let retry_cb = Rc::clone(cancel_acp);
                    div()
                        .w_full()
                        .v_flex()
                        .gap_2()
                        .p_3()
                        .rounded(app.theme().radius_lg)
                        .border_1()
                        .border_color(app.theme().border)
                        .bg(app.theme().background)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(app.theme().foreground)
                                .child(Icon::new(LucideIcon::ShieldAlert).xsmall())
                                .child(format!("{agent_name} requires workspace trust")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(app.theme().muted_foreground)
                                .child(format!(
                                    "Trust \"{workspace_path}\" in {agent_name} before starting an ACP session."
                                )),
                        )
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .flex_wrap()
                                .gap_1p5()
                                .child(
                                    Button::new("acp-trust-terminal")
                                        .primary()
                                        .xsmall()
                                        .label("Trust in Terminal")
                                        .on_click(move |ev, win, app| trust_cb(ev, win, app)),
                                )
                                .child(
                                    Button::new("acp-trust-retry")
                                        .outline()
                                        .xsmall()
                                        .label("Retry")
                                        .on_click(move |ev, win, app| retry_cb(ev, win, app)),
                                ),
                        )
                        .into_any_element()
}
