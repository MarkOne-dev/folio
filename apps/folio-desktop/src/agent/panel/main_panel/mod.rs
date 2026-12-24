//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

mod feed;
pub use feed::agent_feed_sync_signature;

use std::path::PathBuf;
use std::rc::Rc;

use crate::icons::acp_agent_icon_element;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::threads::ThreadKind;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::message_scroller::{MessageScroller, MessageScrollerState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, Entity, FontWeight, Hsla, IntoElement, ParentElement as _, SharedString,
    Styled as _, div, px,
};

use super::composer::render_composer_and_meter;
use super::menus::{render_acp_plan_card, render_new_thread_menu, render_settings_dropdown_menu};
use super::messages::{render_chat_entry, render_running_indicator};
use super::threads_sidebar::{render_empty_agent_state, render_work_group};
use super::types::{AgentPanelState, AgentPanelLabels, AgentPanelCallbacks};
use feed::{AgentFeedRow, build_agent_feed_rows};


mod acp_cards;
use acp_cards::{render_acp_auth_prompt_card, render_acp_connecting_card, render_acp_trust_prompt_card};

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
    scroller: &Entity<MessageScrollerState>,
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
    let cancel_acp_rc = Rc::new(callbacks.cancel_acp_connect);
    let trust_acp_rc = Rc::new(callbacks.trust_acp_workspace_terminal);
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
    let header_icon: AnyElement = match active_thread.map(|t| &t.kind) {
        Some(ThreadKind::AcpAgent { id, .. }) => acp_agent_icon_element(id, 14.0, cx),
        Some(ThreadKind::Terminal | ThreadKind::ExternalAgent { .. }) => Icon::new(LucideIcon::Terminal)
            .xsmall()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
        _ => Icon::new(LucideIcon::Sparkles)
            .xsmall()
            .text_color(cx.theme().primary)
            .into_any_element(),
    };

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
                .child(header_icon)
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
                .children(pty_terminal.is_some().then(|| {
                    Button::new("agent-terminal-ctrl-c")
                        .ghost()
                        .xsmall()
                        .label("^C")
                        .tooltip("Send Ctrl+C")
                        .on_click(callbacks.send_terminal_ctrl_c)
                }))
                .children(pty_terminal.is_some().then(|| {
                    Button::new("agent-terminal-restart")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::RotateCw)
                        .tooltip("Restart terminal")
                        .on_click(callbacks.restart_terminal_thread)
                }))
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

    let feed_scroller = render_agent_feed_scroller(
        state,
        scroller,
        active_model,
        cx.theme().sidebar,
        &auth_acp_rc,
        &login_term_rc,
        &cancel_acp_rc,
        &trust_acp_rc,
        &toggle_skill_rc,
        &toggle_work_group_rc,
        &open_diff_rc,
        &toggle_expand_rc,
        &copy_text_rc,
        &respond_perm_rc,
        cx,
    );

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
        false,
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
        callbacks.toggle_skills_popover,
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
            .child(div().flex_1().min_h_0().child(feed_scroller))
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

