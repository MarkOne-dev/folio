//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::icons::acp_agent_icon_element;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_extensions::infrastructure::acp_registry::{
    AcpConfigOption, AcpPlanEntry, AcpQuotaSnapshot,
    AcpRegistryAgent,
    format_reset_countdown,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, Context, ElementId,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::types::{AgentClickCb, AgentArgCb, AgentConfigOptionCb};

pub(super) fn render_acp_plan_card<V: 'static>(
    entries: &[AcpPlanEntry],
    expanded: bool,
    on_toggle: AgentClickCb,
    cx: &Context<V>,
) -> AnyElement {
    let completed = entries.iter().filter(|e| e.status == "completed").count();
    let total = entries.len();
    let mut card = div()
        .id("agent-acp-plan-card")
        .mx_3()
        .mb_1()
        .p_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .v_flex()
        .gap_1()
        .child(
            div()
                .id("agent-acp-plan-header")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_click(on_toggle)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(Icon::new(LucideIcon::ListTodo).xsmall())
                        .child(format!("Tasks ({completed}/{total})")),
                )
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
                ),
        );

    if expanded {
        let mut list = div()
            .id("agent-acp-plan-list")
            .w_full()
            .max_h(px(140.0))
            .overflow_y_scrollbar()
            .v_flex()
            .gap_0p5();
        for entry in entries {
            let (icon_el, text_color) = match entry.status.as_str() {
                "completed" => (
                    Icon::new(IconName::Check)
                        .xsmall()
                        .text_color(cx.theme().success)
                        .into_any_element(),
                    cx.theme().muted_foreground,
                ),
                "in_progress" => (
                    Icon::new(LucideIcon::Sparkles)
                        .xsmall()
                        .text_color(cx.theme().primary)
                        .into_any_element(),
                    cx.theme().foreground,
                ),
                _ => (
                    div()
                        .w(px(12.0))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("○")
                        .into_any_element(),
                    cx.theme().muted_foreground,
                ),
            };
            list = list.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_start()
                    .gap_1p5()
                    .text_xs()
                    .text_color(text_color)
                    .child(icon_el)
                    .child(div().flex_1().child(entry.content.clone())),
            );
        }
        card = card.child(list);
    }

    card.into_any_element()
}

pub(super) fn render_settings_dropdown_menu<V: 'static>(
    acp_logout_agent_name: Option<&str>,
    supports_fork: bool,
    on_open_settings: &Rc<AgentClickCb>,
    on_fork_acp: &Rc<AgentClickCb>,
    on_logout_acp: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> AnyElement {
    let cb_settings = Rc::clone(on_open_settings);
    let mut menu = div()
        .id("agent-settings-dropdown-menu")
        .absolute()
        .top(px(40.0))
        .right_2()
        .min_w(px(200.0))
        .max_w(px(320.0))
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .occlude()
        .child(
            div()
                .id("agent-settings-open-item")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |ev, win, app| cb_settings(ev, win, app))
                .child(Icon::new(IconName::Settings).xsmall())
                .child("Agent settings"),
        );

    if supports_fork {
        let cb_fork = Rc::clone(on_fork_acp);
        menu = menu.child(
            div()
                .id("agent-settings-fork-item")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |ev, win, app| cb_fork(ev, win, app))
                .child(Icon::new(LucideIcon::Copy).xsmall())
                .child("Fork session"),
        );
    }

    if let Some(agent_name) = acp_logout_agent_name {
        let cb_logout = Rc::clone(on_logout_acp);
        menu = menu
            .child(div().w_full().h(px(1.0)).my_0p5().bg(cx.theme().border))
            .child(
                div()
                    .id("agent-settings-logout-item")
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |ev, win, app| cb_logout(ev, win, app))
                    .child(Icon::new(LucideIcon::LogOut).xsmall())
                    .child(format!("Log out ({agent_name})")),
            );
    }

    menu.into_any_element()
}

#[expect(clippy::too_many_lines)]
pub(super) fn render_new_thread_menu<V: 'static>(
    acp_registry: &[AcpRegistryAgent],
    installed_acp_ids: &BTreeSet<String>,
    on_start: &Rc<AgentArgCb<ThreadKind>>,
    on_open_settings: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> AnyElement {
    let cb_folio = Rc::clone(on_start);
    let cb_term = Rc::clone(on_start);
    let cb_settings = Rc::clone(on_open_settings);

    let mut menu = div()
        .id("agent-new-thread-menu")
        .absolute()
        .top(px(40.0))
        .right(px(8.0))
        .min_w(px(220.0))
        .max_w(px(340.0))
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .id("agent-new:folio")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb_folio(ThreadKind::FolioAgent, win, app))
                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                .child("Folio Agent"),
        )
        .child(
            div()
                .id("agent-new:terminal")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb_term(ThreadKind::Terminal, win, app))
                .child(Icon::new(LucideIcon::Terminal).xsmall())
                .child("Terminal"),
        )
        .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child(
            div()
                .px_2()
                .py_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("External Agents"),
        );

    let installed_acp: Vec<&AcpRegistryAgent> = acp_registry
        .iter()
        .filter(|a| installed_acp_ids.contains(&a.id))
        .collect();

    if installed_acp.is_empty() {
        menu = menu.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No ACP agents installed"),
        );
    } else {
        for (idx, agent) in installed_acp.into_iter().enumerate() {
            let cb = Rc::clone(on_start);
            let kind = ThreadKind::AcpAgent {
                id: agent.id.clone(),
                name: agent.name.clone(),
            };
            menu = menu.child(
                div()
                    .id(ElementId::Name(format!("agent-acp-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary))
                    .on_click(move |_, win, app| cb(kind.clone(), win, app))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(acp_agent_icon_element(&agent.id, 14.0, cx))
                            .child(agent.name.clone()),
                    )
                    .child(div().text_xs().text_color(cx.theme().primary).child("ACP")),
            );
        }
    }

    menu.child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child(
            div()
                .id("agent-add-more")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |ev, win, app| cb_settings(ev, win, app))
                .child(Icon::new(IconName::Plus).xsmall())
                .child("ACP Registry…"),
        )
        .into_any_element()
}

