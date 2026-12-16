//! Persistent JSON-RPC 2.0 Agent Client Protocol (ACP) client over `stdio`.
//!
//! Spawns an external ACP Server once per thread, performs `initialize` + `session/new`,
//! surfaces `authMethods` / `authenticate` when login is required, and keeps the session
//! alive across prompts.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::AgentError;
use crate::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpResolvedCommand, AcpSlashCommand,
};
use crate::runtime::AgentEvent;

enum AcpSessionCommand {
    Authenticate(String),
    Logout,
    SetModel(String),
    SetMode(String),
    SetConfigOption { config_id: String, value: String },
    SendPrompt(String),
    Shutdown,
}

/// Persistent handle to a live external ACP server subprocess and session.
pub struct AcpSessionHandle {
    cmd_tx: Sender<AcpSessionCommand>,
    /// Shared cancellation flag for an active prompt turn.
    pub cancelled: Arc<AtomicBool>,
}

impl AcpSessionHandle {
    /// Spawns a persistent ACP session in `workspace_root` and starts handshake immediately.
    #[must_use]
    pub fn spawn(
        cmd: AcpResolvedCommand,
        workspace_root: &Path,
        agent_name: impl Into<String>,
        event_tx: Sender<AgentEvent>,
        permission_rx: Receiver<bool>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancelled);
        let ws_root = workspace_root.to_path_buf();
        let name = agent_name.into();

        std::thread::spawn(move || {
            run_acp_actor(
                &cmd,
                &ws_root,
                &name,
                &cmd_rx,
                &event_tx,
                &permission_rx,
                &cancel_clone,
            );
        });

        Self { cmd_tx, cancelled }
    }

    /// Triggers `authenticate` with the selected `methodId` (e.g. `oauth-personal`).
    pub fn authenticate(&self, method_id: impl Into<String>) {
        let _ = self
            .cmd_tx
            .send(AcpSessionCommand::Authenticate(method_id.into()));
    }

    /// Logs out of the active ACP agent account via `auth/logout`.
    pub fn logout(&self) {
        let _ = self.cmd_tx.send(AcpSessionCommand::Logout);
    }

    /// Switches the active ACP model via `session/set_model`.
    pub fn set_model(&self, model_id: impl Into<String>) {
        let _ = self
            .cmd_tx
            .send(AcpSessionCommand::SetModel(model_id.into()));
    }

    /// Switches the active ACP mode via `session/set_mode`.
    pub fn set_mode(&self, mode_id: impl Into<String>) {
        let _ = self.cmd_tx.send(AcpSessionCommand::SetMode(mode_id.into()));
    }

    /// Sets a dynamic ACP config option (`session/set_config_option`).
    pub fn set_config_option(&self, config_id: impl Into<String>, value: impl Into<String>) {
        let _ = self.cmd_tx.send(AcpSessionCommand::SetConfigOption {
            config_id: config_id.into(),
            value: value.into(),
        });
    }

    /// Sends a user prompt on the active ACP session.
    pub fn send_prompt(&self, prompt: impl Into<String>) {
        self.cancelled.store(false, Ordering::Relaxed);
        let _ = self
            .cmd_tx
            .send(AcpSessionCommand::SendPrompt(prompt.into()));
    }
}

impl Drop for AcpSessionHandle {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AcpSessionCommand::Shutdown);
    }
}

