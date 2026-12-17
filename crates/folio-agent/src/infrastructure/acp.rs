//! Persistent JSON-RPC 2.0 Agent Client Protocol (ACP) client over `stdio`.
//!
//! Spawns an external ACP Server once per thread, performs `initialize` + `session/new`,
//! surfaces `authMethods` / `authenticate` when login is required, and keeps the session
//! alive across prompts.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::AgentError;
use crate::application::runtime::AgentEvent;
use folio_extensions::infrastructure::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpPlanEntry, AcpResolvedCommand,
    AcpServerCapabilities, AcpSessionSummary, AcpSlashCommand, AcpTierInfo,
};

/// Optional session-level configuration passed when spawning an ACP session.
#[derive(Debug, Clone, Default)]
pub struct AcpSessionOptions {
    /// Existing ACP `sessionId` to resume (`session/resume` / `session/load`).
    pub resume_session_id: Option<String>,
    /// Extra instructions appended via `_meta.antigravity.systemPrompt.append`.
    pub system_prompt_append: Option<String>,
    /// Additional workspace directories passed via `additionalDirectories`.
    pub additional_directories: Vec<PathBuf>,
    /// External MCP server definitions passed in `session/new` (`mcpServers`).
    pub mcp_servers: Vec<Value>,
    /// Whether to enable Antigravity `autoReview` in `_meta.antigravity`.
    pub auto_review: bool,
}

enum AcpSessionCommand {
    Authenticate(String),
    Logout,
    Fork,
    ListSessions,
    SetModel(String),
    SetMode(String),
    SetConfigOption {
        config_id: String,
        value: String,
    },
    SendPrompt {
        text: String,
        attachments: Vec<PathBuf>,
    },
    Shutdown,
}

type ActiveSessionWriter = Arc<Mutex<Option<(String, Arc<Mutex<ChildStdin>>)>>>;

/// Persistent handle to a live external ACP server subprocess and session.
pub struct AcpSessionHandle {
    cmd_tx: Sender<AcpSessionCommand>,
    /// Shared cancellation flag for an active prompt turn.
    pub cancelled: Arc<AtomicBool>,
    active_writer: ActiveSessionWriter,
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
        Self::spawn_with_options(
            cmd,
            workspace_root,
            agent_name,
            AcpSessionOptions::default(),
            event_tx,
            permission_rx,
        )
    }

    /// Spawns a persistent ACP session with custom resume/MCP/system-prompt options.
    #[must_use]
    pub fn spawn_with_options(
        cmd: AcpResolvedCommand,
        workspace_root: &Path,
        agent_name: impl Into<String>,
        options: AcpSessionOptions,
        event_tx: Sender<AgentEvent>,
        permission_rx: Receiver<bool>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancelled);
        let active_writer: ActiveSessionWriter = Arc::new(Mutex::new(None));
        let writer_clone = Arc::clone(&active_writer);
        let ws_root = workspace_root.to_path_buf();
        let name = agent_name.into();

        std::thread::spawn(move || {
            run_acp_actor(
                &cmd,
                &ws_root,
                &name,
                &options,
                &cmd_rx,
                &event_tx,
                &permission_rx,
                &cancel_clone,
                &writer_clone,
            );
        });

        Self {
            cmd_tx,
            cancelled,
            active_writer,
        }
    }

    /// Cancels the active prompt turn locally and sends `session/cancel` to the ACP server.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        if let Ok(guard) = self.active_writer.lock()
            && let Some((sid, writer)) = guard.as_ref()
        {
            let _ = send_rpc_line(
                writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/cancel",
                    "params": { "sessionId": sid }
                }),
            );
        }
    }

    /// Triggers `authenticate` with the selected `methodId` (e.g. `oauth-personal`).
    pub fn authenticate(&self, method_id: impl Into<String>) {
        let _ = self
            .cmd_tx
            .send(AcpSessionCommand::Authenticate(method_id.into()));
    }

    /// Logs out of the active ACP agent account via `logout`.
    pub fn logout(&self) {
        let _ = self.cmd_tx.send(AcpSessionCommand::Logout);
    }

    /// Forks the active ACP session into a new independent session via `session/fork`.
    pub fn fork(&self) {
        let _ = self.cmd_tx.send(AcpSessionCommand::Fork);
    }

    /// Lists remote ACP sessions for the current workspace via `session/list`.
    pub fn list_sessions(&self) {
        let _ = self.cmd_tx.send(AcpSessionCommand::ListSessions);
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
        self.send_prompt_with_attachments(prompt, Vec::new());
    }

    /// Sends a user prompt with optional attached files/images (`image` / `embeddedContext`).
    pub fn send_prompt_with_attachments(
        &self,
        prompt: impl Into<String>,
        attachments: Vec<PathBuf>,
    ) {
        self.cancelled.store(false, Ordering::Relaxed);
        let _ = self.cmd_tx.send(AcpSessionCommand::SendPrompt {
            text: prompt.into(),
            attachments,
        });
    }
}

