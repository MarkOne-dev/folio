//! Multi-step agentic execution loop with tool permissions, skills, and checkpoints.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use crate::infrastructure::provider::{
    AgentTurnMessage, ProviderRequestConfig, request_provider_step_streaming,
};
use crate::infrastructure::skills::{AgentSkill, load_workspace_instructions};
use crate::infrastructure::tools::{AgentMode, CheckpointSnapshot, execute_tool};
use folio_extensions::infrastructure::acp_registry::{
    AcpAuthMethod, AcpConfigOption, AcpModeInfo, AcpModelInfo, AcpPlanEntry, AcpServerCapabilities,
    AcpSessionSummary, AcpSlashCommand, AcpTierInfo,
};

/// Events emitted by a running agent turn to the UI thread.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// Incremental streamed text chunk from the assistant.
    AssistantDelta(String),
    /// Incremental streamed thinking/reasoning chunk.
    ThoughtDelta(String),
    /// Slash commands advertised by an ACP server (`available_commands_update`).
    AcpCommandsUpdated(Vec<AcpSlashCommand>),
    /// Live execution plan / task checklist streamed via `sessionUpdate: "plan"`.
    AcpPlanUpdated(Vec<AcpPlanEntry>),
    /// Active ACP mode changed by the server (`current_mode_update`).
    AcpModeUpdated(String),
    /// Dynamic ACP config options updated (`config_option_update` or `set_config_option`).
    AcpConfigOptionsUpdated(Vec<AcpConfigOption>),
    /// Replayed user message chunk during `session/load`.
    AcpUserDelta(String),
    /// Session title updated via `session_info_update`.
    AcpSessionTitleUpdated(String),
    /// Persistent ACP session initialized and ready for prompts.
    AcpReady {
        /// Server-assigned ACP session ID.
        session_id: String,
        /// Available models advertised by `session/new`.
        models: Vec<AcpModelInfo>,
        /// Active model ID.
        current_model_id: Option<String>,
        /// Available modes advertised by `session/new`.
        modes: Vec<AcpModeInfo>,
        /// Active mode ID.
        current_mode_id: Option<String>,
        /// Dynamic config options (`model`, `thought_level`, `mode`) from `session/new`.
        config_options: Vec<AcpConfigOption>,
        /// Optional plan tier metadata from `_meta.antigravity.tier`.
        tier: Option<AcpTierInfo>,
        /// Server capabilities discovered during `initialize`.
        capabilities: AcpServerCapabilities,
    },
    /// Active ACP session was forked into a new session ID (`session/fork`).
    AcpForked {
        /// New forked ACP session ID.
        session_id: String,
    },
    /// Remote ACP sessions returned by `session/list`.
    AcpSessionsListed(Vec<AcpSessionSummary>),
    /// External ACP server requires user authentication before `session/new`.
    AcpAuthRequired {
        /// Display name of the ACP agent.
        agent_name: String,
        /// Available authentication methods advertised by `initialize`.
        methods: Vec<AcpAuthMethod>,
    },
    /// External ACP server requires trusting the workspace directory (e.g. Cursor ACP).
    AcpWorkspaceTrustRequired {
        /// Display name of the ACP agent.
        agent_name: String,
        /// Workspace path that needs trust confirmation.
        workspace_path: String,
    },
    /// Token usage reported for the completed provider step.
    TokenUsage {
        /// Prompt/input tokens.
        input_tokens: u64,
        /// Completion/output tokens.
        output_tokens: u64,
    },
    /// A tool call started executing.
    ToolStarted {
        /// Unique call identifier.
        id: String,
        /// Tool name.
        name: String,
        /// Compact human-readable summary of arguments.
        summary: String,
    },
    /// A tool call finished executing.
    ToolFinished {
        /// Matching call identifier.
        id: String,
        /// Tool name.
        name: String,
        /// Whether execution succeeded.
        ok: bool,
        /// Truncated output or error summary.
        output: String,
        /// Optional `(relative_path, before, after)` diff for `write_file`/`edit_file`.
        file_diff: Option<(PathBuf, String, String)>,
    },
    /// Waiting for user approval before executing a shell command.
    PermissionRequired {
        /// Matching call identifier.
        id: String,
        /// Shell command string.
        command: String,
    },
    /// Updated checkpoint snapshot after file edits.
    CheckpointUpdated(CheckpointSnapshot),
    /// Agent turn completed normally.
    TurnFinished,
    /// Agent turn aborted due to an error.
    Error(String),
}

