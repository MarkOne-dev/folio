//! Persistent JSON-RPC 2.0 Agent Client Protocol (ACP) client over `stdio`.
//!
//! Spawns an external ACP Server once per thread, performs `initialize` + `session/new`,
//! surfaces `authMethods` / `authenticate` when login is required, and keeps the session
//! alive across prompts.

mod actor;
mod host_tools;
mod session;
mod transport;
mod updates;

use std::path::{Path, PathBuf};
use std::process::ChildStdin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::application::runtime::AgentEvent;
use folio_extensions::infrastructure::acp_registry::AcpResolvedCommand;

use self::actor::run_acp_actor;
use self::transport::send_rpc_line;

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

pub(super) enum AcpSessionCommand {
    Authenticate(String),
    Logout,
    Fork,
    ListSessions,
    SetModel(String),
    SetMode(String),
    SetConfigOption { config_id: String, value: String },
    SendPrompt {
        text: String,
        attachments: Vec<PathBuf>,
    },
    Shutdown,
}

pub(super) type ActiveSessionWriter = Arc<Mutex<Option<(String, Arc<Mutex<ChildStdin>>)>>>;

/// Persistent handle to a live external ACP server subprocess and session.
pub struct AcpSessionHandle {
    cmd_tx: Sender<AcpSessionCommand>,
    /// Shared cancellation flag for an active prompt turn.
    pub cancelled: Arc<AtomicBool>,
    active_writer: ActiveSessionWriter,
    child_pid: Arc<AtomicU32>,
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
        let child_pid = Arc::new(AtomicU32::new(0));
        let pid_clone = Arc::clone(&child_pid);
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
                &pid_clone,
            );
        });

        Self {
            cmd_tx,
            cancelled,
            active_writer,
            child_pid,
        }
    }

    /// Aborts the ACP subprocess (e.g. if OAuth/handshake hangs after closing the browser).
    pub fn abort(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        let pid = self.child_pid.swap(0, Ordering::Relaxed);
        if pid > 0 {
            #[cfg(unix)]
            {
                let _ = std::process::Command::new("kill")
                    .args(["-TERM", &pid.to_string()])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt as _;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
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
        self.abort();
    }
}
