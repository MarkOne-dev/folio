//! JSON-RPC 2.0 line transport and incoming request dispatch loop for ACP.

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{ChildStdin, ChildStdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::AgentError;
use crate::application::runtime::AgentEvent;

use super::host_tools::{
    handle_fs_read, handle_fs_write, handle_permission_request, handle_terminal_create,
    handle_terminal_kill, handle_terminal_output, handle_terminal_release, handle_terminal_wait,
};
use super::updates::handle_session_update;

pub(super) fn send_rpc_line(
    writer: &Arc<Mutex<ChildStdin>>,
    payload: &Value,
) -> Result<(), AgentError> {
    let mut guard = writer
        .lock()
        .map_err(|_| AgentError::Provider("ACP stdin lock poisoned".to_owned()))?;
    let line = serde_json::to_string(payload)
        .map_err(|err| AgentError::Provider(format!("JSON serialize failed: {err}")))?;
    writeln!(guard, "{line}")?;
    guard.flush()?;
    Ok(())
}

pub(super) fn wait_for_response(
    reader: &mut BufReader<ChildStdout>,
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
            dispatch_server_request(method, &msg, writer, event_tx, permission_rx)?;
        }
    }
}

fn dispatch_server_request(
    method: &str,
    msg: &Value,
    writer: &Arc<Mutex<ChildStdin>>,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
) -> Result<(), AgentError> {
    if method == "session/update" {
        if let Some(params) = msg.get("params") {
            handle_session_update(params, event_tx);
        }
        return Ok(());
    }

    let Some(req_id) = msg.get("id") else {
        return Ok(());
    };
    let params = msg.get("params");

    match method {
        "session/request_permission" => {
            handle_permission_request(writer, req_id, params, event_tx, permission_rx)?;
        }
        "fs/read_text_file" => handle_fs_read(writer, req_id, params)?,
        "fs/write_text_file" => handle_fs_write(writer, req_id, params)?,
        "terminal/create" => handle_terminal_create(writer, req_id, params)?,
        "terminal/output" => handle_terminal_output(writer, req_id, params)?,
        "terminal/wait_for_exit" => handle_terminal_wait(writer, req_id, params)?,
        "terminal/kill" => handle_terminal_kill(writer, req_id, params)?,
        "terminal/release" => handle_terminal_release(writer, req_id, params)?,
        _ => {}
    }
    Ok(())
}