/// Inputs required to execute an agent turn in the background.
#[derive(Debug, Clone)]
pub struct AgentTurnRequest {
    /// Workspace root directory.
    pub workspace_root: PathBuf,
    /// Provider configuration.
    pub provider: ProviderRequestConfig,
    /// Permission mode (`Write` vs read-only `Ask`).
    pub mode: AgentMode,
    /// Prior conversation turns (user + assistant).
    pub prior_messages: Vec<(bool, String)>,
    /// Current user prompt.
    pub prompt: String,
    /// Workspace-relative files attached via `@file` mentions.
    pub attached_files: Vec<PathBuf>,
    /// Optional extra context (e.g. `@diagnostics` or `@selection`).
    pub extra_context: Option<String>,
    /// Optional active skill explicitly selected for this turn.
    pub active_skill: Option<AgentSkill>,
    /// All discovered skills (used for metadata discovery).
    pub available_skills: Vec<AgentSkill>,
}

/// Runs the multi-step agent loop synchronously on a worker thread.
pub fn run_agent_turn(
    req: &AgentTurnRequest,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
    cancelled: &Arc<AtomicBool>,
) {
    const MAX_STEPS: usize = 12;

    let system_prompt = build_system_prompt(req);
    let mut history: Vec<AgentTurnMessage> = req
        .prior_messages
        .iter()
        .map(|(is_user, text)| {
            if *is_user {
                AgentTurnMessage::User(text.clone())
            } else {
                AgentTurnMessage::Assistant {
                    text: text.clone(),
                    tool_calls: Vec::new(),
                }
            }
        })
        .collect();
    history.push(AgentTurnMessage::User(build_user_payload(req)));

    let mut checkpoint = CheckpointSnapshot::default();

    for _step in 0..MAX_STEPS {
        if cancelled.load(Ordering::Relaxed) {
            let _ = event_tx.send(AgentEvent::TurnFinished);
            return;
        }

        let response = match request_provider_step_streaming(
            &req.provider,
            req.mode,
            &system_prompt,
            &history,
            &mut |delta| {
                let _ = event_tx.send(AgentEvent::AssistantDelta(delta.to_owned()));
            },
        ) {
            Ok(resp) => resp,
            Err(err) => {
                let _ = event_tx.send(AgentEvent::Error(err.to_string()));
                return;
            }
        };

        if response.input_tokens > 0 || response.output_tokens > 0 {
            let _ = event_tx.send(AgentEvent::TokenUsage {
                input_tokens: response.input_tokens,
                output_tokens: response.output_tokens,
            });
        }

        if response.tool_calls.is_empty() {
            let _ = event_tx.send(AgentEvent::TurnFinished);
            return;
        }

        history.push(AgentTurnMessage::Assistant {
            text: response.text,
            tool_calls: response.tool_calls.clone(),
        });

        for call in response.tool_calls {
            if cancelled.load(Ordering::Relaxed) {
                let _ = event_tx.send(AgentEvent::TurnFinished);
                return;
            }
            let result = execute_turn_tool(
                &req.workspace_root,
                call,
                &mut checkpoint,
                event_tx,
                permission_rx,
            );
            history.push(result);
        }
    }

    let _ = event_tx.send(AgentEvent::TurnFinished);
}