/// Renders the virtualized agent conversation feed scroller (shared between dock and Home chat).
#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn render_agent_feed_scroller<V: 'static>(
    state: &AgentPanelState,
    scroller: &Entity<MessageScrollerState>,
    active_model: &str,
    bottom_fade: Hsla,
    auth_acp_rc: &Rc<super::types::AgentArgCb<String>>,
    login_term_rc: &Rc<super::types::AgentClickCb>,
    cancel_acp_rc: &Rc<super::types::AgentClickCb>,
    trust_acp_rc: &Rc<super::types::AgentClickCb>,
    toggle_skill_rc: &Rc<super::types::AgentArgCb<String>>,
    toggle_work_group_rc: &Rc<super::types::AgentArgCb<usize>>,
    open_diff_rc: &Rc<super::types::AgentDiffCb>,
    toggle_expand_rc: &Rc<super::types::AgentArgCb<usize>>,
    copy_text_rc: &Rc<super::types::AgentArgCb<String>>,
    respond_perm_rc: &Rc<super::types::AgentArgCb<bool>>,
    _cx: &Context<V>,
) -> impl IntoElement + use<V> {
    let active_thread = state.current_thread();
    let active_acp_id = active_thread.and_then(|t| match &t.kind {
        ThreadKind::AcpAgent { id, .. } => Some(id.clone()),
        _ => None,
    });
    let feed_rows = Rc::new(build_agent_feed_rows(state));
    let assistant_label = active_thread
        .and_then(|t| match &t.kind {
            ThreadKind::AcpAgent { name, .. } => {
                let model_from_cfg = t
                    .acp_config_options
                    .iter()
                    .find(|o| o.id == "model" || o.category.as_deref() == Some("model"))
                    .and_then(|o| {
                        o.options
                            .iter()
                            .find(|v| v.value == o.current_value)
                            .map(|v| v.name.clone())
                    });
                let model_from_list = t.acp_current_model.as_deref().and_then(|cur| {
                    t.acp_models
                        .iter()
                        .find(|m| m.model_id == cur)
                        .map(|m| m.name.clone())
                });
                Some(
                    model_from_cfg
                        .or(model_from_list)
                        .or_else(|| t.acp_current_model.clone())
                        .unwrap_or_else(|| name.clone()),
                )
            }
            _ => None,
        })
        .unwrap_or_else(|| active_model.to_owned());

    let rows_rc = Rc::clone(&feed_rows);
    let auth_acp = Rc::clone(auth_acp_rc);
    let login_term = Rc::clone(login_term_rc);
    let cancel_acp = Rc::clone(cancel_acp_rc);
    let trust_acp = Rc::clone(trust_acp_rc);
    let toggle_skill = Rc::clone(toggle_skill_rc);
    let toggle_work_group = Rc::clone(toggle_work_group_rc);
    let open_diff = Rc::clone(open_diff_rc);
    let toggle_expand = Rc::clone(toggle_expand_rc);
    let copy_text = Rc::clone(copy_text_rc);
    let respond_perm = Rc::clone(respond_perm_rc);
    let pulse_tick = state.pulse_tick;

    MessageScroller::new("agent-feed-scroller", scroller.clone(), move |row_idx, _win, app| {
        let Some(row) = rows_rc.get(row_idx) else {
            return div().into_any_element();
        };

        let content = match row {
            AgentFeedRow::AcpConnecting(title) => {
                render_acp_connecting_card(title, Rc::clone(&cancel_acp), app)
            }
            AgentFeedRow::AcpAuthPrompt {
                agent_name,
                methods,
            } => render_acp_auth_prompt_card(agent_name, methods, Rc::clone(&login_term), &auth_acp, app),
            AgentFeedRow::AcpTrustPrompt {
                agent_name,
                workspace_path,
            } => render_acp_trust_prompt_card(
                agent_name,
                workspace_path,
                Rc::clone(&trust_acp),
                &cancel_acp,
                app,
            ),
            AgentFeedRow::EmptyAcpConnected(title) => div()
                .w_full()
                .py_2()
                .text_xs()
                .text_color(app.theme().muted_foreground)
                .child(format!("Connected to {title} via ACP. Ready in workspace."))
                .into_any_element(),
            AgentFeedRow::EmptySkills(skills) => {
                render_empty_agent_state(skills, &toggle_skill, app).into_any_element()
            }
            AgentFeedRow::WorkGroup {
                group_start,
                entries,
                expanded,
                running,
                worked_secs,
            } => render_work_group(
                *group_start,
                entries,
                *expanded,
                *running,
                pulse_tick,
                *worked_secs,
                &toggle_work_group,
                &open_diff,
                &toggle_expand,
                app,
            ),
            AgentFeedRow::Entry { idx, entry } => render_chat_entry(
                *idx,
                entry,
                &assistant_label,
                active_acp_id.as_deref(),
                &open_diff,
                &toggle_expand,
                &copy_text,
                app,
            ),
            AgentFeedRow::RunningIndicator {
                pulse_tick,
                started_epoch,
            } => render_running_indicator(*pulse_tick, *started_epoch, None, app).into_any_element(),
            AgentFeedRow::PendingPermission { command } => {
                let allow_cb = Rc::clone(&respond_perm);
                let deny_cb = Rc::clone(&respond_perm);
                div()
                    .w_full()
                    .v_flex()
                    .gap_2()
                    .p_2p5()
                    .rounded(app.theme().radius)
                    .border_1()
                    .border_color(app.theme().warning)
                    .bg(app.theme().background)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(app.theme().foreground)
                            .child("Allow command execution?"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(app.theme().muted_foreground)
                            .child(command.clone()),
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
                    )
                    .into_any_element()
            }
        };

        div()
            .w_full()
            .px_3()
            .py_1()
            .child(content)
            .into_any_element()
    })
    .size_full()
    .scrollbar(true)
    .jump_button(true)
    .with_jump_button_label("Jump to latest")
    .with_bottom_fade(bottom_fade)
}

