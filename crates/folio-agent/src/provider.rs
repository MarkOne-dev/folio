//! LLM provider adapters (Gemini and OpenAI-compatible) for tool-calling agent turns.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::AgentError;
use crate::tools::tool_definitions;

/// Supported LLM provider backends for native Folio agent threads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentProviderKind {
    /// Google Gemini REST API (`GEMINI_API_KEY`).
    #[default]
    Gemini,
    /// OpenAI-compatible Chat Completions API (`OPENAI_API_KEY` or custom base URL).
    OpenAi,
    /// Anthropic Messages API (`ANTHROPIC_API_KEY`).
    Anthropic,
}

impl AgentProviderKind {
    /// Default model identifier for this provider.
    #[must_use]
    pub const fn default_model(self) -> &'static str {
        match self {
            Self::Gemini => "gemini-2.5-flash",
            Self::OpenAi => "gpt-4o-mini",
            Self::Anthropic => "claude-sonnet-4-20250514",
        }
    }

    /// Display name shown in the UI.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Claude (Anthropic)",
        }
    }
}

/// A single tool invocation requested by the LLM.
#[derive(Debug, Clone)]
pub struct ProviderToolCall {
    /// Unique call identifier.
    pub id: String,
    /// Tool name (e.g., `read_file`, `edit_file`).
    pub name: String,
    /// JSON arguments object.
    pub args: Value,
}

/// Normalized conversation item exchanged with an LLM provider.
#[derive(Debug, Clone)]
pub enum AgentTurnMessage {
    /// User prompt text.
    User(String),
    /// Assistant response text and/or requested tool calls.
    Assistant {
        /// Optional assistant text.
        text: String,
        /// Tool calls emitted in this step.
        tool_calls: Vec<ProviderToolCall>,
    },
    /// Tool execution observation returned to the LLM.
    ToolResult {
        /// Matching call id.
        id: String,
        /// Tool name.
        name: String,
        /// Result or error text.
        output: String,
    },
}

/// Single step response from an LLM provider.
#[derive(Debug, Clone)]
pub struct ProviderStepResponse {
    /// Assistant prose text produced in this step.
    pub text: String,
    /// Tool calls requested by the model (empty when finished).
    pub tool_calls: Vec<ProviderToolCall>,
}

/// Configuration for executing an LLM step.
#[derive(Debug, Clone)]
pub struct ProviderRequestConfig {
    /// Provider kind.
    pub kind: AgentProviderKind,
    /// Model identifier.
    pub model: String,
    /// Optional explicit API key (falls back to `GEMINI_API_KEY` / `OPENAI_API_KEY`).
    pub api_key: Option<String>,
    /// Optional custom OpenAI-compatible base URL.
    pub base_url: Option<String>,
}

impl ProviderRequestConfig {
    /// Resolves the API key from explicit config or environment variables.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when no key is available.
    pub fn resolve_api_key(&self) -> Result<String, AgentError> {
        if let Some(key) = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(key.to_owned());
        }
        let env_name = match self.kind {
            AgentProviderKind::Gemini => "GEMINI_API_KEY",
            AgentProviderKind::OpenAi => "OPENAI_API_KEY",
            AgentProviderKind::Anthropic => "ANTHROPIC_API_KEY",
        };
        std::env::var(env_name)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AgentError::Config(format!(
                    "Missing API key: set {env_name} or configure it in Settings → Agent."
                ))
            })
    }
}

/// Executes one LLM generation step with tool declarations.
///
/// # Errors
///
/// Returns [`AgentError`] on missing configuration, network error, or malformed response.
pub fn request_provider_step(
    cfg: &ProviderRequestConfig,
    system_prompt: &str,
    history: &[AgentTurnMessage],
) -> Result<ProviderStepResponse, AgentError> {
    let api_key = cfg.resolve_api_key()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .map_err(|err| AgentError::Provider(err.to_string()))?;

    match cfg.kind {
        AgentProviderKind::Gemini => {
            request_gemini_step(&client, &api_key, cfg, system_prompt, history)
        }
        AgentProviderKind::OpenAi => {
            request_openai_step(&client, &api_key, cfg, system_prompt, history)
        }
        AgentProviderKind::Anthropic => {
            request_anthropic_step(&client, &api_key, cfg, system_prompt, history)
        }
    }
}

fn request_gemini_step(
    client: &reqwest::blocking::Client,
    api_key: &str,
    cfg: &ProviderRequestConfig,
    system_prompt: &str,
    history: &[AgentTurnMessage],
) -> Result<ProviderStepResponse, AgentError> {
    let model = if cfg.model.trim().is_empty() {
        AgentProviderKind::Gemini.default_model()
    } else {
        cfg.model.trim()
    };
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
    );

    let contents: Vec<Value> = history
        .iter()
        .map(|msg| match msg {
            AgentTurnMessage::User(text) => json!({
                "role": "user",
                "parts": [{ "text": text }]
            }),
            AgentTurnMessage::Assistant { text, tool_calls } => {
                let mut parts = Vec::new();
                if !text.is_empty() {
                    parts.push(json!({ "text": text }));
                }
                for call in tool_calls {
                    parts.push(json!({
                        "functionCall": {
                            "name": call.name,
                            "args": call.args
                        }
                    }));
                }
                json!({ "role": "model", "parts": parts })
            }
            AgentTurnMessage::ToolResult { name, output, .. } => json!({
                "role": "user",
                "parts": [{
                    "functionResponse": {
                        "name": name,
                        "response": { "result": output }
                    }
                }]
            }),
        })
        .collect();

    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": contents,
        "tools": [{
            "functionDeclarations": tool_definitions()
        }]
    });

    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    let status = resp.status();
    let payload: Value = resp
        .json()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    if !status.is_success() {
        return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
    }

    let parts = payload
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or_else(|| AgentError::Provider(format!("unexpected Gemini payload: {payload}")))?;

    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for (idx, part) in parts.iter().enumerate() {
        if let Some(t) = part.get("text").and_then(Value::as_str) {
            text.push_str(t);
        }
        if let Some(fc) = part.get("functionCall")
            && let Some(name) = fc.get("name").and_then(Value::as_str)
        {
            let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
            tool_calls.push(ProviderToolCall {
                id: format!("call_{idx}_{name}"),
                name: name.to_owned(),
                args,
            });
        }
    }

    Ok(ProviderStepResponse { text, tool_calls })
}