fn execute_turn_tool(
    workspace_root: &Path,
    call: crate::infrastructure::provider::ProviderToolCall,
    checkpoint: &mut CheckpointSnapshot,
    event_tx: &Sender<AgentEvent>,
    permission_rx: &Receiver<bool>,
) -> AgentTurnMessage {
    let summary = summarize_tool_args(&call.name, &call.args);
    let _ = event_tx.send(AgentEvent::ToolStarted {
        id: call.id.clone(),
        name: call.name.clone(),
        summary,
    });

    if call.name == "run_command" {
        let cmd = call
            .args
            .get("command")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();
        let _ = event_tx.send(AgentEvent::PermissionRequired {
            id: call.id.clone(),
            command: cmd,
        });
        if !permission_rx.recv().unwrap_or(false) {
            let msg = "User denied command execution.".to_owned();
            let _ = event_tx.send(AgentEvent::ToolFinished {
                id: call.id.clone(),
                name: call.name.clone(),
                ok: false,
                output: msg.clone(),
                file_diff: None,
            });
            return AgentTurnMessage::ToolResult {
                id: call.id,
                name: call.name,
                output: msg,
            };
        }
    }

    let prev_count = checkpoint.file_count();
    let edit_rel = matches!(call.name.as_str(), "write_file" | "edit_file")
        .then(|| call.args.get("path").and_then(serde_json::Value::as_str))
        .flatten()
        .map(PathBuf::from);
    let before_text = edit_rel
        .as_ref()
        .and_then(|rel| fs::read_to_string(workspace_root.join(rel)).ok())
        .unwrap_or_default();

    let result = execute_tool(workspace_root, &call.name, &call.args, checkpoint);
    if checkpoint.file_count() > prev_count {
        let _ = event_tx.send(AgentEvent::CheckpointUpdated(checkpoint.clone()));
    }
    let (ok, output) = match result {
        Ok(out) => (true, out),
        Err(err) => (false, err),
    };
    let file_diff = if ok
        && let Some(rel) = edit_rel
        && let Ok(after_text) = fs::read_to_string(workspace_root.join(&rel))
    {
        Some((rel, before_text, after_text))
    } else {
        None
    };
    let _ = event_tx.send(AgentEvent::ToolFinished {
        id: call.id.clone(),
        name: call.name.clone(),
        ok,
        output: truncate_preview(&output, 500),
        file_diff,
    });
    AgentTurnMessage::ToolResult {
        id: call.id,
        name: call.name,
        output,
    }
}

fn build_system_prompt(req: &AgentTurnRequest) -> String {
    let mut prompt = String::from(
        "You are Folio Agent, an expert Docs-as-Code assistant inside the Folio IDE.\n\
         Use the provided workspace tools to inspect files, make targeted edits, and verify Typst compilation with `compile_typst`.\n\
         Be concise, preserve existing prose, and only state verified file paths and tool outputs.\n",
    );

    if req.mode == AgentMode::Ask {
        prompt.push_str(
            "\n## Mode: Ask (Read-Only)\n\
             You are in read-only Ask mode: inspect files, explain, and propose plans without modifying files or running shell commands.\n",
        );
    }

    if let Some(instructions) = load_workspace_instructions(&req.workspace_root) {
        prompt.push_str("\n## Workspace Instructions (AGENTS.md)\n");
        prompt.push_str(&instructions);
        prompt.push('\n');
    }

    if let Some(skill) = &req.active_skill {
        let _ = writeln!(prompt, "\n## Active Skill: {}\n{}", skill.name, skill.body);
    } else if !req.available_skills.is_empty() {
        prompt.push_str("\n## Available Workspace Skills\n");
        for skill in &req.available_skills {
            let _ = writeln!(prompt, "- `{}`: {}", skill.name, skill.description);
        }
    }

    prompt
}

fn build_user_payload(req: &AgentTurnRequest) -> String {
    let mut out = String::new();
    for rel in &req.attached_files {
        if let Ok(content) = fs::read_to_string(req.workspace_root.join(rel)) {
            let _ = writeln!(
                out,
                "### Attached file: {}\n```\n{}\n```\n",
                rel.display(),
                truncate_preview(&content, 4000)
            );
        }
    }
    if let Some(extra) = req
        .extra_context
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        out.push_str(extra);
        out.push_str("\n\n");
    }
    out.push_str(&req.prompt);
    out
}

fn summarize_tool_args(name: &str, args: &serde_json::Value) -> String {
    match name {
        "read_file" | "write_file" | "edit_file" | "compile_typst" => args
            .get("path")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "list_files" => args
            .get("subdir")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(".")
            .to_owned(),
        "search_text" => args
            .get("query")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "run_command" => args
            .get("command")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}

fn truncate_preview(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// Checks if a path exists inside `root` safely.
#[must_use]
pub fn has_workspace_file(root: &Path, rel: &str) -> bool {
    root.join(rel).is_file()
}