#[expect(clippy::too_many_lines)]
fn run_acp_actor(
    cmd: &AcpResolvedCommand,
    workspace_root: &Path,
    agent_name: &str,
    cmd_rx: &Receiver<AcpSessionCommand>,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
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

    // 1. initialize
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
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false
                },
                "clientInfo": {
                    "name": "folio",
                    "version": "0.1.0"
                }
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
    let supports_logout = init_resp
        .pointer("/agentCapabilities/auth/logout")
        .is_some_and(|v| !v.is_null());

    // 2. Try session/new immediately
    let mut session_id = try_create_session(
        &mut reader,
        &writer,
        &next_id,
        workspace_root,
        agent_name,
        &auth_methods,
        supports_logout,
        event_tx,
        permission_rx,
        cancelled,
    );

    // 3. Command loop
    while let Ok(command) = cmd_rx.recv() {
        match command {
            AcpSessionCommand::Shutdown => break,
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
                            &auth_methods,
                            supports_logout,
                            event_tx,
                            permission_rx,
                            cancelled,
                        );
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
                        "method": "auth/logout",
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
            AcpSessionCommand::SetModel(model_id) => {
                if let Some(sid) = session_id.as_deref() {
                    let req_id = next_id.fetch_add(1, Ordering::Relaxed);
                    let _ = send_rpc_line(
                        &writer,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "method": "session/set_model",
                            "params": { "sessionId": sid, "modelId": model_id }
                        }),
                    );
                    let _ = wait_for_response(
                        &mut reader,
                        &writer,
                        req_id,
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SetMode(mode_id) => {
                if let Some(sid) = session_id.as_deref() {
                    let req_id = next_id.fetch_add(1, Ordering::Relaxed);
                    let _ = send_rpc_line(
                        &writer,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "method": "session/set_mode",
                            "params": { "sessionId": sid, "modeId": mode_id }
                        }),
                    );
                    let _ = wait_for_response(
                        &mut reader,
                        &writer,
                        req_id,
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SetConfigOption { config_id, value } => {
                if let Some(sid) = session_id.as_deref() {
                    let req_id = next_id.fetch_add(1, Ordering::Relaxed);
                    let _ = send_rpc_line(
                        &writer,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "method": "session/set_config_option",
                            "params": {
                                "sessionId": sid,
                                "configId": config_id,
                                "value": value
                            }
                        }),
                    );
                    let _ = wait_for_response(
                        &mut reader,
                        &writer,
                        req_id,
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
            }
            AcpSessionCommand::SendPrompt(prompt) => {
                if session_id.is_none() {
                    session_id = try_create_session(
                        &mut reader,
                        &writer,
                        &next_id,
                        workspace_root,
                        agent_name,
                        &auth_methods,
                        supports_logout,
                        event_tx,
                        permission_rx,
                        cancelled,
                    );
                }
                let Some(sid) = session_id.as_deref() else {
                    let _ = event_tx.send(AgentEvent::TurnFinished);
                    continue;
                };
                let prompt_id = next_id.fetch_add(1, Ordering::Relaxed);
                if let Err(err) = send_rpc_line(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": prompt_id,
                        "method": "session/prompt",
                        "params": {
                            "sessionId": sid,
                            "prompt": [{ "type": "text", "text": prompt }]
                        }
                    }),
                ) {
                    let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                    let _ = event_tx.send(AgentEvent::TurnFinished);
                    continue;
                }
                if let Err(err) = wait_for_response(
                    &mut reader,
                    &writer,
                    prompt_id,
                    event_tx,
                    permission_rx,
                    cancelled,
                ) {
                    let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                }
                let _ = event_tx.send(AgentEvent::TurnFinished);
            }
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

#[expect(clippy::too_many_arguments, clippy::similar_names)]
fn try_create_session(
    reader: &mut BufReader<std::process::ChildStdout>,
    writer: &Arc<Mutex<ChildStdin>>,
    next_id: &AtomicU64,
    workspace_root: &Path,
    agent_name: &str,
    auth_methods: &[AcpAuthMethod],
    supports_logout: bool,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) -> Option<String> {
    let sess_req_id = next_id.fetch_add(1, Ordering::Relaxed);
    if let Err(err) = send_rpc_line(
        writer,
        &json!({
            "jsonrpc": "2.0",
            "id": sess_req_id,
            "method": "session/new",
            "params": {
                "cwd": workspace_root.to_string_lossy(),
                "mcpServers": []
            }
        }),
    ) {
        let _ = event_tx.send(AgentEvent::Error(err.to_string()));
        return None;
    }

    match wait_for_response(
        reader,
        writer,
        sess_req_id,
        event_tx,
        permission_rx,
        cancelled,
    ) {
        Ok(resp) => {
            let sid = resp
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let models: Vec<AcpModelInfo> = resp
                .pointer("/models/availableModels")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let current_model_id = resp
                .pointer("/models/currentModelId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let modes: Vec<AcpModeInfo> = resp
                .pointer("/modes/availableModes")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let current_mode_id = resp
                .pointer("/modes/currentModeId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let config_options: Vec<AcpConfigOption> = resp
                .get("configOptions")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            if let Some(id) = &sid {
                let _ = event_tx.send(AgentEvent::AcpReady {
                    session_id: id.clone(),
                    models,
                    current_model_id,
                    modes,
                    current_mode_id,
                    config_options,
                    supports_logout,
                });
            }
            sid
        }
        Err(err) => {
            if auth_methods.is_empty() {
                let _ = event_tx.send(AgentEvent::Error(err.to_string()));
            } else {
                let _ = event_tx.send(AgentEvent::AcpAuthRequired {
                    agent_name: agent_name.to_owned(),
                    methods: auth_methods.to_vec(),
                });
            }
            None
        }
    }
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

        if msg.get("method").is_none()
            && let Some(id_val) = msg.get("id").and_then(Value::as_u64)
            && id_val == target_id
        {
            if let Some(err) = msg.get("error") {
                return Err(AgentError::Provider(format!("ACP error: {err}")));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }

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
        "agent_message_chunk" => {
            if let Some(text) = update
                .pointer("/content/text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                let _ = event_tx.send(AgentEvent::AssistantDelta(text.to_owned()));
            }
        }
        "agent_thought_chunk" => {
            if let Some(text) = update
                .pointer("/content/text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                let _ = event_tx.send(AgentEvent::ThoughtDelta(text.to_owned()));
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
