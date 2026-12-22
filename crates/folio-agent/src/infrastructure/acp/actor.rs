//! ACP session lifecycle actor (`initialize`, auth, config changes, prompt turns).

use std::io::BufReader;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::application::runtime::AgentEvent;
use folio_extensions::infrastructure::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpResolvedCommand, AcpServerCapabilities,
};

use super::session::{
    build_prompt_blocks, parse_server_capabilities, try_create_session, try_list_sessions,
};
use super::transport::{send_rpc_line, wait_for_response};
use super::{AcpSessionCommand, AcpSessionOptions, ActiveSessionWriter};

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn run_acp_actor(
    cmd: &AcpResolvedCommand,
    workspace_root: &Path,
    agent_name: &str,
    options: &AcpSessionOptions,
    cmd_rx: &Receiver<AcpSessionCommand>,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
    active_writer: &ActiveSessionWriter,
    child_pid: &Arc<AtomicU32>,
) {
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

    let mut child: Child = match process.spawn() {
        Ok(c) => c,
        Err(err) => {
            let _ = event_tx.send(AgentEvent::Error(format!(
                "Failed to spawn ACP server '{}': {err}",
                cmd.program.display()
            )));
            let _ = event_tx.send(AgentEvent::TurnFinished);
            return;
        }
    };
    child_pid.store(child.id(), Ordering::Relaxed);

    let Some(stdin) = child.stdin.take() else {
        let _ = event_tx.send(AgentEvent::Error("ACP stdin unavailable".to_owned()));
        return;
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = event_tx.send(AgentEvent::Error("ACP stdout unavailable".to_owned()));
        return;
    };

    let writer = Arc::new(Mutex::new(stdin));
    let next_id = AtomicU64::new(1);
    let mut reader = BufReader::new(stdout);

    let init_id = next_id.fetch_add(1, Ordering::Relaxed);
    if let Err(err) = send_rpc_line(
        &writer,
        &json!({
            "jsonrpc": "2.0",
            "id": init_id,
            "method": "initialize",
            "params": {
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": true, "writeTextFile": true },
                    "terminal": true,
                    "_meta": { "terminal-auth": true }
                },
                "clientInfo": { "name": "folio", "version": "0.1.0" }
            }
        }),
    ) {
        let _ = event_tx.send(AgentEvent::Error(err.to_string()));
        let _ = child.kill();
        return;
    }

    let init_resp = match wait_for_response(
        &mut reader,
        &writer,
        init_id,
        event_tx,
        permission_rx,
        cancelled,
    ) {
        Ok(resp) => resp,
        Err(err) => {
            let _ = event_tx.send(AgentEvent::Error(err.to_string()));
            let _ = child.kill();
            return;
        }
    };

    let auth_methods: Vec<AcpAuthMethod> = init_resp
        .get("authMethods")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let capabilities = parse_server_capabilities(&init_resp);

    let supports_auth_status = init_resp
        .get("agentCapabilities")
        .and_then(|c| c.get("auth"))
        .and_then(|a| a.get("status"))
        .is_some_and(|v| !v.is_null());

    let needs_auth_first = if supports_auth_status {
        let status_id = next_id.fetch_add(1, Ordering::Relaxed);
        if send_rpc_line(
            &writer,
            &json!({
                "jsonrpc": "2.0",
                "id": status_id,
                "method": "auth/status",
                "params": {}
            }),
        )
        .is_ok()
        {
            wait_for_response(
                &mut reader,
                &writer,
                status_id,
                event_tx,
                permission_rx,
                cancelled,
            )
            .is_ok_and(|resp| is_unauthenticated_auth_status(&resp))
        } else {
            false
        }
    } else {
        false
    };

    let mut session_id = if needs_auth_first {
        let _ = event_tx.send(AgentEvent::AcpAuthRequired {
            agent_name: agent_name.to_owned(),
            methods: auth_methods.clone(),
        });
        None
    } else {
        try_create_session(
            &mut reader,
            &writer,
            &next_id,
            workspace_root,
            agent_name,
            options,
            &auth_methods,
            &capabilities,
            event_tx,
            permission_rx,
            cancelled,
        )
    };
    update_active_writer(active_writer, session_id.as_deref(), &writer);
    if session_id.is_some() && capabilities.supports_list {
        try_list_sessions(
            &mut reader,
            &writer,
            &next_id,
            workspace_root,
            event_tx,
            permission_rx,
            cancelled,
        );
    }

    while let Ok(command) = cmd_rx.recv() {
        match command {
            AcpSessionCommand::Shutdown => {
                if capabilities.supports_close
                    && let Some(sid) = session_id.as_deref()
                {
                    let close_id = next_id.fetch_add(1, Ordering::Relaxed);
                    let _ = send_rpc_line(
                        &writer,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": close_id,
                            "method": "session/close",
                            "params": { "sessionId": sid }
                        }),
                    );
                }
                break;
            }
            AcpSessionCommand::Authenticate(method_id) => {
                let auth_id = next_id.fetch_add(1, Ordering::Relaxed);
                if let Err(err) = send_rpc_line(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": auth_id,
                        "method": "authenticate",
                        "params": { "methodId": method_id }
                    }),
                ) {
                    let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                    continue;
                }
                match wait_for_response(
                    &mut reader,
                    &writer,
                    auth_id,
                    event_tx,
                    permission_rx,
                    cancelled,
                ) {
                    Ok(_) => {
                        session_id = try_create_session(
                            &mut reader,
                            &writer,
                            &next_id,
                            workspace_root,
                            agent_name,
                            options,
                            &auth_methods,
                            &capabilities,
                            event_tx,
                            permission_rx,
                            cancelled,
                        );
                        update_active_writer(active_writer, session_id.as_deref(), &writer);
                    }
                    Err(err) => {
                        let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                    }
                }
            }
            AcpSessionCommand::Logout => {
                let logout_id = next_id.fetch_add(1, Ordering::Relaxed);
                if let Err(err) = send_rpc_line(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": logout_id,
                        "method": "logout",
                        "params": {}
                    }),
                ) {
                    let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                    continue;
                }
                match wait_for_response(
                    &mut reader,
                    &writer,
                    logout_id,
                    event_tx,
                    permission_rx,
                    cancelled,
                ) {
                    Ok(_) => {
                        session_id = None;
                        update_active_writer(active_writer, None, &writer);
                        let _ = event_tx.send(AgentEvent::AcpAuthRequired {
                            agent_name: agent_name.to_owned(),
                            methods: auth_methods.clone(),
                        });
                    }
                    Err(err) => {
                        let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                    }
                }
            }
            AcpSessionCommand::Fork => {
                if let Some(sid) = session_id.as_deref() {
                    let req_id = next_id.fetch_add(1, Ordering::Relaxed);
                    if send_rpc_line(
                        &writer,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "method": "session/fork",
                            "params": { "sessionId": sid }
                        }),
                    )
                    .is_ok()
                    {
                        match wait_for_response(
                            &mut reader,
                            &writer,
                            req_id,
                            event_tx,
                            permission_rx,
                            cancelled,
                        ) {
                            Ok(resp) => {
                                if let Some(new_sid) = resp
                                    .get("sessionId")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                                {
                                    session_id = Some(new_sid.clone());
                                    let _ = event_tx.send(AgentEvent::AcpForked {
                                        session_id: new_sid,
                                    });
                                }
                            }
                            Err(err) => {
                                let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                            }
                        }
                    }
                }
            }
            AcpSessionCommand::ListSessions => {
                if capabilities.supports_list {
                    try_list_sessions(
                        &mut reader,
                        &writer,
                        &next_id,
                        workspace_root,
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SetModel(model_id) => {
                if let Some(sid) = session_id.as_deref() {
                    send_session_config_rpc(
                        &mut reader,
                        &writer,
                        &next_id,
                        "session/set_model",
                        &json!({ "sessionId": sid, "modelId": model_id }),
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SetMode(mode_id) => {
                if let Some(sid) = session_id.as_deref() {
                    send_session_config_rpc(
                        &mut reader,
                        &writer,
                        &next_id,
                        "session/set_mode",
                        &json!({ "sessionId": sid, "modeId": mode_id }),
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SetConfigOption { config_id, value } => {
                if let Some(sid) = session_id.as_deref() {
                    send_session_config_rpc(
                        &mut reader,
                        &writer,
                        &next_id,
                        "session/set_config_option",
                        &json!({ "sessionId": sid, "configId": config_id, "value": value }),
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SendPrompt { text, attachments } => {
                if session_id.is_none() {
                    session_id = try_create_session(
                        &mut reader,
                        &writer,
                        &next_id,
                        workspace_root,
                        agent_name,
                        options,
                        &auth_methods,
                        &capabilities,
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
                let Some(sid) = session_id.as_deref() else {
                    let _ = event_tx.send(AgentEvent::TurnFinished);
                    continue;
                };
                let prompt_ok = send_prompt_turn(
                    &mut reader,
                    &writer,
                    &next_id,
                    sid,
                    &text,
                    &attachments,
                    agent_name,
                    &auth_methods,
                    &capabilities,
                    event_tx,
                    permission_rx,
                    cancelled,
                );
                if !prompt_ok {
                    session_id = None;
                    update_active_writer(active_writer, None, &writer);
                }
            }
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

fn update_active_writer(
    active_writer: &ActiveSessionWriter,
    session_id: Option<&str>,
    writer: &Arc<Mutex<ChildStdin>>,
) {
    if let Ok(mut guard) = active_writer.lock() {
        *guard = session_id.map(|sid| (sid.to_owned(), Arc::clone(writer)));
    }
}

#[expect(clippy::too_many_arguments)]
fn send_session_config_rpc(
    reader: &mut BufReader<ChildStdout>,
    writer: &Arc<Mutex<ChildStdin>>,
    next_id: &AtomicU64,
    method: &str,
    params: &Value,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) {
    let req_id = next_id.fetch_add(1, Ordering::Relaxed);
    let _ = send_rpc_line(
        writer,
        &json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
            "params": params
        }),
    );
    if let Ok(resp) = wait_for_response(reader, writer, req_id, event_tx, permission_rx, cancelled)
        && let Some(opts) = resp
            .get("configOptions")
            .and_then(|v| serde_json::from_value::<Vec<AcpConfigOption>>(v.clone()).ok())
    {
        let _ = event_tx.send(AgentEvent::AcpConfigOptionsUpdated(opts));
    }
}

pub(super) fn is_unauthenticated_auth_status(resp: &Value) -> bool {
    if resp.get("authenticated").and_then(Value::as_bool) == Some(false) {
        return true;
    }
    resp.get("state")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("unauthenticated"))
}

pub(super) fn is_acp_workspace_trust_error(err_msg: &str) -> bool {
    err_msg
        .to_ascii_lowercase()
        .contains("workspace trust required")
}

pub(super) fn is_acp_auth_error(err_msg: &str) -> bool {
    let lower = err_msg.to_ascii_lowercase();
    lower.contains("auth")
        || lower.contains("login")
        || lower.contains("sign in")
        || lower.contains("unauthorized")
        || lower.contains("credential")
        || lower.contains("401")
        || lower.contains("-32000")
}

#[expect(clippy::too_many_arguments)]
fn send_prompt_turn(
    reader: &mut BufReader<ChildStdout>,
    writer: &Arc<Mutex<ChildStdin>>,
    next_id: &AtomicU64,
    session_id: &str,
    text: &str,
    attachments: &[std::path::PathBuf],
    agent_name: &str,
    auth_methods: &[AcpAuthMethod],
    capabilities: &AcpServerCapabilities,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) -> bool {
    let prompt_blocks = build_prompt_blocks(text, attachments, capabilities);
    let prompt_id = next_id.fetch_add(1, Ordering::Relaxed);
    if let Err(err) = send_rpc_line(
        writer,
        &json!({
            "jsonrpc": "2.0",
            "id": prompt_id,
            "method": "session/prompt",
            "params": { "sessionId": session_id, "prompt": prompt_blocks }
        }),
    ) {
        let _ = event_tx.send(AgentEvent::Error(err.to_string()));
        let _ = event_tx.send(AgentEvent::TurnFinished);
        return true;
    }
    let mut keep_session = true;
    if let Err(err) = wait_for_response(reader, writer, prompt_id, event_tx, permission_rx, cancelled)
    {
        let msg = err.to_string();
        if is_acp_auth_error(&msg) {
            let _ = event_tx.send(AgentEvent::AcpAuthRequired {
                agent_name: agent_name.to_owned(),
                methods: auth_methods.to_vec(),
            });
            keep_session = false;
        } else {
            let _ = event_tx.send(AgentEvent::Error(msg));
        }
    }
    let _ = event_tx.send(AgentEvent::TurnFinished);
    keep_session
}

#[cfg(test)]
mod tests {
    use super::{is_acp_auth_error, is_unauthenticated_auth_status};
    use serde_json::json;

    #[test]
    fn detects_acp_authentication_errors() {
        assert!(is_acp_auth_error("Authentication required (-32000)"));
        assert!(is_acp_auth_error("401 Unauthorized: please sign in"));
        assert!(!is_acp_auth_error("File not found in workspace"));
        assert!(is_unauthenticated_auth_status(
            &json!({"state": "unauthenticated"})
        ));
        assert!(is_unauthenticated_auth_status(
            &json!({"authenticated": false})
        ));
        assert!(!is_unauthenticated_auth_status(
            &json!({"state": "authenticated"})
        ));
    }
}
