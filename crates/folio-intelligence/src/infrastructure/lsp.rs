//! Lightweight JSON-RPC 2.0 Language Server Protocol (LSP) client over `stdio`.
//!
//! Speaks standard `Content-Length` framed LSP messages, sends `initialize`,
//! `textDocument/didOpen`, `textDocument/didChange`, and `textDocument/didSave`,
//! and forwards `textDocument/publishDiagnostics` events to the UI thread.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use folio_extensions::infrastructure::lsp_registry::LspResolvedCommand;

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

#[expect(clippy::too_many_lines)]
fn run_lsp_actor(
    cmd: &LspResolvedCommand,
    workspace_root: &Path,
    cmd_rx: &mpsc::Receiver<LspCommand>,
    event_tx: &Sender<LspEvent>,
    semantic_legend: &Arc<Mutex<Option<Value>>>,
) {
    let mut process = Command::new(&cmd.program);
    process
        .args(&cmd.args)
        .current_dir(workspace_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }

    let Ok(mut child) = process.spawn() else {
        return;
    };
    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill();
        return;
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        return;
    };

    let writer = Arc::new(Mutex::new(stdin));
    let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
    let next_id = AtomicU64::new(1);

    let root_uri = path_to_file_uri(workspace_root);
    let init_id = next_id.fetch_add(1, Ordering::Relaxed);
    let _ = write_lsp_message(
        &writer,
        &json!({
            "jsonrpc": "2.0",
            "id": init_id,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "capabilities": {
                    "textDocument": {
                        "synchronization": {
                            "didSave": true,
                            "dynamicRegistration": false
                        },
                        "publishDiagnostics": {
                            "relatedInformation": true
                        },
                        "completion": {
                            "completionItem": {
                                "snippetSupport": false,
                                "documentationFormat": ["markdown", "plaintext"]
                            }
                        },
                        "hover": {
                            "contentFormat": ["markdown", "plaintext"]
                        },
                        "definition": {
                            "linkSupport": true
                        },
                        "formatting": {
                            "dynamicRegistration": false
                        },
                        "semanticTokens": {
                            "requests": { "range": true, "full": true },
                            "tokenTypes": [
                                "namespace", "type", "class", "enum", "interface", "struct",
                                "typeParameter", "parameter", "variable", "property", "enumMember",
                                "event", "function", "method", "macro", "keyword", "modifier",
                                "comment", "string", "number", "regexp", "operator"
                            ],
                            "tokenModifiers": [
                                "declaration", "definition", "readonly", "static", "deprecated",
                                "abstract", "async", "modification", "documentation", "defaultLibrary"
                            ],
                            "formats": ["relative"]
                        }
                    }
                }
            }
        }),
    );

    let server_name = cmd.name.clone();
    let ev_tx = event_tx.clone();
    let writer_for_reader = Arc::clone(&writer);
    let pending_for_reader = Arc::clone(&pending);
    let legend_for_reader = Arc::clone(semantic_legend);
    std::thread::spawn(move || {
        read_lsp_stdout(
            stdout,
            &writer_for_reader,
            &pending_for_reader,
            &legend_for_reader,
            &server_name,
            &ev_tx,
        );
    });

    let _ = write_lsp_message(
        &writer,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        }),
    );

    while let Ok(msg) = cmd_rx.recv() {
        match msg {
            LspCommand::DidOpen {
                path,
                language_id,
                text,
            } => {
                let _ = write_lsp_message(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/didOpen",
                        "params": {
                            "textDocument": {
                                "uri": path_to_file_uri(&path),
                                "languageId": language_id,
                                "version": 1,
                                "text": text
                            }
                        }
                    }),
                );
            }
            LspCommand::DidChange {
                path,
                version,
                text,
            } => {
                let _ = write_lsp_message(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/didChange",
                        "params": {
                            "textDocument": {
                                "uri": path_to_file_uri(&path),
                                "version": version
                            },
                            "contentChanges": [{ "text": text }]
                        }
                    }),
                );
            }
            LspCommand::DidSave { path } => {
                let _ = write_lsp_message(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/didSave",
                        "params": {
                            "textDocument": {
                                "uri": path_to_file_uri(&path)
                            }
                        }
                    }),
                );
            }
            LspCommand::Request {
                method,
                params,
                reply_tx,
            } => {
                let req_id = next_id.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut map) = pending.lock() {
                    map.insert(req_id, reply_tx);
                }
                if write_lsp_message(
                    &writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "method": method,
                        "params": params
                    }),
                )
                .is_err()
                    && let Ok(mut map) = pending.lock()
                    && let Some(tx) = map.remove(&req_id)
                {
                    let _ = tx.send(None);
                }
            }
            LspCommand::Shutdown => {
                let req_id = next_id.fetch_add(1, Ordering::Relaxed);
                let _ = write_lsp_message(
                    &writer,
                    &json!({ "jsonrpc": "2.0", "id": req_id, "method": "shutdown", "params": null }),
                );
                let _ = write_lsp_message(&writer, &json!({ "jsonrpc": "2.0", "method": "exit" }));
                break;
            }
        }
    }

    terminate_child(&mut child);
}