fn request_openai_step(
    client: &reqwest::blocking::Client,
    api_key: &str,
    cfg: &ProviderRequestConfig,
    system_prompt: &str,
    history: &[AgentTurnMessage],
) -> Result<ProviderStepResponse, AgentError> {
    let base = cfg
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://api.openai.com/v1");
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let model = if cfg.model.trim().is_empty() {
        AgentProviderKind::OpenAi.default_model()
    } else {
        cfg.model.trim()
    };

    let messages = build_openai_messages(system_prompt, history);
    let tools: Vec<Value> = tool_definitions()
        .into_iter()
        .map(|def| json!({ "type": "function", "function": def }))
        .collect();

    let body = json!({
        "model": model,
        "messages": messages,
        "tools": tools,
    });

    let resp = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    let status = resp.status();
    let payload: Value = resp
        .json()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    if !status.is_success() {
        return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
    }

    parse_openai_response(&payload)
}

fn build_openai_messages(system_prompt: &str, history: &[AgentTurnMessage]) -> Vec<Value> {
    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for msg in history {
        match msg {
            AgentTurnMessage::User(text) => {
                messages.push(json!({ "role": "user", "content": text }));
            }
            AgentTurnMessage::Assistant { text, tool_calls } => {
                let calls_json: Vec<Value> = tool_calls
                    .iter()
                    .map(|c| {
                        json!({
                            "id": c.id,
                            "type": "function",
                            "function": {
                                "name": c.name,
                                "arguments": c.args.to_string(),
                            }
                        })
                    })
                    .collect();
                let mut item = json!({ "role": "assistant", "content": text });
                if !calls_json.is_empty() {
                    item["tool_calls"] = Value::Array(calls_json);
                }
                messages.push(item);
            }
            AgentTurnMessage::ToolResult { id, output, .. } => {
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": id,
                    "content": output,
                }));
            }
        }
    }
    messages
}

fn parse_openai_response(payload: &Value) -> Result<ProviderStepResponse, AgentError> {
    let message = payload
        .pointer("/choices/0/message")
        .ok_or_else(|| AgentError::Provider(format!("unexpected OpenAI payload: {payload}")))?;
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let mut tool_calls = Vec::new();
    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for call in calls {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("call")
                .to_owned();
            if let Some(func) = call.get("function")
                && let Some(name) = func.get("name").and_then(Value::as_str)
            {
                let args_str = func
                    .get("arguments")
                    .and_then(Value::as_str)
                    .unwrap_or("{}");
                let args: Value = serde_json::from_str(args_str).unwrap_or_else(|_| json!({}));
                tool_calls.push(ProviderToolCall {
                    id,
                    name: name.to_owned(),
                    args,
                });
            }
        }
    }

    Ok(ProviderStepResponse { text, tool_calls })
}

fn request_anthropic_step(
    client: &reqwest::blocking::Client,
    api_key: &str,
    cfg: &ProviderRequestConfig,
    system_prompt: &str,
    history: &[AgentTurnMessage],
) -> Result<ProviderStepResponse, AgentError> {
    let model = if cfg.model.trim().is_empty() {
        AgentProviderKind::Anthropic.default_model()
    } else {
        cfg.model.trim()
    };
    let messages = build_anthropic_messages(history);
    let tools: Vec<Value> = tool_definitions()
        .into_iter()
        .map(|def| {
            json!({
                "name": def["name"],
                "description": def["description"],
                "input_schema": def["parameters"],
            })
        })
        .collect();

    let body = json!({
        "model": model,
        "max_tokens": 4096,
        "system": system_prompt,
        "messages": messages,
        "tools": tools,
    });

    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    let status = resp.status();
    let payload: Value = resp
        .json()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    if !status.is_success() {
        return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
    }

    parse_anthropic_response(&payload)
}

fn build_anthropic_messages(history: &[AgentTurnMessage]) -> Vec<Value> {
    let mut messages = Vec::new();
    for msg in history {
        match msg {
            AgentTurnMessage::User(text) => {
                messages.push(json!({ "role": "user", "content": text }));
            }
            AgentTurnMessage::Assistant { text, tool_calls } => {
                let mut blocks = Vec::new();
                if !text.is_empty() {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
                for call in tool_calls {
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": call.args,
                    }));
                }
                messages.push(json!({ "role": "assistant", "content": blocks }));
            }
            AgentTurnMessage::ToolResult { id, output, .. } => {
                messages.push(json!({
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": id,
                        "content": output,
                    }]
                }));
            }
        }
    }
    messages
}

fn parse_anthropic_response(payload: &Value) -> Result<ProviderStepResponse, AgentError> {
    let blocks = payload
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| AgentError::Provider(format!("unexpected Anthropic payload: {payload}")))?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
            Some("tool_use") => {
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("tool_use")
                    .to_owned();
                if let Some(name) = block.get("name").and_then(Value::as_str) {
                    let args = block.get("input").cloned().unwrap_or_else(|| json!({}));
                    tool_calls.push(ProviderToolCall {
                        id,
                        name: name.to_owned(),
                        args,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(ProviderStepResponse { text, tool_calls })
}