/// Renders the standalone multi-workspace Threads Sidebar panel placed beside the Agent Panel.
pub(super) fn render_acp_thinking_effort_submenu<V: 'static>(
    hovered_model_id: &str,
    model_opt: Option<&AcpConfigOption>,
    thought_opt: &AcpConfigOption,
    on_set_config: &Rc<AgentConfigOptionCb>,
    cx: &Context<V>,
) -> AnyElement {
    let active_model_matches = model_opt.is_some_and(|m| m.current_value == hovered_model_id);
    let mut card = div()
        .id("agent-acp-thinking-submenu")
        .w_full()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Thinking effort")
                .child(Icon::new(LucideIcon::Info).xsmall()),
        );

    for (idx, opt) in thought_opt.options.iter().enumerate() {
        let selected = active_model_matches && thought_opt.current_value == opt.value;
        let cb = Rc::clone(on_set_config);
        let thought_cfg_id = thought_opt.id.clone();
        let thought_val = opt.value.clone();
        let model_switch = model_opt.and_then(|m| {
            (m.current_value != hovered_model_id)
                .then(|| (m.id.clone(), hovered_model_id.to_owned()))
        });
        card = card.child(
            div()
                .id(ElementId::Name(format!("agent-acp-thought-{idx}").into()))
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .bg(if selected {
                    cx.theme().secondary
                } else {
                    cx.theme().popover
                })
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |_, win, app| {
                    if let Some((m_cfg_id, m_val)) = &model_switch {
                        cb(m_cfg_id.clone(), m_val.clone(), win, app);
                    }
                    cb(thought_cfg_id.clone(), thought_val.clone(), win, app);
                })
                .child(opt.name.clone())
                .children(selected.then(|| {
                    Icon::new(IconName::Check)
                        .xsmall()
                        .text_color(cx.theme().primary)
                })),
        );
    }

    card.into_any_element()
}

#[expect(clippy::too_many_lines)]
pub(super) fn render_acp_usage_submenu<V: 'static>(
    (input_tokens, output_tokens): (u64, u64),
    acp_quota: Option<&AcpQuotaSnapshot>,
    acp_quota_loading: bool,
    cx: &Context<V>,
) -> AnyElement {
    let total_tokens = input_tokens.saturating_add(output_tokens);
    let mut card = div()
        .id("agent-acp-usage-submenu")
        .w_full()
        .v_flex()
        .gap_2()
        .p_2p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Usage"),
        );

    if let Some(quota) = acp_quota.filter(|q| !q.groups.is_empty()) {
        for group in &quota.groups {
            let mut g_col = div().v_flex().gap_1p5().child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().popover_foreground)
                    .child(group.name.clone()),
            );
            for bucket in &group.buckets {
                let pct_f = (bucket.remaining_fraction * 100.0).clamp(0.0, 100.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss
                )]
                let (pct, fill_w) = {
                    let p = pct_f.round() as u32;
                    (p, (p as f32 / 100.0) * 32.0)
                };
                let window_label = match bucket.window.as_str() {
                    "weekly" => "Weekly limit",
                    "5h" => "5h limit",
                    _ => bucket.name.as_str(),
                };
                let reset_line = bucket
                    .reset_time
                    .as_deref()
                    .and_then(format_reset_countdown)
                    .map(|rel| format!("Resets in {rel}"));
                g_col = g_col.child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .v_flex()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(window_label.to_owned()),
                                )
                                .children(reset_line.map(|line| {
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(line)
                                })),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("{pct}% left")),
                                )
                                .child(
                                    div()
                                        .w(px(32.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(cx.theme().secondary)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .w(px(fill_w))
                                                .h_full()
                                                .rounded_full()
                                                .bg(cx.theme().success),
                                        ),
                                ),
                        ),
                );
            }
            card = card.child(g_col);
        }
    } else if acp_quota_loading {
        card = card.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Loading account usage..."),
        );
    } else {
        card = card.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Account quota limits are not exposed by this agent."),
        );
    }

    if total_tokens > 0 {
        card = card
            .child(div().w_full().h(px(1.0)).bg(cx.theme().border))
            .child(
                div()
                    .h_flex()
                    .justify_between()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Session tokens")
                    .child(format!("{total_tokens}")),
            );
    }

    card.into_any_element()
}
