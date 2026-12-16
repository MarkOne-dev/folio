//! JSON-RPC 2.0 Agent Client Protocol (ACP) client over `stdio`.
//!
//! Connects Folio's Agent Panel to any external ACP Server (such as `antigravity-acp`,
//! `gemini`, `github-copilot-cli`, `claude`, `codex`) installed via the ACP Registry.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::AgentError;
use crate::acp_registry::AcpResolvedCommand;
use crate::runtime::AgentEvent;

/// Executes a single ACP prompt turn against an external ACP server subprocess.
///
/// Spawns `cmd` in `workspace_root`, performs `initialize` + `session/new`, sends
/// `session/prompt`, and streams `session/update` notifications and permission prompts
/// back to the UI via `event_tx`.
pub fn run_acp_prompt_turn(
    cmd: &AcpResolvedCommand,
    workspace_root: &Path,
    prompt: &str,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) {
    if let Err(err) = run_acp_inner(
        cmd,
        workspace_root,
        prompt,
        event_tx,
        permission_rx,
        cancelled,
    ) {
        let _ = event_tx.send(AgentEvent::Error(err.to_string()));
        let _ = event_tx.send(AgentEvent::TurnFinished);
    }
}

#[expect(clippy::too_many_lines)]
fn run_acp_inner(
    cmd: &AcpResolvedCommand,
    workspace_root: &Path,
    prompt: &str,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) -> Result<(), AgentError> {
    let mut process = Command::new(&cmd.program);
    process
        .args(&cmd.args)
        .current_dir(workspace_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in &cmd.env {
        process.env(k, v);
    }

    let mut child: Child = process.spawn().map_err(|err| {
        AgentError::Provider(format!(
            "Failed to spawn ACP server '{}': {err}",
            cmd.program.display()
        ))
    })?;

    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| AgentError::Provider("ACP server stdin unavailable".to_owned()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AgentError::Provider("ACP server stdout unavailable".to_owned()))?;

    let writer = Arc::new(Mutex::new(stdin));
    let next_id = AtomicU64::new(1);
    let mut reader = BufReader::new(stdout);

    // 1. initialize
    let init_id = next_id.fetch_add(1, Ordering::Relaxed);
    send_rpc_line(
        &writer,
        &json!({
            "jsonrpc": "2.0",
            "id": init_id,
            "method": "initialize",
            "params": {
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false
                },
                "clientInfo": {
                    "name": "folio",
                    "version": "0.1.0"
                }
            }
        }),
    )?;
    let _init_resp = wait_for_response(
        &mut reader,
        &writer,
        init_id,
        event_tx,
        permission_rx,
        cancelled,
    )?;

    // 2. session/new
    let sess_id_req = next_id.fetch_add(1, Ordering::Relaxed);
    send_rpc_line(
        &writer,
        &json!({
            "jsonrpc": "2.0",
            "id": sess_id_req,
            "method": "session/new",
            "params": {
                "cwd": workspace_root.to_string_lossy(),
                "mcpServers": []
            }
        }),
    )?;
    let sess_resp = wait_for_response(
        &mut reader,
        &writer,
        sess_id_req,
        event_tx,
        permission_rx,
        cancelled,
    )?;
    let session_id = sess_resp
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AgentError::Provider(format!("ACP session/new missing sessionId: {sess_resp}"))
        })?
        .to_owned();

    // 3. session/prompt
    let prompt_id = next_id.fetch_add(1, Ordering::Relaxed);
    send_rpc_line(
        &writer,
        &json!({
            "jsonrpc": "2.0",
            "id": prompt_id,
            "method": "session/prompt",
            "params": {
                "sessionId": session_id,
                "prompt": [{ "type": "text", "text": prompt }]
            }
        }),
    )?;

    let _ = wait_for_response(
        &mut reader,
        &writer,
        prompt_id,
        event_tx,
        permission_rx,
        cancelled,
    )?;

    let _ = child.kill();
    let _ = child.wait();
    let _ = event_tx.send(AgentEvent::TurnFinished);
    Ok(())
}

