//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;

use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::{
    ThreadKind, now_epoch_secs,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, Context, ElementId, Entity,
    FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px,
};

use super::composer::render_composer_and_meter;
use super::menus::{render_acp_plan_card, render_new_thread_menu, render_settings_dropdown_menu};
use super::messages::{render_chat_entry, render_running_indicator};
use super::threads_sidebar::{render_empty_agent_state, render_work_group};
use super::types::{AgentPanelState, AgentPanelLabels, AgentPanelCallbacks, AgentChatEntry};
/// Renders the right-docked Agent Panel.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names
)]
pub fn render_agent_panel<V: 'static>(
    state: &AgentPanelState,
    labels: &AgentPanelLabels,
    prompt_input: &Entity<TextareaState>,
    workspace_files: &[PathBuf],
    _active_workspace: Option<&std::path::Path>,
    active_provider: AgentProviderKind,
    active_model: &str,
    configured_providers: &[AgentProviderKind],
    pty_terminal: Option<AnyElement>,
    callbacks: AgentPanelCallbacks,
    cx: &Context<V>,
) -> AnyElement {
    let active_thread = state.current_thread();
    let _select_persisted_rc = Rc::new(callbacks.select_persisted_thread);
    let start_kind_rc = Rc::new(callbacks.start_thread_kind);
    let open_settings_rc = Rc::new(callbacks.open_settings);
    let respond_perm_rc = Rc::new(callbacks.respond_permission);
    let toggle_skill_rc = Rc::new(callbacks.toggle_skill);
    let attach_file_rc = Rc::new(callbacks.attach_file);
    let remove_file_rc = Rc::new(callbacks.remove_attached_file);
    let select_model_rc = Rc::new(callbacks.select_provider_model);
    let toggle_diag_rc = Rc::new(callbacks.toggle_diagnostics_ctx);
    let toggle_sel_rc = Rc::new(callbacks.toggle_selection_ctx);
    let toggle_git_rc = Rc::new(callbacks.toggle_git_ctx);
    let open_diff_rc = Rc::new(callbacks.open_tool_diff);
    let toggle_expand_rc = Rc::new(callbacks.toggle_entry_expand);
    let run_slash_rc = Rc::new(callbacks.run_slash_command);
    let auth_acp_rc = Rc::new(callbacks.authenticate_acp);
    let login_term_rc = Rc::new(callbacks.login_acp_terminal);
    let select_acp_model_rc = Rc::new(callbacks.select_acp_model);
    let select_acp_mode_rc = Rc::new(callbacks.select_acp_mode);
    let copy_text_rc = Rc::new(callbacks.copy_text);
    let toggle_work_group_rc = Rc::new(callbacks.toggle_work_group);
    let set_acp_cfg_rc = Rc::new(callbacks.set_acp_config_option);
    let hover_acp_model_rc = Rc::new(callbacks.hover_acp_model);
    let hover_usage_rc = Rc::new(callbacks.hover_usage);
    let logout_acp_rc = Rc::new(callbacks.logout_acp);
    let fork_acp_rc = Rc::new(callbacks.fork_acp_session);
    let open_url_rc = Rc::new(callbacks.open_external_url);
    let _resume_acp_rc = Rc::new(callbacks.resume_acp_session);
    let toggle_threads_rc = Rc::new(callbacks.toggle_threads);
    let toggle_new_menu_rc = Rc::new(callbacks.toggle_new_menu);
    let preview_img_rc = Rc::new(callbacks.preview_attached_image);
    let voice_play_rc = Rc::new(callbacks.toggle_voice_playback);
    let toggle_voice_rc = Rc::new(callbacks.toggle_voice_recording);

    let header_title: SharedString = active_thread
        .map(|t| t.title.clone())
        .filter(|s| !s.trim().is_empty())
        .map_or_else(|| labels.title.clone(), SharedString::from);

    let header = div()
        .w_full()
        .h(px(38.0))
        .h_flex()
        .items_center()
        .justify_between()
        .px_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .min_w_0()
                .flex_1()
                .child({
                    let cb = Rc::clone(&toggle_threads_rc);
                    Button::new("agent-threads-toggle")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::PanelLeft)
                        .tooltip("Toggle threads sidebar")
                        .on_click(move |ev, win, app| cb(ev, win, app))
                })
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(header_title),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child({
                    let cb = Rc::clone(&toggle_new_menu_rc);
                    Button::new("agent-new-thread")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .on_click(move |ev, win, app| cb(ev, win, app))
                })
                .child(
                    Button::new("agent-open-settings")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Settings)
                        .on_click(callbacks.toggle_settings_menu),
                )
                .child(
                    Button::new("agent-panel-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(callbacks.close),
                ),
        );

    let new_thread_menu = state.new_thread_menu_open.then(|| {
        render_new_thread_menu(
            &state.acp_registry,
            &state.installed_acp_ids,
            &start_kind_rc,
            &open_settings_rc,
            cx,
        )
    });

    let acp_logout_label = active_thread.and_then(|t| match &t.kind {
        ThreadKind::AcpAgent { name, .. } if t.acp_capabilities.supports_logout => {
            Some(name.clone())
        }
        _ => None,
    });
    let acp_supports_fork = active_thread.is_some_and(|t| {
        matches!(t.kind, ThreadKind::AcpAgent { .. }) && t.acp_capabilities.supports_fork
    });
    let settings_menu = state.settings_menu_open.then(|| {
        render_settings_dropdown_menu(
            acp_logout_label.as_deref(),
            acp_supports_fork,
            &open_settings_rc,
            &fork_acp_rc,
            &logout_acp_rc,
            cx,
        )
    });

    let mut feed = div().w_full().v_flex().gap_2p5().p_3();
    if let Some(thread) = active_thread {
        if thread.acp_connecting {
            feed = feed.child(
                div()
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Connecting to {}…", thread.title)),
            );
        }
        if let Some((agent_name, methods)) = &thread.acp_auth_prompt {
            let mut buttons_row = div().w_full().h_flex().flex_wrap().gap_1p5();
            let term_cb = Rc::clone(&login_term_rc);
            buttons_row = buttons_row.child(
                Button::new("acp-auth-terminal")
                    .outline()
                    .xsmall()
                    .label("Log in from the terminal")
                    .on_click(move |ev, win, app| term_cb(ev, win, app)),
            );
            for (idx, method) in methods.iter().enumerate() {
                let cb = Rc::clone(&auth_acp_rc);
                let method_id = method.id.clone();
                let is_primary = idx == 0;
                buttons_row = buttons_row.child(
                    if is_primary {
                        Button::new(ElementId::Name(format!("acp-auth-opt-{idx}").into())).primary()
                    } else {
                        Button::new(ElementId::Name(format!("acp-auth-opt-{idx}").into())).outline()
                    }
                    .xsmall()
                    .label(method.name.clone())
                    .on_click(move |_, win, app| cb(method_id.clone(), win, app)),
                );
            }
            feed = feed.child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(Icon::new(LucideIcon::Info).xsmall())
                            .child(format!("Authenticate to {agent_name}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Choose one of the following authentication options:"),
                    )
                    .child(buttons_row),
            );
        }
        if thread.entries.is_empty() && !thread.acp_connecting && thread.acp_auth_prompt.is_none() {
            if matches!(thread.kind, ThreadKind::AcpAgent { .. }) {
                feed = feed.child(
                    div()
                        .w_full()
                        .py_2()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "Connected to {} via ACP. Ready in workspace.",
                            thread.title
                        )),
                );
            } else {
                feed = feed.child(render_empty_agent_state(
                    &state.skills,
                    &toggle_skill_rc,
                    cx,
                ));
            }
        } else {
            let mut idx = 0;
            let total_entries = thread.entries.len();
            while idx < total_entries {
                if matches!(
                    thread.entries[idx],
                    AgentChatEntry::Thought { .. } | AgentChatEntry::ToolCall { .. }
                ) {
                    let group_start = idx;
                    while idx < total_entries
                        && matches!(
                            thread.entries[idx],
                            AgentChatEntry::Thought { .. } | AgentChatEntry::ToolCall { .. }
                        )
                    {
                        idx += 1;
                    }
                    let is_tail_group = idx == total_entries;
                    let group_running = is_tail_group && state.running;
                    let expanded = thread.expanded_work_groups.contains(&group_start);
                    feed = feed.child(render_work_group(
                        group_start,
                        &thread.entries[group_start..idx],
                        expanded,
                        group_running,
                        state.pulse_tick,
                        if group_running {
                            state
                                .turn_started_epoch
                                .map(|s| now_epoch_secs().saturating_sub(s))
                        } else if is_tail_group {
                            thread.last_worked_secs
                        } else {
                            None
                        },
                        &toggle_work_group_rc,
                        &open_diff_rc,
                        &toggle_expand_rc,
                        cx,
                    ));
                } else {
                    feed = feed.child(render_chat_entry(
                        idx,
                        &thread.entries[idx],
                        &open_diff_rc,
                        &toggle_expand_rc,
                        &copy_text_rc,
                        cx,
                    ));
                    idx += 1;
                }
            }
        }
        let has_tail_work = thread.entries.last().is_some_and(|e| {
            matches!(
                e,
                AgentChatEntry::Thought { .. } | AgentChatEntry::ToolCall { .. }
            )
        });
        if state.running && !has_tail_work {
            feed = feed.child(render_running_indicator(
                state.pulse_tick,
                state.turn_started_epoch,
                None,
                cx,
            ));
        }
    }

    if let Some((_, cmd)) = &state.pending_permission {
        let allow_cb = Rc::clone(&respond_perm_rc);
        let deny_cb = Rc::clone(&respond_perm_rc);
        feed = feed.child(
            div()
                .w_full()
                .v_flex()
                .gap_2()
                .p_2p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().warning)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child("Allow command execution?"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(cmd.clone()),
                )
                .child(
                    div()
                        .h_flex()
                        .justify_end()
                        .gap_1p5()
                        .child(
                            Button::new("agent-perm-deny")
                                .outline()
                                .xsmall()
                                .label("Deny")
                                .on_click(move |_, win, app| deny_cb(false, win, app)),
                        )
                        .child(
                            Button::new("agent-perm-allow")
                                .primary()
                                .xsmall()
                                .label("Allow")
                                .on_click(move |_, win, app| allow_cb(true, win, app)),
                        ),
                ),
        );
    }

    let checkpoint_bar = active_thread
        .and_then(|t| t.checkpoint.as_ref())
        .filter(|cp| !cp.is_empty())
        .map(|cp| {
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} file(s) modified", cp.file_count())),
                )
                .child(
                    Button::new("agent-restore-checkpoint")
                        .outline()
                        .xsmall()
                        .icon(LucideIcon::Undo2)
                        .label(labels.restore_checkpoint.clone())
                        .on_click(callbacks.restore_checkpoint),
                )
        });

    let (context_meter, prompt_box) = render_composer_and_meter(
        state,
        labels,
        prompt_input,
        workspace_files,
        active_provider,
        active_model,
        configured_providers,
        active_thread,
        &toggle_skill_rc,
        &attach_file_rc,
        &remove_file_rc,
        &select_model_rc,
        &toggle_diag_rc,
        &toggle_sel_rc,
        &toggle_git_rc,
        &run_slash_rc,
        &select_acp_model_rc,
        &select_acp_mode_rc,
        &open_url_rc,
        &open_settings_rc,
        &set_acp_cfg_rc,
        &hover_acp_model_rc,
        &hover_usage_rc,
        &preview_img_rc,
        &voice_play_rc,
        &toggle_voice_rc,
        callbacks.compact_thread,
        callbacks.toggle_mode_picker,
        callbacks.toggle_model_picker,
        callbacks.cycle_voice_device,
        callbacks.discard_voice_recording,
        callbacks.toggle_attach_menu,
        callbacks.toggle_mode,
        callbacks.composer_key_down,
        callbacks.send_or_stop,
        cx,
    );
    let mut main_col = div()
        .relative()
        .size_full()
        .v_flex()
        .bg(cx.theme().sidebar)
        .border_l_1()
        .border_color(cx.theme().border)
        .child(header);

    let plan_card = active_thread.filter(|t| !t.acp_plan.is_empty()).map(|t| {
        render_acp_plan_card(
            &t.acp_plan,
            t.plan_expanded,
            callbacks.toggle_plan_expand,
            cx,
        )
    });

    if let Some(terminal_view) = pty_terminal {
        main_col = main_col.child(div().flex_1().min_h_0().child(terminal_view));
    } else {
        main_col = main_col
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(feed))
            .children(plan_card)
            .children(context_meter)
            .children(checkpoint_bar)
            .child(prompt_box);
    }

    main_col
        .children(new_thread_menu)
        .children(settings_menu)
        .into_any_element()
}

