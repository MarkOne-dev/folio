//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crate::icons::FolioIcon;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::{
    ThreadKind, now_epoch_secs,
};
use gpui_kit::StyledImage as _;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    Anchor, AnyElement, Context, ElementId, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::pickers::{
    render_acp_mode_picker_popover, render_acp_model_picker_popover, render_model_picker_popover,
};
use super::popovers::{render_context_meter, render_mention_popover, render_slash_popover};
use super::types::{
    AgentArgCb, AgentClickCb, AgentConfigOptionCb, AgentKeyDownCb, AgentModelSelectCb,
    AgentPanelLabels, AgentPanelState, AgentThread,
};

#[expect(clippy::too_many_arguments, clippy::too_many_lines, clippy::similar_names)]
pub(super) fn render_composer_and_meter<V: 'static>(
    state: &AgentPanelState,
    labels: &AgentPanelLabels,
    prompt_input: &Entity<TextareaState>,
    workspace_files: &[PathBuf],
    active_provider: AgentProviderKind,
    active_model: &str,
    configured_providers: &[AgentProviderKind],
    active_thread: Option<&AgentThread>,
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

    let mut chips_row = div().w_full().h_flex().flex_wrap().gap_1();
    if let Some(skill_name) = &state.active_skill {
        let cb = Rc::clone(toggle_skill_rc);
        let name_owned = skill_name.clone();
        chips_row = chips_row.child(
            div()
                .id("agent-active-skill-chip")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().primary)
                .cursor_pointer()
                .on_click(move |_, win, app| cb(name_owned.clone(), win, app))
                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                .child(skill_name.clone())
                .child("×"),
        );
    }
    if state.attach_diagnostics {
        let cb = Rc::clone(toggle_diag_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-diagnostics")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().warning)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@diagnostics ×"),
        );
    }
    if state.attach_selection {
        let cb = Rc::clone(toggle_sel_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-selection")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@selection ×"),
        );
    }
    if state.attach_git {
        let cb = Rc::clone(toggle_git_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-git")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@git ×"),
        );
    }
    for (idx, path) in state.attached_files.iter().enumerate() {
        let cb = Rc::clone(remove_file_rc);
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let is_img = matches!(
            ext.as_deref(),
            Some("png" | "jpg" | "jpeg" | "webp" | "gif")
        );
        let is_audio = matches!(
            ext.as_deref(),
            Some("wav" | "mp3" | "ogg" | "flac" | "m4a" | "webm")
        );
        if is_img {
            let preview_cb = Rc::clone(preview_img_rc);
            let path_preview = path.clone();
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-img-{idx}").into()))
                    .relative()
                    .w(px(56.0))
                    .h(px(56.0))
                    .rounded(cx.theme().radius)
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .cursor_pointer()
                    .on_click(move |_, win, app| preview_cb(path_preview.clone(), win, app))
                    .child(
                        gpui_kit::img(path.clone())
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("agent-attach-img-rm-{idx}").into()))
                            .absolute()
                            .top(px(2.0))
                            .right(px(2.0))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_full()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .h_flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .on_click(move |_, win, app| {
                                app.stop_propagation();
                                cb(idx, win, app);
                            })
                            .child("×"),
                    ),
            );
        } else if is_audio {
            let play_cb = Rc::clone(voice_play_rc);
            let path_play = path.clone();
            let is_playing = state.playing_audio_path.as_ref() == Some(path);
            let duration_secs =
                std::fs::metadata(path).map_or(0, |m| m.len().saturating_sub(44) / 32_000);
            let d_mins = duration_secs / 60;
            let d_secs = duration_secs % 60;
            let tick = if is_playing { state.voice_anim_tick } else { 0 };
            let t0 = f32::from((tick % 3) as u8);
            let t1 = f32::from(((tick + 1) % 3) as u8);
            let t2 = f32::from(((tick + 2) % 3) as u8);
            let t_even = f32::from((tick % 2) as u8);
            let heights = [
                6.0 + t0 * 3.0,
                10.0 + t1 * 2.5,
                13.0 - t2 * 2.5,
                8.0 + t_even * 4.0,
                11.0 - t0 * 2.0,
            ];
            let mut bars = div().h_flex().items_center().gap_0p5().h(px(16.0));
            for h_px in heights {
                bars = bars.child(
                    div()
                        .w(px(2.5))
                        .h(px(h_px))
                        .rounded_full()
                        .bg(if is_playing {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        }),
                );
            }
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-audio-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(if is_playing {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .child(
                        Button::new(ElementId::Name(
                            format!("agent-attach-audio-play-{idx}").into(),
                        ))
                        .ghost()
                        .xsmall()
                        .icon(if is_playing {
                            LucideIcon::Square
                        } else {
                            LucideIcon::Play
                        })
                        .on_click(move |_, win, app| play_cb(path_play.clone(), win, app)),
                    )
                    .child(bars)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(format!("Voice · {d_mins}:{d_secs:02}")),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("agent-attach-audio-rm-{idx}").into(),
                            ))
                            .px_1()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .cursor_pointer()
                            .on_click(move |_, win, app| cb(idx, win, app))
                            .child("×"),
                    ),
            );
        } else {
            let full_path = path.display().to_string();
            let chip = div()
                .id(ElementId::Name(format!("agent-attach-{idx}").into()))
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |_, win, app| cb(idx, win, app))
                .child(format!("@{name} ×"));
            chips_row = chips_row.child(
                HoverCard::new(ElementId::Name(format!("agent-attach-hover-{idx}").into()))
                    .anchor(Anchor::TopLeft)
                    .open_delay(Duration::from_millis(350))
                    .close_delay(Duration::from_millis(150))
                    .trigger(chip)
                    .content(move |_, _, cx| {
                        div()
                            .v_flex()
                            .gap_1()
                            .max_w(px(280.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().popover_foreground)
                                    .child(full_path.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Attached file context · Click chip to remove"),
                            )
                    }),
            );
        }
    }

    let has_chips = state.active_skill.is_some()
        || state.attach_diagnostics
        || state.attach_selection
        || state.attach_git
        || !state.attached_files.is_empty();
    let migration_skill_name = "folio-project-migration".to_owned();
    let skill_btn_cb = Rc::clone(toggle_skill_rc);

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
                Button::new("agent-toggle-migration-skill")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Sparkles)
                    .on_click(move |_, win, app| {
                        skill_btn_cb(migration_skill_name.clone(), win, app);
                    }),
            )
            .into_any_element()
    };

    let recording_bar = state.voice_recording.then(|| {
        let elapsed = state
            .voice_started_epoch
            .map_or(0, |s| now_epoch_secs().saturating_sub(s));
        let mins = elapsed / 60;
        let secs = elapsed % 60;
        let mut eq = div().h_flex().items_center().gap(px(2.5)).h(px(16.0));
        for level in state.voice_levels {
            let h_px = 3.0 + level.clamp(0.0, 1.0) * 13.0;
            eq = eq.child(
                div()
                    .w(px(2.0))
                    .h(px(h_px))
                    .rounded_full()
                    .bg(cx.theme().foreground),
            );
        }
        let mic_btn = (state.voice_input_devices.len() > 1).then(|| {
            let raw = state
                .selected_voice_device
                .as_deref()
                .or_else(|| state.voice_input_devices.first().map(String::as_str))
                .unwrap_or("Mic");
            let short = raw
                .split("USB ")
                .last()
                .unwrap_or(raw)
                .chars()
                .take(14)
                .collect::<String>();
            Button::new("agent-voice-device-cycle")
                .ghost()
                .xsmall()
                .label(short)
                .tooltip(raw.to_owned())
                .on_click(cycle_voice_device)
        });
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(cx.theme().danger),
                    )
                    .child(eq)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{mins}:{secs:02}")),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .children(mic_btn)
                    .child({
                        let cb = Rc::clone(toggle_voice_rc);
                        Button::new("agent-voice-stop-btn")
                            .outline()
                            .xsmall()
                            .icon(LucideIcon::Square)
                            .label("Stop")
                            .on_click(move |ev, win, app| cb(ev, win, app))
                    })
                    .child(
                        Button::new("agent-voice-discard-btn")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Discard recording")
                            .on_click(discard_voice_recording),
                    ),
            )
    });

    let prompt_box = div()
        .w_full()
        .px_3()
        .pb_3()
        .pt_1()
        .relative()
        .v_flex()
        .gap_1p5()
        .children(mention_popover)
        .children(slash_popover)
        .children(mode_picker_popover)
        .children(model_picker_popover)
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