impl Drop for AcpSessionHandle {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AcpSessionCommand::Shutdown);
    }
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
fn run_acp_actor(
    cmd: &AcpResolvedCommand,
    workspace_root: &Path,
    agent_name: &str,
    options: &AcpSessionOptions,
    cmd_rx: &Receiver<AcpSessionCommand>,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
    active_writer: &ActiveSessionWriter,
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
                    "fs": { "readTextFile": true, "writeTextFile": true },
                    "terminal": true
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
    let capabilities = parse_server_capabilities(&init_resp);

    // 2. Try session/resume (or session/load) if a persisted session ID exists, else session/new
    let mut session_id = try_create_session(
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
    if let Some(sid) = &session_id
        && let Ok(mut guard) = active_writer.lock()
    {
        *guard = Some((sid.clone(), Arc::clone(&writer)));
    }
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

    // 3. Command loop
    while let Ok(command) = cmd_rx.recv() {
        match command {
            AcpSessionCommand::Shutdown => {
                if capabilities.supports_close {
                    if let Some(sid) = session_id.as_deref() {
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
                        if let Some(sid) = &session_id
                            && let Ok(mut guard) = active_writer.lock()
                        {
                            *guard = Some((sid.clone(), Arc::clone(&writer)));
                        }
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
                        if let Ok(mut guard) = active_writer.lock() {
                            *guard = None;
                        }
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
                    if let Ok(resp) = wait_for_response(
                        &mut reader,
                        &writer,
                        req_id,
                        event_tx,
                        permission_rx,
                        cancelled,
                    ) && let Some(opts) = resp.get("configOptions").and_then(|v| {
                        serde_json::from_value::<Vec<AcpConfigOption>>(v.clone()).ok()
                    }) {
                        let _ = event_tx.send(AgentEvent::AcpConfigOptionsUpdated(opts));
                    }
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
                    if let Ok(resp) = wait_for_response(
                        &mut reader,
                        &writer,
                        req_id,
                        event_tx,
                        permission_rx,
                        cancelled,
                    ) && let Some(opts) = resp.get("configOptions").and_then(|v| {
                        serde_json::from_value::<Vec<AcpConfigOption>>(v.clone()).ok()
                    }) {
                        let _ = event_tx.send(AgentEvent::AcpConfigOptionsUpdated(opts));
                    }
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
                    if let Ok(resp) = wait_for_response(
                        &mut reader,
                        &writer,
                        req_id,
                        event_tx,
                        permission_rx,
                        cancelled,
                    ) && let Some(opts) = resp.get("configOptions").and_then(|v| {
                        serde_json::from_value::<Vec<AcpConfigOption>>(v.clone()).ok()
                    }) {
                        let _ = event_tx.send(AgentEvent::AcpConfigOptionsUpdated(opts));
                    }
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
                let prompt_blocks = build_prompt_blocks(&text, &attachments, &capabilities);
                let prompt_id = next_id.fetch_add(1, Ordering::Relaxed);
                if let Err(err) = send_rpc_line(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": prompt_id,
                        "method": "session/prompt",
                        "params": {
                            "sessionId": sid,
                            "prompt": prompt_blocks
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

fn parse_server_capabilities(init_resp: &Value) -> AcpServerCapabilities {
    let ac = init_resp.get("agentCapabilities");
    let has = |path: &str| {
        ac.and_then(|v| v.pointer(path))
            .is_some_and(|v| !v.is_null() && v.as_bool() != Some(false))
    };
    AcpServerCapabilities {
        supports_logout: has("/auth/logout"),
        supports_resume: has("/sessionCapabilities/resume") || has("/session_capabilities/resume"),
        supports_load: has("/loadSession")
            || has("/load_session")
            || has("/sessionCapabilities/load")
            || has("/session_capabilities/load"),
        supports_fork: has("/sessionCapabilities/fork") || has("/session_capabilities/fork"),
        supports_close: has("/sessionCapabilities/close") || has("/session_capabilities/close"),
        supports_list: has("/sessionCapabilities/list") || has("/session_capabilities/list"),
        supports_image: has("/promptCapabilities/image"),
        supports_audio: has("/promptCapabilities/audio"),
        supports_embedded_context: has("/promptCapabilities/embeddedContext"),
        supports_additional_dirs: has("/sessionCapabilities/additionalDirectories")
            || has("/session_capabilities/additionalDirectories"),
        supports_system_prompt_append: has("/_meta/antigravity/systemPrompt/append"),
        supports_auto_review: has("/_meta/antigravity/autoReview"),
    }
}

#[expect(clippy::similar_names)]
fn emit_session_ready(
    resp: &Value,
    fallback_sid: Option<&str>,
    capabilities: &AcpServerCapabilities,
    event_tx: &Sender<AgentEvent>,
) -> Option<String> {
    let sid = resp
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| fallback_sid.map(str::to_owned));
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
    let tier: Option<AcpTierInfo> = resp
        .pointer("/_meta/antigravity/tier")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    if let Some(id) = &sid {
        let _ = event_tx.send(AgentEvent::AcpReady {
            session_id: id.clone(),
            models,
            current_model_id,
            modes,
            current_mode_id,
            config_options,
            tier,
            capabilities: capabilities.clone(),
        });
    }
    sid
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
fn try_create_session(
    reader: &mut BufReader<std::process::ChildStdout>,
    writer: &Arc<Mutex<ChildStdin>>,
    next_id: &AtomicU64,
    workspace_root: &Path,
    agent_name: &str,
    options: &AcpSessionOptions,
    auth_methods: &[AcpAuthMethod],
    capabilities: &AcpServerCapabilities,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) -> Option<String> {
    // Try resuming an existing session first if a persisted session ID is available.
    if let Some(resume_sid) = options.resume_session_id.as_deref() {
        let method = if capabilities.supports_resume {
            Some("session/resume")
        } else if capabilities.supports_load {
            Some("session/load")
        } else {
            None
        };
        if let Some(m) = method {
            let resume_id = next_id.fetch_add(1, Ordering::Relaxed);
            if send_rpc_line(
                writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": resume_id,
                    "method": m,
                    "params": {
                        "sessionId": resume_sid,
                        "cwd": workspace_root.to_string_lossy(),
                        "mcpServers": options.mcp_servers
                    }
                }),
            )
            .is_ok()
            {
                if let Ok(resp) = wait_for_response(
                    reader,
                    writer,
                    resume_id,
                    event_tx,
                    permission_rx,
                    cancelled,
                ) {
                    return emit_session_ready(&resp, Some(resume_sid), capabilities, event_tx);
                }
            }
        }
    }

    let mut params = Map::new();
    params.insert(
        "cwd".to_owned(),
        Value::String(workspace_root.to_string_lossy().into_owned()),
    );
    params.insert(
        "mcpServers".to_owned(),
        Value::Array(options.mcp_servers.clone()),
    );
    if capabilities.supports_additional_dirs && !options.additional_directories.is_empty() {
        params.insert(
            "additionalDirectories".to_owned(),
            Value::Array(
                options
                    .additional_directories
                    .iter()
                    .map(|p| Value::String(p.to_string_lossy().into_owned()))
                    .collect(),
            ),
        );
    }
    let mut antigravity_meta = Map::new();
    if capabilities.supports_system_prompt_append
        && let Some(append) = options.system_prompt_append.as_deref()
    {
        antigravity_meta.insert("systemPrompt".to_owned(), json!({ "append": append }));
    }
    if capabilities.supports_auto_review && options.auto_review {
        antigravity_meta.insert("autoReview".to_owned(), Value::Bool(true));
    }
    if !antigravity_meta.is_empty() {
        params.insert(
            "_meta".to_owned(),
            json!({ "antigravity": Value::Object(antigravity_meta) }),
        );
    }

    let sess_req_id = next_id.fetch_add(1, Ordering::Relaxed);
    if let Err(err) = send_rpc_line(
        writer,
        &json!({
            "jsonrpc": "2.0",
            "id": sess_req_id,
            "method": "session/new",
            "params": Value::Object(params)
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
        Ok(resp) => emit_session_ready(&resp, None, capabilities, event_tx),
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

fn build_prompt_blocks(
    text: &str,
    attachments: &[PathBuf],
    capabilities: &AcpServerCapabilities,
) -> Vec<Value> {
    let mut blocks = Vec::new();
    for path in attachments {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let mime = match ext.as_deref() {
            Some("png") => Some("image/png"),
            Some("jpg" | "jpeg") => Some("image/jpeg"),
            Some("webp") => Some("image/webp"),
            Some("gif") => Some("image/gif"),
            _ => None,
        };
        if let Some(mime_type) = mime {
            if capabilities.supports_image {
                if let Ok(bytes) = std::fs::read(path) {
                    if bytes.len() <= 10 * 1024 * 1024 {
                        blocks.push(json!({
                            "type": "image",
                            "data": encode_base64(&bytes),
                            "mimeType": mime_type
                        }));
                        continue;
                    }
                }
            }
        }
        let audio_mime = match ext.as_deref() {
            Some("wav") => Some("audio/wav"),
            Some("mp3") => Some("audio/mpeg"),
            Some("ogg") => Some("audio/ogg"),
            Some("flac") => Some("audio/flac"),
            Some("m4a") => Some("audio/mp4"),
            Some("webm") => Some("audio/webm"),
            _ => None,
        };
        if let Some(mime_type) = audio_mime
            && capabilities.supports_audio
            && let Ok(bytes) = std::fs::read(path)
            && bytes.len() <= 15 * 1024 * 1024
        {
            blocks.push(json!({
                "type": "audio",
                "data": encode_base64(&bytes),
                "mimeType": mime_type
            }));
            continue;
        }
        if capabilities.supports_embedded_context {
            if let Ok(content) = std::fs::read_to_string(path) {
                let capped: String = content.chars().take(65_536).collect();
                blocks.push(json!({
                    "type": "resource",
                    "resource": {
                        "uri": format!("file://{}", path.to_string_lossy()),
                        "mimeType": "text/plain",
                        "text": capped
                    }
                }));
            }
        }
    }
    blocks.push(json!({ "type": "text", "text": text }));
    blocks
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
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
                "fs/read_text_file" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_fs_read(writer, &req_id, msg.get("params"))?;
                    }
                }
                "fs/write_text_file" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_fs_write(writer, &req_id, msg.get("params"))?;
                    }
                }
                "terminal/create" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_terminal_create(writer, &req_id, msg.get("params"))?;
                    }
                }
                "terminal/output" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_terminal_output(writer, &req_id, msg.get("params"))?;
                    }
                }
                "terminal/wait_for_exit" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_terminal_wait(writer, &req_id, msg.get("params"))?;
                    }
                }
                "terminal/kill" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_terminal_kill(writer, &req_id, msg.get("params"))?;
                    }
                }
                "terminal/release" => {
                    if let Some(req_id) = msg.get("id").cloned() {
                        handle_terminal_release(writer, &req_id, msg.get("params"))?;
                    }
                }
                _ => {}
            }
        }
    }
}

