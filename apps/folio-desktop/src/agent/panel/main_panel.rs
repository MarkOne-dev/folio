//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;

use crate::icons::acp_agent_icon_element;
use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::skills::AgentSkill;
use folio_agent::infrastructure::threads::{
    ThreadKind, now_epoch_secs,
};
use folio_extensions::infrastructure::acp_registry::AcpAuthMethod;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::message_scroller::{MessageScroller, MessageScrollerState};
use gpui_kit::component::shimmer::ShimmerText;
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
enum AgentFeedRow {
    AcpConnecting(String),
    AcpAuthPrompt {
        agent_name: String,
        methods: Vec<AcpAuthMethod>,
    },
    AcpTrustPrompt {
        agent_name: String,
        workspace_path: String,
    },
    EmptyAcpConnected(String),
    EmptySkills(Vec<AgentSkill>),
    WorkGroup {
        group_start: usize,
        entries: Vec<AgentChatEntry>,
        expanded: bool,
        running: bool,
        worked_secs: Option<u64>,
    },
    Entry {
        idx: usize,
        entry: AgentChatEntry,
    },
    RunningIndicator {
        pulse_tick: u64,
        started_epoch: Option<u64>,
    },
    PendingPermission {
        command: String,
    },
}

fn build_agent_feed_rows(state: &AgentPanelState) -> Vec<AgentFeedRow> {
    let mut rows = Vec::new();
    if let Some(thread) = state.current_thread() {
        if thread.acp_connecting {
            rows.push(AgentFeedRow::AcpConnecting(thread.title.clone()));
        }
        if let Some((agent_name, methods)) = &thread.acp_auth_prompt {
            rows.push(AgentFeedRow::AcpAuthPrompt {
                agent_name: agent_name.clone(),
                methods: methods.clone(),
            });
        }
        if let Some((agent_name, workspace_path)) = &thread.acp_trust_prompt {
            rows.push(AgentFeedRow::AcpTrustPrompt {
                agent_name: agent_name.clone(),
                workspace_path: workspace_path.clone(),
            });
        }
        if thread.entries.is_empty()
            && !thread.acp_connecting
            && thread.acp_auth_prompt.is_none()
            && thread.acp_trust_prompt.is_none()
        {
            if matches!(thread.kind, ThreadKind::AcpAgent { .. }) {
                rows.push(AgentFeedRow::EmptyAcpConnected(thread.title.clone()));
            } else {
                rows.push(AgentFeedRow::EmptySkills(state.skills.clone()));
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
                    let worked_secs = if group_running {
                        state
                            .turn_started_epoch
                            .map(|s| now_epoch_secs().saturating_sub(s))
                    } else if is_tail_group {
                        thread.last_worked_secs
                    } else {
                        None
                    };
                    rows.push(AgentFeedRow::WorkGroup {
                        group_start,
                        entries: thread.entries[group_start..idx].to_vec(),
                        expanded,
                        running: group_running,
                        worked_secs,
                    });
                } else {
                    rows.push(AgentFeedRow::Entry {
                        idx,
                        entry: thread.entries[idx].clone(),
                    });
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
            rows.push(AgentFeedRow::RunningIndicator {
                pulse_tick: state.pulse_tick,
                started_epoch: state.turn_started_epoch,
            });
        }
    }
    if let Some((_, cmd)) = &state.pending_permission {
        rows.push(AgentFeedRow::PendingPermission {
            command: cmd.clone(),
        });
    }
    rows
}

/// Returns `(active_thread_id, row_count, tail_signature)` for syncing `MessageScrollerState`.
#[must_use]
pub fn agent_feed_sync_signature(state: &AgentPanelState) -> (String, usize, usize) {
    let rows = build_agent_feed_rows(state);
    let thread_id = state
        .current_thread()
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let tail_sig = rows.last().map_or(0, |row| match row {
        AgentFeedRow::Entry { entry, .. } => match entry {
            AgentChatEntry::Assistant(text) | AgentChatEntry::Error(text) => text.len(),
            AgentChatEntry::User { text, files } => text.len().saturating_add(files.len()),
            AgentChatEntry::Thought { text, collapsed } => {
                text.len().saturating_add(usize::from(*collapsed))
            }
            AgentChatEntry::ToolCall {
                output,
                expanded,
                ok,
                ..
            } => output
                .len()
                .saturating_add(usize::from(*expanded) << 1)
                .saturating_add(ok.map_or(0, |v| if v { 4 } else { 8 })),
        },
        AgentFeedRow::WorkGroup {
            entries, expanded, ..
        } => entries
            .iter()
            .map(|e| match e {
                AgentChatEntry::Thought { text, collapsed } => {
                    text.len().saturating_add(usize::from(*collapsed))
                }
                AgentChatEntry::ToolCall {
                    output,
                    expanded: item_exp,
                    ..
                } => output.len().saturating_add(usize::from(*item_exp)),
                _ => 1,
            })
            .sum::<usize>()
            .saturating_add(usize::from(*expanded) << 16),
        AgentFeedRow::RunningIndicator { pulse_tick, .. } => {
            usize::try_from(*pulse_tick % 16).unwrap_or(0)
        }
        AgentFeedRow::AcpConnecting(t) | AgentFeedRow::EmptyAcpConnected(t) => t.len(),
        AgentFeedRow::AcpAuthPrompt { methods, .. } => methods.len(),
        AgentFeedRow::AcpTrustPrompt { workspace_path, .. } => workspace_path.len(),
        AgentFeedRow::EmptySkills(skills) => skills.len(),
        AgentFeedRow::PendingPermission { command } => command.len(),
    });
    (thread_id, rows.len(), tail_sig)
}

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
    let active_acp_id: Option<String> = active_thread.and_then(|t| match &t.kind {
        ThreadKind::AcpAgent { id, .. } => Some(id.clone()),
        _ => None,
    });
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

    let feed_scroller = {
        let rows_rc = Rc::clone(&feed_rows);
        let auth_acp = Rc::clone(&auth_acp_rc);
        let login_term = Rc::clone(&login_term_rc);
        let toggle_skill = Rc::clone(&toggle_skill_rc);
        let toggle_work_group = Rc::clone(&toggle_work_group_rc);
        let open_diff = Rc::clone(&open_diff_rc);
        let toggle_expand = Rc::clone(&toggle_expand_rc);
        let copy_text = Rc::clone(&copy_text_rc);
        let respond_perm = Rc::clone(&respond_perm_rc);
        let assistant_label_owned = assistant_label;
        let active_acp_id_owned = active_acp_id;
        let pulse_tick = state.pulse_tick;

        let cancel_acp = Rc::clone(&cancel_acp_rc);
        let trust_acp = Rc::clone(&trust_acp_rc);
        MessageScroller::new("agent-feed-scroller", scroller.clone(), move |row_idx, _win, app| {
            let Some(row) = rows_rc.get(row_idx) else {
                return div().into_any_element();
            };
            let content = match row {
                AgentFeedRow::AcpConnecting(title) => {
                    let cancel_cb = Rc::clone(&cancel_acp);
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
                AgentFeedRow::AcpAuthPrompt {
                    agent_name,
                    methods,
                } => {
                    let mut buttons_row = div().w_full().h_flex().flex_wrap().gap_1p5();
                    let term_cb = Rc::clone(&login_term);
                    buttons_row = buttons_row.child(
                        Button::new("acp-auth-terminal")
                            .outline()
                            .xsmall()
                            .label("Log in from the terminal")
                            .on_click(move |ev, win, app| term_cb(ev, win, app)),
                    );
                    for (idx, method) in methods.iter().enumerate() {
                        let cb = Rc::clone(&auth_acp);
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
                AgentFeedRow::AcpTrustPrompt {
                    agent_name,
                    workspace_path,
                } => {
                    let trust_cb = Rc::clone(&trust_acp);
                    let retry_cb = Rc::clone(&cancel_acp);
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
                    &assistant_label_owned,
                    active_acp_id_owned.as_deref(),
                    &open_diff,
                    &toggle_expand,
                    &copy_text,
                    app,
                ),
                AgentFeedRow::RunningIndicator {
                    pulse_tick,
                    started_epoch,
                } => render_running_indicator(*pulse_tick, *started_epoch, None, app)
                    .into_any_element(),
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
        .with_bottom_fade(cx.theme().sidebar)
    };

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

