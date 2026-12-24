//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;

use crate::icons::FolioIcon;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Styled as _, div, px,
};

use super::pickers::{
    render_acp_mode_picker_popover, render_acp_model_picker_popover, render_model_picker_popover,
};
use super::popovers::{render_context_meter, render_mention_popover, render_slash_popover};
use super::types::{
    AgentArgCb, AgentClickCb, AgentConfigOptionCb, AgentKeyDownCb, AgentModelSelectCb,
    AgentPanelLabels, AgentPanelState, AgentThread,
};

mod voice_bar;


mod chips;
use chips::render_composer_chips_row;

#[expect(clippy::too_many_arguments, clippy::too_many_lines, clippy::similar_names)]
pub fn render_composer_and_meter<V: 'static>(
    state: &AgentPanelState,
    labels: &AgentPanelLabels,
    prompt_input: &Entity<TextareaState>,
    workspace_files: &[PathBuf],
    active_provider: AgentProviderKind,
    active_model: &str,
    configured_providers: &[AgentProviderKind],
    active_thread: Option<&AgentThread>,
    submenu_on_right: bool,
    toggle_skill_rc: &Rc<AgentArgCb<String>>,
    attach_file_rc: &Rc<AgentArgCb<PathBuf>>,
    remove_file_rc: &Rc<AgentArgCb<usize>>,
    select_model_rc: &Rc<AgentModelSelectCb>,
    toggle_diag_rc: &Rc<AgentClickCb>,
    toggle_sel_rc: &Rc<AgentClickCb>,
    toggle_git_rc: &Rc<AgentClickCb>,
    run_slash_rc: &Rc<AgentArgCb<String>>,
    select_acp_model_rc: &Rc<AgentArgCb<String>>,
    select_acp_mode_rc: &Rc<AgentArgCb<String>>,
    open_url_rc: &Rc<AgentArgCb<String>>,
    open_settings_rc: &Rc<AgentClickCb>,
    set_acp_cfg_rc: &Rc<AgentConfigOptionCb>,
    hover_acp_model_rc: &Rc<AgentArgCb<Option<String>>>,
    hover_usage_rc: &Rc<AgentArgCb<bool>>,
    preview_img_rc: &Rc<AgentArgCb<PathBuf>>,
    voice_play_rc: &Rc<AgentArgCb<PathBuf>>,
    toggle_voice_rc: &Rc<AgentClickCb>,
    compact_thread: AgentClickCb,
    toggle_mode_picker: AgentClickCb,
    toggle_model_picker: AgentClickCb,
    cycle_voice_device: AgentClickCb,
    discard_voice_recording: AgentClickCb,
    toggle_attach_menu: AgentClickCb,
    toggle_mode: AgentClickCb,
    toggle_skills_popover: AgentClickCb,
    composer_key_down: AgentKeyDownCb,
    send_or_stop: AgentClickCb,
    cx: &Context<V>,
) -> (Option<AnyElement>, AnyElement) {
    let toggle_attach_rc = Rc::new(toggle_attach_menu);
    let mention_popover = state.mention_query.as_ref().map(|query| {
        render_mention_popover(
            query,
            state.mention_selected_idx,
            workspace_files,
            &state.skills,
            attach_file_rc,
            toggle_diag_rc,
            toggle_sel_rc,
            toggle_git_rc,
            toggle_skill_rc,
            cx,
        )
    });

    let slash_popover = state.slash_query.as_ref().map(|query| {
        let acp_cmds = active_thread.map_or(&[][..], |t| t.acp_commands.as_slice());
        render_slash_popover(query, state.slash_selected_idx, acp_cmds, run_slash_rc, cx)
    });

    let acp_agent_name = active_thread.and_then(|t| match &t.kind {
        ThreadKind::AcpAgent { name, .. } => Some(name.clone()),
        _ => None,
    });
    let is_acp_thread = acp_agent_name.is_some();

    let mode_picker_popover = (state.mode_picker_open && is_acp_thread).then(|| {
        let modes = active_thread.map_or(&[][..], |t| t.acp_modes.as_slice());
        let current_mode_id = active_thread.and_then(|t| t.acp_current_mode.as_deref());
        let cfg_opts = active_thread.map_or(&[][..], |t| t.acp_config_options.as_slice());
        render_acp_mode_picker_popover(
            modes,
            current_mode_id,
            cfg_opts,
            select_acp_mode_rc,
            set_acp_cfg_rc,
            cx,
        )
    });

    let model_picker_popover = state.model_picker_open.then(|| {
        if is_acp_thread {
            let models = active_thread.map_or(&[][..], |t| t.acp_models.as_slice());
            let current_id = active_thread.and_then(|t| t.acp_current_model.as_deref());
            let cfg_opts = active_thread.map_or(&[][..], |t| t.acp_config_options.as_slice());
            let token_usage = active_thread.map_or((0, 0), |t| (t.input_tokens, t.output_tokens));
            let acp_tier = active_thread.and_then(|t| t.acp_tier.as_ref());
            render_acp_model_picker_popover(
                models,
                current_id,
                cfg_opts,
                acp_agent_name.as_deref(),
                acp_tier,
                token_usage,
                state.acp_quota.as_ref(),
                state.acp_quota_loading,
                state.hovered_acp_model_id.as_deref(),
                state.hovered_usage,
                submenu_on_right,
                select_acp_model_rc,
                set_acp_cfg_rc,
                hover_acp_model_rc,
                hover_usage_rc,
                open_url_rc,
                cx,
            )
            .into_any_element()
        } else {
            render_model_picker_popover(
                active_provider,
                active_model,
                configured_providers,
                &state.discovered_models,
                select_model_rc,
                open_settings_rc,
                cx,
            )
            .into_any_element()
        }
    });

    let chips_row = render_composer_chips_row(
        state, toggle_skill_rc, toggle_diag_rc, toggle_sel_rc, toggle_git_rc,
        remove_file_rc, preview_img_rc, voice_play_rc, cx,
    );
    let has_chips = state.active_skill.is_some()
        || state.attach_diagnostics
        || state.attach_selection
        || state.attach_git
        || !state.attached_files.is_empty();
    let _ = toggle_skill_rc;
    let skills_count = state.skills.len();

    let context_meter = active_thread
        .filter(|t| t.input_tokens > 0 || t.output_tokens > 0)
        .map(|t| render_context_meter(t, active_provider, compact_thread, cx));

    let footer_left = if let Some(acp_name) = acp_agent_name {
        let mode_cfg = active_thread.and_then(|t| {
            t.acp_config_options
                .iter()
                .find(|o| o.id == "mode" || o.category.as_deref() == Some("mode"))
        });
        let mode_label = mode_cfg
            .and_then(|opt| {
                opt.options
                    .iter()
                    .find(|v| v.value == opt.current_value)
                    .map(|v| v.name.clone())
                    .or_else(|| Some(opt.current_value.clone()))
            })
            .or_else(|| {
                active_thread.and_then(|t| {
                    let cur = t.acp_current_mode.as_deref()?;
                    t.acp_modes
                        .iter()
                        .find(|m| m.id == cur)
                        .map(|m| m.name.clone())
                })
            })
            .unwrap_or_else(|| "Default".to_owned());
        let has_modes =
            mode_cfg.is_some() || active_thread.is_some_and(|t| !t.acp_modes.is_empty());

        let model_label = active_thread
            .and_then(|t| {
                if let Some(model_opt) = t
                    .acp_config_options
                    .iter()
                    .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
                {
                    let base = model_opt
                        .options
                        .iter()
                        .find(|v| v.value == model_opt.current_value)
                        .map_or_else(|| model_opt.current_value.clone(), |v| v.name.clone());
                    let thought = t
                        .acp_config_options
                        .iter()
                        .find(|o| {
                            o.id == "thought_level"
                                || o.category.as_deref() == Some("thought_level")
                        })
                        .and_then(|o| {
                            o.options
                                .iter()
                                .find(|v| v.value == o.current_value)
                                .map(|v| v.name.clone())
                        });
                    return Some(match thought {
                        Some(lvl) => format!("{base} · {lvl}"),
                        None => base,
                    });
                }
                let cur = t.acp_current_model.as_deref()?;
                t.acp_models
                    .iter()
                    .find(|m| m.model_id == cur)
                    .map(|m| m.name.clone())
            })
            .unwrap_or(acp_name);
        let has_models = active_thread.is_some_and(|t| {
            !t.acp_models.is_empty()
                || t.acp_config_options
                    .iter()
                    .any(|o| o.id == "model" || o.category.as_deref() == Some("model"))
        });

        div()
            .h_flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .flex_1()
            .child(
                Button::new("agent-composer-attach")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .on_click({ let cb = Rc::clone(&toggle_attach_rc); move |ev, win, app| cb(ev, win, app) }),
            )
            .children(has_modes.then(|| {
                Button::new("agent-acp-mode-toggle")
                    .ghost()
                    .xsmall()
                    .label(format!("{mode_label} ▾"))
                    .on_click(toggle_mode_picker)
            }))
            .child(if has_models {
                Button::new("agent-acp-model-picker-btn")
                    .ghost()
                    .xsmall()
                    .icon(FolioIcon::Gemini)
                    .label(format!("{model_label} ▾"))
                    .on_click(toggle_model_picker)
                    .into_any_element()
            } else {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(format!("ACP · {model_label}"))
                    .into_any_element()
            })
            .into_any_element()
    } else {
        let pill_label = if configured_providers.contains(&active_provider) {
            format!("✦ {} ▾", labels.model_badge)
        } else {
            "Configure API key ▾".to_owned()
        };
        div()
            .h_flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .flex_1()
            .child(
                Button::new("agent-composer-attach")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .on_click({ let cb = Rc::clone(&toggle_attach_rc); move |ev, win, app| cb(ev, win, app) }),
            )
            .child(
                Button::new("agent-mode-toggle")
                    .ghost()
                    .xsmall()
                    .label(state.mode.label())
                    .on_click(toggle_mode),
            )
            .child(
                Button::new("agent-model-picker-btn")
                    .ghost()
                    .xsmall()
                    .label(pill_label)
                    .on_click(toggle_model_picker),
            )
            .child(
                Button::new("agent-toggle-skills-popover")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::BookOpen)
                    .label(format!("Skills ({skills_count})"))
                    .on_click(toggle_skills_popover),
            )
            .into_any_element()
    };

    let recording_bar = voice_bar::render_voice_recording_bar(state, toggle_voice_rc, cycle_voice_device, discard_voice_recording, cx);

    let is_wide_popover = mention_popover.is_some() || slash_popover.is_some();
    let has_floating_popover = is_wide_popover
        || mode_picker_popover.is_some()
        || model_picker_popover.is_some();

    let prompt_box = div()
        .w_full()
        .px_3()
        .pb_3()
        .pt_1()
        .relative()
        .v_flex()
        .gap_1p5()
        .children(has_floating_popover.then(|| {
            gpui_kit::gpui::deferred(
                div()
                    .absolute()
                    .bottom_full()
                    .left_3()
                    .when(is_wide_popover, gpui_kit::Styled::right_3)
                    .pb_1()
                    .v_flex()
                    .gap_1p5()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(mention_popover)
                    .children(slash_popover)
                    .children(mode_picker_popover)
                    .children(model_picker_popover),
            )
            .with_priority(1)
        }))
        .child(
            div()
                .w_full()
                .v_flex()
                .gap_2()
                .p_2p5()
                .rounded(px(12.0))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(has_chips.then_some(chips_row))
                .children(recording_bar)
                .child(
                    div()
                        .w_full()
                        .max_h(px(160.0))
                        .capture_key_down(composer_key_down)
                        .child(Textarea::new(prompt_input).appearance(false)),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .overflow_hidden()
                                .child(footer_left),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .flex_shrink_0()
                                .child(if state.voice_recording {
                                    let cb = Rc::clone(toggle_voice_rc);
                                    Button::new("agent-voice-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::MicOff)
                                        .tooltip("Stop recording")
                                        .on_click(move |ev, win, app| cb(ev, win, app))
                                        .into_any_element()
                                } else {
                                    let cb = Rc::clone(toggle_voice_rc);
                                    Button::new("agent-voice-btn")
                                        .ghost()
                                        .xsmall()
                                        .icon(LucideIcon::Mic)
                                        .tooltip("Record voice audio")
                                        .on_click(move |ev, win, app| cb(ev, win, app))
                                        .into_any_element()
                                })
                                .child(if state.running {
                                    Button::new("agent-send-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::Square)
                                        .on_click(send_or_stop)
                                } else {
                                    Button::new("agent-send-btn")
                                        .primary()
                                        .xsmall()
                                        .icon(IconName::ArrowUp)
                                        .tooltip(labels.send.clone())
                                        .on_click(send_or_stop)
                                }),
                        ),
                ),
        );


    (context_meter.map(IntoElement::into_any_element), prompt_box.into_any_element())
}