#[expect(clippy::too_many_lines)]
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
        "user_message_chunk" => {
            if let Some(text) = update
                .pointer("/content/text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                let _ = event_tx.send(AgentEvent::AcpUserDelta(text.to_owned()));
            }
        }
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

fn try_list_sessions(
    reader: &mut BufReader<std::process::ChildStdout>,
    writer: &Arc<Mutex<ChildStdin>>,
    next_id: &AtomicU64,
    workspace_root: &Path,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) {
    let list_id = next_id.fetch_add(1, Ordering::Relaxed);
    if send_rpc_line(
        writer,
        &json!({
            "jsonrpc": "2.0",
            "id": list_id,
            "method": "session/list",
            "params": { "cwd": workspace_root.to_string_lossy() }
        }),
    )
    .is_ok()
        && let Ok(resp) =
            wait_for_response(reader, writer, list_id, event_tx, permission_rx, cancelled)
        && let Some(sessions) = resp
            .get("sessions")
            .and_then(|v| serde_json::from_value::<Vec<AcpSessionSummary>>(v.clone()).ok())
    {
        let _ = event_tx.send(AgentEvent::AcpSessionsListed(sessions));
    }
}

fn handle_fs_read(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let path = params
        .and_then(|p| p.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let payload = match std::fs::read_to_string(path) {
        Ok(content) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "content": content }
        }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32000, "message": format!("Failed to read {path}: {err}") }
        }),
    };
    send_rpc_line(writer, &payload)
}

