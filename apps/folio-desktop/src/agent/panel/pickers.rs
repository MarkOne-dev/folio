//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::rc::Rc;

use crate::icons::FolioIcon;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_extensions::infrastructure::acp_registry::{
    AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpQuotaSnapshot, AcpTierInfo,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, Context, ElementId,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::menus::{render_acp_thinking_effort_submenu, render_acp_usage_submenu};
use super::types::{AgentArgCb, AgentConfigOptionCb, AgentModelSelectCb, AgentClickCb};

#[expect(clippy::too_many_lines)]
pub(super) fn render_acp_mode_picker_popover<V: 'static>(
    modes: &[AcpModeInfo],
    current_mode_id: Option<&str>,
    config_options: &[AcpConfigOption],
    on_select_mode: &Rc<AgentArgCb<String>>,
    on_set_config_option: &Rc<AgentConfigOptionCb>,
    cx: &Context<V>,
) -> impl IntoElement {
    struct ModeEntry {
        id: String,
        name: String,
        desc: Option<String>,
        active: bool,
        cfg_id: Option<String>,
    }

    let mode_cfg = config_options
        .iter()
        .find(|o| o.id == "mode" || o.category.as_deref() == Some("mode"));

    let entries: Vec<ModeEntry> = if let Some(opt) = mode_cfg {
        opt.options
            .iter()
            .map(|v| ModeEntry {
                id: v.value.clone(),
                name: v.name.clone(),
                desc: None,
                active: opt.current_value == v.value,
                cfg_id: Some(opt.id.clone()),
            })
            .collect()
    } else {
        modes
            .iter()
            .map(|m| ModeEntry {
                id: m.id.clone(),
                name: m.name.clone(),
                desc: m.description.clone(),
                active: current_mode_id == Some(m.id.as_str()),
                cfg_id: None,
            })
            .collect()
    };

    let mut box_el = div()
        .id("agent-acp-mode-picker-popover")
        .w(px(260.0))
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md()
        .child(
            div()
                .px_2()
                .py_1()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child("Mode"),
        );

    for (idx, entry) in entries.into_iter().enumerate() {
        let icon = if entry.id.eq_ignore_ascii_case("plan") {
            LucideIcon::ListTodo
        } else if entry.id.eq_ignore_ascii_case("auto") || entry.id.eq_ignore_ascii_case("code") {
            LucideIcon::Sparkles
        } else {
            LucideIcon::Terminal
        };
        let mut row = div()
            .id(ElementId::Name(format!("agent-acp-mode-item-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded(cx.theme().radius)
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(if entry.active {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_flex()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().popover_foreground)
                            .child(entry.name),
                    )
                    .children(entry.desc.filter(|d| !d.trim().is_empty()).map(|d| {
                        div()
                            .text_size(px(11.0))
                            .text_color(cx.theme().muted_foreground)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .child(d)
                    })),
            )
            .children(entry.active.then(|| {
                div()
                    .flex_shrink_0()
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(IconName::Check).xsmall())
            }));
        if entry.active {
            row = row.bg(cx.theme().secondary);
        }
        row = if let Some(cid) = entry.cfg_id {
            let cb = Rc::clone(on_set_config_option);
            let val = entry.id;
            row.on_click(move |_, win, app| cb(cid.clone(), val.clone(), win, app))
        } else {
            let cb = Rc::clone(on_select_mode);
            let val = entry.id;
            row.on_click(move |_, win, app| cb(val.clone(), win, app))
        };
        box_el = box_el.child(row);
    }

    box_el
}

pub(super) fn render_model_picker_popover<V: 'static>(
    active_provider: AgentProviderKind,
    active_model: &str,
    configured_providers: &[AgentProviderKind],
    discovered_models: &[String],
    on_select: &Rc<AgentModelSelectCb>,
    on_open_settings: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> impl IntoElement {
    let mut pop = div()
        .id("agent-model-picker-popover")
        .w_full()
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_1()
        .p_2()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg();

    if configured_providers.is_empty() {
        let cb = Rc::clone(on_open_settings);
        return pop
            .child(
                div()
                    .px_1p5()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No LLM API keys configured yet."),
            )
            .child(
                Button::new("agent-picker-open-settings")
                    .primary()
                    .xsmall()
                    .label("Configure in Settings → Agent")
                    .on_click(move |ev, win, app| cb(ev, win, app)),
            );
    }

    for (p_idx, provider) in configured_providers.iter().enumerate() {
        let is_active_provider = *provider == active_provider;
        pop = pop.child(
            div()
                .px_1p5()
                .pt_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if is_active_provider {
                    cx.theme().primary
                } else {
                    cx.theme().muted_foreground
                })
                .child(provider.display_name()),
        );

        let models: Vec<String> = if is_active_provider && !discovered_models.is_empty() {
            discovered_models.iter().take(6).cloned().collect()
        } else {
            provider
                .preset_models()
                .iter()
                .map(|m| (*m).to_owned())
                .collect()
        };

        for (m_idx, model_name) in models.into_iter().enumerate() {
            let selected = is_active_provider
                && (active_model == model_name
                    || (active_model.trim().is_empty() && model_name == provider.default_model()));
            let cb = Rc::clone(on_select);
            let prov = *provider;
            let m_owned = model_name.clone();
            pop = pop.child(
                div()
                    .id(ElementId::Name(
                        format!("agent-pick-model-{p_idx}-{m_idx}").into(),
                    ))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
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
                    .on_click(move |_, win, app| cb(prov, m_owned.clone(), win, app))
                    .child(model_name)
                    .children(selected.then(|| {
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().primary)
                    })),
            );
        }
    }

    pop
}

