//! ACP capability parsing, session creation/resumption, listing, and prompt encoding.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::application::runtime::AgentEvent;
use folio_extensions::infrastructure::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpServerCapabilities,
    AcpSessionSummary, AcpTierInfo,
};

use super::AcpSessionOptions;
use super::transport::{send_rpc_line, wait_for_response};

pub(super) fn parse_server_capabilities(init_resp: &Value) -> AcpServerCapabilities {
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

#[expect(clippy::too_many_arguments)]
pub(super) fn try_create_session(
    reader: &mut BufReader<ChildStdout>,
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
                && let Ok(resp) =
                    wait_for_response(reader, writer, resume_id, event_tx, permission_rx, cancelled)
            {
                return emit_session_ready(&resp, Some(resume_sid), capabilities, event_tx);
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

    match wait_for_response(reader, writer, sess_req_id, event_tx, permission_rx, cancelled) {
        Ok(resp) => emit_session_ready(&resp, None, capabilities, event_tx),
        Err(err) => {
            let msg = err.to_string();
            if super::actor::is_acp_workspace_trust_error(&msg) {
                let _ = event_tx.send(AgentEvent::AcpWorkspaceTrustRequired {
                    agent_name: agent_name.to_owned(),
                    workspace_path: workspace_root.display().to_string(),
                });
            } else if super::actor::is_acp_auth_error(&msg) {
                let _ = event_tx.send(AgentEvent::AcpAuthRequired {
                    agent_name: agent_name.to_owned(),
                    methods: auth_methods.to_vec(),
                });
            } else {
                let _ = event_tx.send(AgentEvent::Error(msg));
            }
            None
        }
    }
}

pub(super) fn try_list_sessions(
    reader: &mut BufReader<ChildStdout>,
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

pub(super) fn build_prompt_blocks(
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
        if let Some(mime_type) = mime
            && capabilities.supports_image
            && let Ok(bytes) = std::fs::read(path)
            && bytes.len() <= 10 * 1024 * 1024
        {
            blocks.push(json!({
                "type": "image",
                "data": encode_base64(&bytes),
                "mimeType": mime_type
            }));
            continue;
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
        if capabilities.supports_embedded_context
            && let Ok(content) = std::fs::read_to_string(path)
        {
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