fn read_lsp_stdout(
    stdout: std::process::ChildStdout,
    writer: &Arc<Mutex<ChildStdin>>,
    pending: &PendingMap,
    semantic_legend: &Arc<Mutex<Option<Value>>>,
    server_name: &str,
    event_tx: &Sender<LspEvent>,
) {
    let mut reader = BufReader::new(stdout);
    let mut header_line = String::new();
    loop {
        let mut content_length: usize = 0;
        loop {
            header_line.clear();
            let Ok(n) = reader.read_line(&mut header_line) else {
                return;
            };
            if n == 0 {
                return;
            }
            let trimmed = header_line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some(len_str) = trimmed
                .strip_prefix("Content-Length:")
                .or_else(|| trimmed.strip_prefix("content-length:"))
                && let Ok(parsed) = len_str.trim().parse::<usize>()
            {
                content_length = parsed;
            }
        }

        if content_length == 0 || content_length > 32 * 1024 * 1024 {
            continue;
        }
        let mut body = vec![0_u8; content_length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&body) else {
            continue;
        };

        if let Some(method) = msg.get("method").and_then(Value::as_str) {
            if method == "textDocument/publishDiagnostics"
                && let Some(params) = msg.get("params")
            {
                handle_publish_diagnostics(params, server_name, event_tx);
            } else if msg.get("id").is_some() {
                // Acknowledge server-initiated requests (e.g. `workspace/configuration`, `client/registerCapability`).
                let _ = write_lsp_message(
                    writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": msg["id"],
                        "result": Value::Null
                    }),
                );
            }
        } else if let Some(id) = msg.get("id").and_then(Value::as_u64) {
            if let Some(legend) = msg
                .pointer("/result/capabilities/semanticTokensProvider/legend")
                .cloned()
                && let Ok(mut guard) = semantic_legend.lock()
            {
                *guard = Some(legend);
            }
            if let Ok(mut map) = pending.lock()
                && let Some(tx) = map.remove(&id)
            {
                let res = msg.get("result").cloned();
                let _ = tx.send(res);
            }
        }
    }
}

fn handle_publish_diagnostics(params: &Value, server_name: &str, event_tx: &Sender<LspEvent>) {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return;
    };
    let Some(path) = file_uri_to_path(uri) else {
        return;
    };
    let items = params
        .get("diagnostics")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|d| {
                    let message = d.get("message").and_then(Value::as_str)?.to_owned();
                    let line = d
                        .pointer("/range/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .saturating_add(1);
                    let col = d
                        .pointer("/range/start/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .saturating_add(1);
                    let end_line = d
                        .pointer("/range/end/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(line.saturating_sub(1))
                        .saturating_add(1);
                    let end_col = d
                        .pointer("/range/end/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(col.saturating_sub(1))
                        .saturating_add(1);
                    let severity = d.get("severity").and_then(Value::as_u64).unwrap_or(1);
                    Some(LspDiagnosticItem {
                        line: u32::try_from(line).unwrap_or(u32::MAX),
                        col: u32::try_from(col).unwrap_or(u32::MAX),
                        end_line: u32::try_from(end_line).unwrap_or(u32::MAX),
                        end_col: u32::try_from(end_col).unwrap_or(u32::MAX),
                        severity: u8::try_from(severity).unwrap_or(1),
                        message,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let _ = event_tx.send(LspEvent::Diagnostics {
        server: server_name.to_owned(),
        path,
        items,
    });
}

fn write_lsp_message(writer: &Arc<Mutex<ChildStdin>>, payload: &Value) -> std::io::Result<()> {
    let body = serde_json::to_string(payload)?;
    let mut guard = writer
        .lock()
        .map_err(|_| std::io::Error::other("LSP stdin lock poisoned"))?;
    write!(guard, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    guard.flush()
}

fn path_to_file_uri(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    #[cfg(target_os = "windows")]
    let raw = raw.strip_prefix('/').unwrap_or(raw);
    Some(PathBuf::from(raw.replace("%20", " ")))
}

fn terminate_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}