struct AcpTerminalEntry {
    child: Child,
    output: Arc<Mutex<Vec<u8>>>,
    exit_code: Option<i32>,
}

thread_local! {
    static ACP_TERMINALS: RefCell<HashMap<String, AcpTerminalEntry>> = RefCell::new(HashMap::new());
    static NEXT_TERM_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

fn handle_terminal_create(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let command = params
        .and_then(|p| p.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let args: Vec<String> = params
        .and_then(|p| p.get("args"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let cwd = params.and_then(|p| p.get("cwd")).and_then(Value::as_str);

    let mut cmd = Command::new(command);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd.filter(|d| !d.is_empty()) {
        cmd.current_dir(dir);
    }
    if let Some(envs) = params.and_then(|p| p.get("env")).and_then(Value::as_array) {
        for item in envs {
            if let (Some(k), Some(v)) = (
                item.get("name").and_then(Value::as_str),
                item.get("value").and_then(Value::as_str),
            ) {
                cmd.env(k, v);
            }
        }
    }

    let payload = match cmd.spawn() {
        Ok(mut child) => {
            let buf = Arc::new(Mutex::new(Vec::new()));
            if let Some(mut out) = child.stdout.take() {
                let b = Arc::clone(&buf);
                std::thread::spawn(move || {
                    let mut tmp = [0_u8; 4096];
                    while let Ok(n) = out.read(&mut tmp) {
                        if n == 0 {
                            break;
                        }
                        if let Ok(mut g) = b.lock() {
                            g.extend_from_slice(&tmp[..n]);
                        }
                    }
                });
            }
            if let Some(mut err_out) = child.stderr.take() {
                let b = Arc::clone(&buf);
                std::thread::spawn(move || {
                    let mut tmp = [0_u8; 4096];
                    while let Ok(n) = err_out.read(&mut tmp) {
                        if n == 0 {
                            break;
                        }
                        if let Ok(mut g) = b.lock() {
                            g.extend_from_slice(&tmp[..n]);
                        }
                    }
                });
            }
            let tid = NEXT_TERM_ID.with(|c| {
                let v = c.get();
                c.set(v + 1);
                format!("folio-term-{v}")
            });
            ACP_TERMINALS.with(|m| {
                m.borrow_mut().insert(
                    tid.clone(),
                    AcpTerminalEntry {
                        child,
                        output: buf,
                        exit_code: None,
                    },
                );
            });
            json!({ "jsonrpc": "2.0", "id": req_id, "result": { "terminalId": tid } })
        }
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32000, "message": format!("Failed to spawn {command}: {err}") }
        }),
    };
    send_rpc_line(writer, &payload)
}

fn handle_terminal_output(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let tid = params
        .and_then(|p| p.get("terminalId"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let result = ACP_TERMINALS.with(|m| {
        let mut map = m.borrow_mut();
        if let Some(entry) = map.get_mut(tid) {
            if entry.exit_code.is_none()
                && let Ok(Some(status)) = entry.child.try_wait()
            {
                entry.exit_code = Some(status.code().unwrap_or(-1));
            }
            let text = entry
                .output
                .lock()
                .map(|g| String::from_utf8_lossy(&g).into_owned())
                .unwrap_or_default();
            let exit_status = entry.exit_code.map(|code| json!({ "exitCode": code }));
            json!({
                "output": text,
                "truncated": false,
                "exitStatus": exit_status
            })
        } else {
            json!({ "output": "", "truncated": false })
        }
    });
    send_rpc_line(
        writer,
        &json!({ "jsonrpc": "2.0", "id": req_id, "result": result }),
    )
}

fn handle_terminal_wait(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let tid = params
        .and_then(|p| p.get("terminalId"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let code = ACP_TERMINALS.with(|m| {
        let mut map = m.borrow_mut();
        if let Some(entry) = map.get_mut(tid) {
            if let Some(c) = entry.exit_code {
                return c;
            }
            let c = entry.child.wait().map_or(-1, |s| s.code().unwrap_or(-1));
            entry.exit_code = Some(c);
            c
        } else {
            -1
        }
    });
    send_rpc_line(
        writer,
        &json!({ "jsonrpc": "2.0", "id": req_id, "result": { "exitCode": code } }),
    )
}

fn handle_terminal_kill(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let tid = params
        .and_then(|p| p.get("terminalId"))
        .and_then(Value::as_str)
        .unwrap_or("");
    ACP_TERMINALS.with(|m| {
        if let Some(entry) = m.borrow_mut().get_mut(tid) {
            let _ = entry.child.kill();
        }
    });
    send_rpc_line(
        writer,
        &json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }),
    )
}

fn handle_terminal_release(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let tid = params
        .and_then(|p| p.get("terminalId"))
        .and_then(Value::as_str)
        .unwrap_or("");
    ACP_TERMINALS.with(|m| {
        if let Some(mut entry) = m.borrow_mut().remove(tid) {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }
    });
    send_rpc_line(
        writer,
        &json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }),
    )
}

fn handle_fs_write(
    writer: &Arc<Mutex<ChildStdin>>,
    req_id: &Value,
    params: Option<&Value>,
) -> Result<(), AgentError> {
    let path = params
        .and_then(|p| p.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let content = params
        .and_then(|p| p.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let payload = match std::fs::write(path, content) {
        Ok(()) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {}
        }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32000, "message": format!("Failed to write {path}: {err}") }
        }),
    };
    send_rpc_line(writer, &payload)
}
