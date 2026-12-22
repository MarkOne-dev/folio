//! Client-side ACP host handlers: permissions, filesystem read/write, and terminals.

use std::cell::RefCell;
use std::collections::HashMap;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::AgentError;
use crate::application::runtime::AgentEvent;

use super::transport::send_rpc_line;

struct AcpTerminalEntry {
    child: Child,
    output: Arc<Mutex<Vec<u8>>>,
    exit_code: Option<i32>,
}

thread_local! {
    static ACP_TERMINALS: RefCell<HashMap<String, AcpTerminalEntry>> = RefCell::new(HashMap::new());
    static NEXT_TERM_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

pub(super) fn handle_permission_request(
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

pub(super) fn handle_fs_read(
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

pub(super) fn handle_fs_write(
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

fn spawn_pipe_reader(pipe: impl std::io::Read + Send + 'static, buf: Arc<Mutex<Vec<u8>>>) {
    std::thread::spawn(move || {
        let mut reader = pipe;
        let mut tmp = [0_u8; 4096];
        while let Ok(n) = reader.read(&mut tmp) {
            if n == 0 {
                break;
            }
            if let Ok(mut g) = buf.lock() {
                g.extend_from_slice(&tmp[..n]);
            }
        }
    });
}

pub(super) fn handle_terminal_create(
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
            if let Some(out) = child.stdout.take() {
                spawn_pipe_reader(out, Arc::clone(&buf));
            }
            if let Some(err_out) = child.stderr.take() {
                spawn_pipe_reader(err_out, Arc::clone(&buf));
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

pub(super) fn handle_terminal_output(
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
            json!({ "output": text, "truncated": false, "exitStatus": exit_status })
        } else {
            json!({ "output": "", "truncated": false })
        }
    });
    send_rpc_line(
        writer,
        &json!({ "jsonrpc": "2.0", "id": req_id, "result": result }),
    )
}

pub(super) fn handle_terminal_wait(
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

pub(super) fn handle_terminal_kill(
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

pub(super) fn handle_terminal_release(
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
