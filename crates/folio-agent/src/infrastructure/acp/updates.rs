//! ACP `session/update` notification parser.

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use serde_json::Value;

use crate::application::runtime::AgentEvent;
use folio_extensions::infrastructure::acp_registry::{
    AcpConfigOption, AcpPlanEntry, AcpSlashCommand,
};

pub(super) fn handle_session_update(params: &Value, event_tx: &Sender<AgentEvent>) {
    let update = params.get("update").unwrap_or(params);
    let kind = update
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or("");

    match kind {
        "agent_message_chunk" => emit_text_delta(update, event_tx, AgentEvent::AssistantDelta),
        "agent_thought_chunk" => emit_text_delta(update, event_tx, AgentEvent::ThoughtDelta),
        "user_message_chunk" => emit_text_delta(update, event_tx, AgentEvent::AcpUserDelta),
        "session_info_update" => {
            if let Some(title) = update
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty())
            {
                let _ = event_tx.send(AgentEvent::AcpSessionTitleUpdated(title.to_owned()));
            }
        }
        "available_commands_update" => {
            if let Some(cmds) = update
                .get("availableCommands")
                .and_then(|v| serde_json::from_value::<Vec<AcpSlashCommand>>(v.clone()).ok())
            {
                let _ = event_tx.send(AgentEvent::AcpCommandsUpdated(cmds));
            }
        }
        "plan" => {
            if let Some(entries) = update
                .get("entries")
                .and_then(|v| serde_json::from_value::<Vec<AcpPlanEntry>>(v.clone()).ok())
            {
                let _ = event_tx.send(AgentEvent::AcpPlanUpdated(entries));
            }
        }
        "current_mode_update" => {
            if let Some(mode_id) = update.get("currentModeId").and_then(Value::as_str) {
                let _ = event_tx.send(AgentEvent::AcpModeUpdated(mode_id.to_owned()));
            }
        }
        "config_option_update" => {
            if let Some(opts) = update
                .get("configOptions")
                .and_then(|v| serde_json::from_value::<Vec<AcpConfigOption>>(v.clone()).ok())
            {
                let _ = event_tx.send(AgentEvent::AcpConfigOptionsUpdated(opts));
            }
        }
        "tool_call" => {
            let id = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("acp-tool")
                .to_owned();
            let title = update
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_owned();
            let _ = event_tx.send(AgentEvent::ToolStarted {
                id,
                name: title,
                summary: String::new(),
            });
        }
        "tool_call_update" => {
            let id = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .unwrap_or("acp-tool")
                .to_owned();
            let status = update.get("status").and_then(Value::as_str).unwrap_or("");
            if matches!(status, "completed" | "failed") {
                let title = update
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_owned();
                let (output, file_diff) = parse_tool_call_update_content(update);
                let _ = event_tx.send(AgentEvent::ToolFinished {
                    id,
                    name: title,
                    ok: status == "completed",
                    output,
                    file_diff,
                });
            }
        }
        _ => {}
    }
}

fn emit_text_delta(
    update: &Value,
    event_tx: &Sender<AgentEvent>,
    make_event: fn(String) -> AgentEvent,
) {
    if let Some(text) = update
        .pointer("/content/text")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
    {
        let _ = event_tx.send(make_event(text.to_owned()));
    }
}

fn parse_tool_call_update_content(update: &Value) -> (String, Option<(PathBuf, String, String)>) {
    let mut output_parts: Vec<String> = Vec::new();
    let mut file_diff: Option<(PathBuf, String, String)> = None;
    if let Some(blocks) = update.get("content").and_then(Value::as_array) {
        for block in blocks {
            let block_type = block.get("type").and_then(Value::as_str).unwrap_or("");
            if block_type == "diff" {
                let path = block
                    .get("path")
                    .and_then(Value::as_str)
                    .map(PathBuf::from)
                    .or_else(|| {
                        update
                            .pointer("/locations/0/path")
                            .and_then(Value::as_str)
                            .map(PathBuf::from)
                    });
                if let Some(path) = path {
                    let old_text = block
                        .get("oldText")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let new_text = block
                        .get("newText")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    file_diff = Some((path, old_text, new_text));
                }
            } else if let Some(text) = block
                .pointer("/content/text")
                .and_then(Value::as_str)
                .or_else(|| block.get("text").and_then(Value::as_str))
                .filter(|t| !t.is_empty())
            {
                output_parts.push(text.to_owned());
            }
        }
    }
    (output_parts.join("\n"), file_diff)
}