pub(super) fn model_provider_icon(model_name: &str, cx: &App) -> AnyElement {
    let lower = model_name.to_ascii_lowercase();
    if lower.contains("gemini") {
        gpui_kit::svg()
            .path(FolioIcon::Gemini.asset_path())
            .size(px(14.0))
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("claude") {
        gpui_kit::svg()
            .path(FolioIcon::Claude.asset_path())
            .size(px(14.0))
            .flex_shrink_0()
            .into_any_element()
    } else if lower.contains("gpt") || lower.contains("openai") || lower.starts_with("o3") {
        Icon::new(FolioIcon::OpenAi)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    } else if lower.contains("antigravity") {
        Icon::new(FolioIcon::Antigravity)
            .xsmall()
            .text_color(cx.theme().primary)
            .into_any_element()
    } else if lower.contains("orchestrator") {
        div().w(px(14.0)).into_any_element()
    } else {
        Icon::new(LucideIcon::Bot)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    }
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn render_acp_model_picker_popover<V: 'static>(
    models: &[AcpModelInfo],
    current_model_id: Option<&str>,
    config_options: &[AcpConfigOption],
    acp_agent_name: Option<&str>,
    acp_tier: Option<&AcpTierInfo>,
    token_usage: (u64, u64),
    acp_quota: Option<&AcpQuotaSnapshot>,
    acp_quota_loading: bool,
    hovered_model_id: Option<&str>,
    hovered_usage: bool,
    on_select: &Rc<AgentArgCb<String>>,
    on_set_config: &Rc<AgentConfigOptionCb>,
    on_hover_model: &Rc<AgentArgCb<Option<String>>>,
    on_hover_usage: &Rc<AgentArgCb<bool>>,
    on_open_url: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let model_opt = config_options
        .iter()
        .find(|o| o.id == "model" || o.category.as_deref() == Some("model"));
    let thought_opt = config_options.iter().find(|o| {
        o.id == "thought_level"
            || o.id == "reasoning_effort"
            || matches!(
                o.category.as_deref(),
                Some("thought_level" | "reasoning_effort")
            )
    });
    let active_thought_label = thought_opt.and_then(|t| {
        t.options
            .iter()
            .find(|o| o.value == t.current_value)
            .map(|o| o.name.as_str())
    });

    let mut pop = div()
        .id("agent-acp-model-picker-popover")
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
                .px_2()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Model"),
        );

    let mut model_rows = div()
        .id("agent-acp-model-rows")
        .w_full()
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5();

    if let Some(m_opt) = model_opt {
        for (idx, opt) in m_opt.options.iter().enumerate() {
            let selected = m_opt.current_value == opt.value;
            let is_hovered = !hovered_usage && hovered_model_id == Some(opt.value.as_str());
            let set_cb = Rc::clone(on_set_config);
            let hover_cb = Rc::clone(on_hover_model);
            let cfg_id = m_opt.id.clone();
            let val = opt.value.clone();
            let hover_val = opt.value.clone();

            model_rows = model_rows.child(
                div()
                    .id(ElementId::Name(format!("agent-acp-cfg-model-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .bg(if is_hovered {
                        cx.theme().list_hover
                    } else if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().popover
                    })
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_hover(move |hovered, win, app| {
                        if *hovered {
                            hover_cb(Some(hover_val.clone()), win, app);
                        }
                    })
                    .on_click(move |_, win, app| set_cb(cfg_id.clone(), val.clone(), win, app))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(model_provider_icon(&opt.name, cx))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(if selected {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(opt.name.clone()),
                            )
                            .children(active_thought_label.map(|t_lbl| {
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(t_lbl.to_owned())
                            })),
                    )
                    .child(if thought_opt.is_some() {
                        Icon::new(IconName::ChevronRight)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground)
                            .into_any_element()
                    } else if selected {
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().primary)
                            .into_any_element()
                    } else {
                        div().w(px(12.0)).into_any_element()
                    }),
            );
        }
    } else {
        for (idx, model) in models.iter().enumerate() {
            let selected = current_model_id == Some(model.model_id.as_str());
            let cb = Rc::clone(on_select);
            let id_owned = model.model_id.clone();
            model_rows = model_rows.child(
                div()
                    .id(ElementId::Name(
                        format!("agent-acp-pick-model-{idx}").into(),
                    ))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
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
                    .on_click(move |_, win, app| cb(id_owned.clone(), win, app))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .child(model_provider_icon(&model.name, cx))
                            .child(div().truncate().child(model.name.clone())),
                    )
                    .children(selected.then(|| {
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().primary)
                    })),
            );
        }
    }

    pop = pop
        .child(model_rows)
        .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child({
            let hover_u_cb = Rc::clone(on_hover_usage);
            div()
                .id("agent-acp-view-usage-row")
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .bg(if hovered_usage {
                    cx.theme().list_hover
                } else {
                    cx.theme().popover
                })
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_hover(move |hovered, win, app| {
                    if *hovered {
                        hover_u_cb(true, win, app);
                    }
                })
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(LucideIcon::Activity)
                                .xsmall()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child("View Usage"),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
        })
        .child(if let Some(tier) = acp_tier {
            let upgrade_btn = tier.upgrade_uri.as_ref().map(|uri| {
                let cb = Rc::clone(on_open_url);
                let url = uri.clone();
                Button::new("agent-acp-upgrade-tier")
                    .outline()
                    .xsmall()
                    .label("Upgrade")
                    .on_click(move |_, win, app| cb(url.clone(), win, app))
            });
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .pt_1()
                .pb_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().popover_foreground)
                        .truncate()
                        .child(tier.name.clone()),
                )
                .children(upgrade_btn)
                .into_any_element()
        } else {
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .pt_1()
                .pb_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(acp_agent_name.unwrap_or("ACP Agent").to_owned())
                .child("ACP")
                .into_any_element()
        });

    let (submenu, submenu_top, submenu_width): (Option<AnyElement>, Option<f32>, f32) =
        if hovered_usage {
            (
                Some(render_acp_usage_submenu(
                    token_usage,
                    acp_quota,
                    acp_quota_loading,
                    cx,
                )),
                None,
                290.0,
            )
        } else if let (Some(h_model_id), Some(t_opt)) = (hovered_model_id, thought_opt) {
            let row_idx = model_opt
                .and_then(|m| m.options.iter().position(|o| o.value == h_model_id))
                .unwrap_or(0);
            #[expect(clippy::cast_precision_loss)]
            let top_px = 30.0 + (row_idx as f32) * 28.0;
            (
                Some(render_acp_thinking_effort_submenu(
                    h_model_id,
                    model_opt,
                    t_opt,
                    on_set_config,
                    cx,
                )),
                Some(top_px),
                210.0,
            )
        } else {
            (None, None, 210.0)
        };

    div()
        .id("agent-acp-model-picker-wrapper")
        .relative()
        .w_full()
        .child(pop)
        .children(submenu.map(|sub| {
            let mut slot = div()
                .absolute()
                .right_full()
                .mr_1p5()
                .w(px(submenu_width))
                .occlude()
                .child(sub);
            if let Some(top_px) = submenu_top {
                slot = slot.top(px(top_px));
            } else {
                slot = slot.bottom(px(26.0));
            }
            slot
        }))
}

