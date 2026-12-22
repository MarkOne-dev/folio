//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.


use folio_agent::infrastructure::skills::AgentSkill;
use folio_agent::infrastructure::threads::{
    ThreadKind, now_epoch_secs,
};
use folio_extensions::infrastructure::acp_registry::AcpAuthMethod;

use super::super::types::{AgentChatEntry, AgentPanelState};

pub(super) enum AgentFeedRow {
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

pub(super) fn build_agent_feed_rows(state: &AgentPanelState) -> Vec<AgentFeedRow> {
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

