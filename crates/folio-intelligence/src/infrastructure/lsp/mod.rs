//! Lightweight JSON-RPC 2.0 Language Server Protocol (LSP) client over `stdio`.
//!
//! Speaks standard `Content-Length` framed LSP messages, sends `initialize`,
//! `textDocument/didOpen`, `textDocument/didChange`, and `textDocument/didSave`,
//! and forwards `textDocument/publishDiagnostics` events to the UI thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use folio_extensions::infrastructure::lsp_registry::LspResolvedCommand;

mod actor;
use actor::{path_to_file_uri, run_lsp_actor};

/// Single diagnostic emitted by an LSP server via `textDocument/publishDiagnostics`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspDiagnosticItem {
    /// 1-based start line number.
    pub line: u32,
    /// 1-based start column number.
    pub col: u32,
    /// 1-based end line number.
    pub end_line: u32,
    /// 1-based end column number.
    pub end_col: u32,
    /// LSP severity (`1` = Error, `2` = Warning, `3` = Information, `4` = Hint).
    pub severity: u8,
    /// Diagnostic message text.
    pub message: String,
}

/// Events emitted by a running LSP server thread.
#[derive(Debug, Clone)]
pub enum LspEvent {
    /// Diagnostics published for a document path.
    Diagnostics {
        /// Server package name (e.g. `tinymist`, `marksman`, `rust-analyzer`).
        server: String,
        /// File path decoded from `uri`.
        path: PathBuf,
        /// Parsed diagnostic items.
        items: Vec<LspDiagnosticItem>,
    },
}

enum LspCommand {
    DidOpen {
        path: PathBuf,
        language_id: String,
        text: String,
    },
    DidChange {
        path: PathBuf,
        version: i32,
        text: String,
    },
    DidSave {
        path: PathBuf,
    },
    Request {
        method: &'static str,
        params: Value,
        reply_tx: Sender<Option<Value>>,
    },
    Shutdown,
}

type PendingMap = Arc<Mutex<HashMap<u64, Sender<Option<Value>>>>>;

/// Persistent, cloneable handle to a running LSP server process.
#[derive(Clone)]
pub struct LspClientHandle {
    cmd_tx: Sender<LspCommand>,
    semantic_legend: Arc<Mutex<Option<Value>>>,
}

impl LspClientHandle {
    /// Spawns an LSP server in `workspace_root` and performs the `initialize` handshake.
    #[must_use]
    pub fn spawn(
        cmd: LspResolvedCommand,
        workspace_root: &Path,
        event_tx: Sender<LspEvent>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let semantic_legend = Arc::new(Mutex::new(None));
        let legend_clone = Arc::clone(&semantic_legend);
        let ws_root = workspace_root.to_path_buf();
        std::thread::spawn(move || {
            run_lsp_actor(&cmd, &ws_root, &cmd_rx, &event_tx, &legend_clone);
        });
        Self {
            cmd_tx,
            semantic_legend,
        }
    }

    /// Notifies the LSP server that a document was opened.
    pub fn did_open(&self, path: PathBuf, language_id: impl Into<String>, text: impl Into<String>) {
        let _ = self.cmd_tx.send(LspCommand::DidOpen {
            path,
            language_id: language_id.into(),
            text: text.into(),
        });
    }

    /// Notifies the LSP server of full-document text changes.
    pub fn did_change(&self, path: PathBuf, version: i32, text: impl Into<String>) {
        let _ = self.cmd_tx.send(LspCommand::DidChange {
            path,
            version,
            text: text.into(),
        });
    }

    /// Notifies the LSP server that a document was saved.
    pub fn did_save(&self, path: PathBuf) {
        let _ = self.cmd_tx.send(LspCommand::DidSave { path });
    }

    /// Requests clean LSP `shutdown` + `exit`.
    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(LspCommand::Shutdown);
    }

    /// Sends a synchronous JSON-RPC request and waits up to `timeout` for the `result` value.
    #[must_use]
    pub fn request(&self, method: &'static str, params: Value, timeout: Duration) -> Option<Value> {
        let (tx, rx) = mpsc::channel();
        self.cmd_tx
            .send(LspCommand::Request {
                method,
                params,
                reply_tx: tx,
            })
            .ok()?;
        rx.recv_timeout(timeout).ok().flatten()
    }

    /// Requests `textDocument/completion` at 0-based `(line, character)`.
    #[must_use]
    pub fn completion(&self, path: &Path, line: u32, character: u32) -> Option<Value> {
        self.request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": path_to_file_uri(path) },
                "position": { "line": line, "character": character }
            }),
            Duration::from_millis(1500),
        )
    }

    /// Requests `textDocument/hover` at 0-based `(line, character)`.
    #[must_use]
    pub fn hover(&self, path: &Path, line: u32, character: u32) -> Option<Value> {
        self.request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": path_to_file_uri(path) },
                "position": { "line": line, "character": character }
            }),
            Duration::from_millis(1500),
        )
    }

    /// Requests `textDocument/definition` at 0-based `(line, character)`.
    #[must_use]
    pub fn definition(&self, path: &Path, line: u32, character: u32) -> Option<Value> {
        self.request(
            "textDocument/definition",
            json!({
                "textDocument": { "uri": path_to_file_uri(path) },
                "position": { "line": line, "character": character }
            }),
            Duration::from_millis(1500),
        )
    }

    /// Requests `textDocument/formatting` with `tab_size` spaces.
    #[must_use]
    pub fn formatting(&self, path: &Path, tab_size: u8) -> Option<Value> {
        self.request(
            "textDocument/formatting",
            json!({
                "textDocument": { "uri": path_to_file_uri(path) },
                "options": { "tabSize": tab_size, "insertSpaces": true }
            }),
            Duration::from_millis(2500),
        )
    }

    /// Returns the `semanticTokensProvider.legend` JSON advertised during `initialize`.
    #[must_use]
    pub fn semantic_tokens_legend(&self) -> Option<Value> {
        self.semantic_legend.lock().ok().and_then(|g| g.clone())
    }

    /// Requests `textDocument/semanticTokens/range` (falling back to `/full` if unsupported).
    #[must_use]
    pub fn semantic_tokens_range(
        &self,
        path: &Path,
        start_line: u32,
        start_char: u32,
        end_line: u32,
        end_char: u32,
    ) -> Option<Value> {
        let uri = path_to_file_uri(path);
        self.request(
            "textDocument/semanticTokens/range",
            json!({
                "textDocument": { "uri": uri },
                "range": {
                    "start": { "line": start_line, "character": start_char },
                    "end": { "line": end_line, "character": end_char }
                }
            }),
            Duration::from_millis(1500),
        )
        .or_else(|| {
            self.request(
                "textDocument/semanticTokens/full",
                json!({ "textDocument": { "uri": uri } }),
                Duration::from_millis(1500),
            )
        })
    }
}