fn send_rpc_line(writer: &Arc<Mutex<ChildStdin>>, payload: &Value) -> Result<(), AgentError> {
    let mut guard = writer
        .lock()
        .map_err(|_| AgentError::Provider("ACP stdin lock poisoned".to_owned()))?;
    let line = serde_json::to_string(payload)
        .map_err(|err| AgentError::Provider(format!("JSON serialize failed: {err}")))?;
    writeln!(guard, "{line}")?;
    guard.flush()?;
    Ok(())
}

fn wait_for_response(
    reader: &mut BufReader<std::process::ChildStdout>,
    writer: &Arc<Mutex<ChildStdin>>,
    target_id: u64,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) -> Result<Value, AgentError> {
    let mut line = String::new();
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(AgentError::Provider("Turn cancelled by user.".to_owned()));
        }
        line.clear();
        let read_bytes = reader.read_line(&mut line)?;
        if read_bytes == 0 {
            return Err(AgentError::Provider(
                "ACP server closed stdout unexpectedly.".to_owned(),
            ));
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        // Incoming response to one of our requests
        if msg.get("method").is_none()
            && let Some(id_val) = msg.get("id").and_then(Value::as_u64)
            && id_val == target_id
        {
            if let Some(err) = msg.get("error") {
                return Err(AgentError::Provider(format!("ACP error: {err}")));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }

        // Incoming notification or server-initiated request
        if let Some(method) = msg.get("method").and_then(Value::as_str) {
            match method {
                "session/update" => {
                    if let Some(params) = msg.get("params") {
                        handle_session_update(params, event_tx);
                    }
                }
                "session/request_permission" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_permission_request(
                            writer,
                            &req_id,
                            msg.get("params"),
                            event_tx,
                            permission_rx,
                        )?;
                    }
                }
                _ => {}
            }
        }
    }
}

fn handle_session_update(params: &Value, event_tx: &Sender<AgentEvent>) {
    let update = params.get("update").unwrap_or(params);
    let kind = update
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or("");

    match kind {
        "agent_message_chunk" | "agent_thought_chunk" => {
            if let Some(text) = update
                .pointer("/content/text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                let _ = event_tx.send(AgentEvent::AssistantDelta(text.to_owned()));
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
                let output = update
                    .pointer("/content/0/content/text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let _ = event_tx.send(AgentEvent::ToolFinished {
                    id,
                    name: title,
                    ok: status == "completed",
                    output,
                    file_diff: None,
                });
            }
        }
        _ => {}
    }
}

fn handle_permission_request(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
) -> Result<(), AgentError> {
    let title = params
        .and_then(|p| p.pointer("/toolCall/title"))
        .and_then(Value::as_str)
        .unwrap_or("External ACP action")
        .to_owned();
    let call_id = params
        .and_then(|p| p.pointer("/toolCall/toolCallId"))
        .and_then(Value::as_str)
        .unwrap_or("acp-perm")
        .to_owned();

    let _ = event_tx.send(AgentEvent::PermissionRequired {
        id: call_id,
        command: title,
    });
    let allowed = permission_rx.recv().unwrap_or(false);

    let option_id = params
        .and_then(|p| p.get("options"))
        .and_then(Value::as_array)
        .and_then(|opts| {
            opts.iter().find_map(|opt| {
                let kind = opt.get("kind").and_then(Value::as_str)?;
                let matches = if allowed {
                    kind.starts_with("allow")
                } else {
                    kind.starts_with("reject")
                };
                matches
                    .then(|| {
                        opt.get("optionId")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .flatten()
            })
        })
        .unwrap_or_else(|| {
            if allowed {
                "allow_once".to_owned()
            } else {
                "reject_once".to_owned()
            }
        });

    send_rpc_line(
        writer,
        &json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "outcome": {
                    "outcome": "selected",
                    "optionId": option_id
                }
            }
        }),
    )
}
