//! LLM provider adapters (Gemini, OpenAI-compatible, Anthropic, `OpenRouter`, Ollama)
//! with real-time SSE streaming, token usage reporting, and model discovery.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::AgentError;
use crate::infrastructure::tools::{AgentMode, tool_definitions_for_mode};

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
    /// `OpenRouter` gateway (`OPENROUTER_API_KEY`).
    OpenRouter,
    /// Local Ollama server (`http://localhost:11434/v1`, no API key required).
    Ollama,
}

impl AgentProviderKind {
    /// All built-in provider variants in display order.
    pub const ALL: &'static [Self] = &[
        Self::Gemini,
        Self::OpenAi,
        Self::Anthropic,
        Self::OpenRouter,
        Self::Ollama,
    ];

    /// Stable config identifier string.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::OpenRouter => "open_router",
            Self::Ollama => "ollama",
        }
    }

    /// Parses a provider config string (defaults to [`Self::Gemini`]).
    #[must_use]
    pub fn from_id(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "openai" => Self::OpenAi,
            "anthropic" | "claude" => Self::Anthropic,
            "open_router" | "openrouter" => Self::OpenRouter,
            "ollama" | "local" => Self::Ollama,
            _ => Self::Gemini,
        }
    }

    /// Default model identifier for this provider.
    #[must_use]
    pub const fn default_model(self) -> &'static str {
        match self {
            Self::Gemini => "gemini-2.5-flash",
            Self::OpenAi => "gpt-4o-mini",
            Self::Anthropic => "claude-sonnet-4-20250514",
            Self::OpenRouter => "anthropic/claude-3.7-sonnet",
            Self::Ollama => "qwen2.5-coder:7b",
        }
    }

    /// Curated preset models shown in the quick model selector.
    #[must_use]
    pub const fn preset_models(self) -> &'static [&'static str] {
        match self {
            Self::Gemini => &["gemini-2.5-flash", "gemini-2.5-pro", "gemini-2.0-flash"],
            Self::OpenAi => &["gpt-4o-mini", "gpt-4o", "o3-mini"],
            Self::Anthropic => &[
                "claude-sonnet-4-20250514",
                "claude-3-7-sonnet-latest",
                "claude-3-5-haiku-latest",
            ],
            Self::OpenRouter => &[
                "anthropic/claude-3.7-sonnet",
                "google/gemini-2.5-flash",
                "openai/gpt-4o-mini",
                "deepseek/deepseek-chat",
            ],
            Self::Ollama => &["qwen2.5-coder:7b", "llama3.2", "deepseek-r1:8b"],
        }
    }

    /// Display name shown in the UI.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Claude (Anthropic)",
            Self::OpenRouter => "OpenRouter",
            Self::Ollama => "Ollama (Local)",
        }
    }

    /// Environment variable name checked when no explicit API key is saved.
    #[must_use]
    pub const fn env_var_name(self) -> Option<&'static str> {
        match self {
            Self::Gemini => Some("GEMINI_API_KEY"),
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::Anthropic => Some("ANTHROPIC_API_KEY"),
            Self::OpenRouter => Some("OPENROUTER_API_KEY"),
            Self::Ollama => None,
        }
    }

    /// Approximate context window limit in tokens for progress meter display.
    #[must_use]
    pub const fn context_window_tokens(self) -> u64 {
        match self {
            Self::Gemini => 1_000_000,
            Self::Anthropic => 200_000,
            Self::OpenAi | Self::OpenRouter => 128_000,
            Self::Ollama => 32_768,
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
    /// Input/prompt tokens consumed in this step (when reported by the provider).
    pub input_tokens: u64,
    /// Output/completion tokens generated in this step (when reported by the provider).
    pub output_tokens: u64,
}

/// Configuration for executing an LLM step.
#[derive(Debug, Clone)]
pub struct ProviderRequestConfig {
    /// Provider kind.
    pub kind: AgentProviderKind,
    /// Model identifier.
    pub model: String,
    /// Optional explicit API key (falls back to provider env var).
    pub api_key: Option<String>,
    /// Optional custom OpenAI-compatible base URL.
    pub base_url: Option<String>,
}

impl ProviderRequestConfig {
    /// Resolves the API key from explicit config or environment variables.
    ///
    /// Returns `Ok(String::new())` for local providers like Ollama that do not require a key.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when a required key is missing.
    pub fn resolve_api_key(&self) -> Result<String, AgentError> {
        if let Some(key) = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(key.to_owned());
        }
        let Some(env_name) = self.kind.env_var_name() else {
            return Ok(String::new());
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

    fn effective_model(&self) -> &str {
        let trimmed = self.model.trim();
        if trimmed.is_empty() {
            self.kind.default_model()
        } else {
            trimmed
        }
    }

    fn openai_base_url(&self) -> &str {
        let custom = self
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(url) = custom {
            return url.trim_end_matches('/');
        }
        match self.kind {
            AgentProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
            AgentProviderKind::Ollama => "http://localhost:11434/v1",
            _ => "https://api.openai.com/v1",
        }
    }
}

/// Tests connectivity / API key validity and returns discovered model IDs.
///
/// # Errors
///
/// Returns [`AgentError`] if authentication fails or the endpoint cannot be reached.
#[expect(clippy::too_many_lines)]
pub fn discover_provider_models(cfg: &ProviderRequestConfig) -> Result<Vec<String>, AgentError> {
    let api_key = cfg.resolve_api_key()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| AgentError::Provider(err.to_string()))?;

    match cfg.kind {
        AgentProviderKind::Ollama => {
            let base = cfg.openai_base_url().trim_end_matches("/v1");
            let url = format!("{base}/api/tags");
            let resp = client
                .get(&url)
                .send()
                .map_err(|err| AgentError::Provider(format!("Ollama unreachable: {err}")))?;
            let status = resp.status();
            let payload: Value = resp
                .json()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            if !status.is_success() {
                return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
            }
            let models = payload
                .get("models")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_owned))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(models)
        }
        AgentProviderKind::Gemini => {
            let url =
                format!("https://generativelanguage.googleapis.com/v1beta/models?key={api_key}");
            let resp = client
                .get(&url)
                .send()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            let status = resp.status();
            let payload: Value = resp
                .json()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            if !status.is_success() {
                return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
            }
            let models = payload
                .get("models")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| {
                            m.get("name")
                                .and_then(Value::as_str)
                                .map(|s| s.trim_start_matches("models/").to_owned())
                        })
                        .filter(|name| name.contains("gemini"))
                        .take(15)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(models)
        }
        AgentProviderKind::Anthropic => {
            let resp = client
                .get("https://api.anthropic.com/v1/models")
                .header("x-api-key", &api_key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            let status = resp.status();
            let payload: Value = resp
                .json()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            if !status.is_success() {
                return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
            }
            let models = payload
                .get("data")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_owned))
                        .take(15)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(models)
        }
        AgentProviderKind::OpenAi | AgentProviderKind::OpenRouter => {
            let url = format!("{}/models", cfg.openai_base_url());
            let mut req = client.get(&url);
            if !api_key.is_empty() {
                req = req.bearer_auth(&api_key);
            }
            let resp = req
                .send()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            let status = resp.status();
            let payload: Value = resp
                .json()
                .map_err(|err| AgentError::Provider(err.to_string()))?;
            if !status.is_success() {
                return Err(AgentError::Provider(format!("HTTP {status}: {payload}")));
            }
            let models = payload
                .get("data")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_owned))
                        .take(20)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(models)
        }
    }
}

/// Executes one LLM generation step with real-time SSE text streaming.
///
/// # Errors
///
/// Returns [`AgentError`] on missing configuration, network error, or malformed response.
pub fn request_provider_step_streaming(
    cfg: &ProviderRequestConfig,
    mode: AgentMode,
    system_prompt: &str,
    history: &[AgentTurnMessage],
    on_delta: &mut dyn FnMut(&str),
) -> Result<ProviderStepResponse, AgentError> {
    let api_key = cfg.resolve_api_key()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|err| AgentError::Provider(err.to_string()))?;

    match cfg.kind {
        AgentProviderKind::Gemini => request_gemini_streaming(
            &client,
            &api_key,
            cfg,
            mode,
            system_prompt,
            history,
            on_delta,
        ),
        AgentProviderKind::OpenAi | AgentProviderKind::OpenRouter | AgentProviderKind::Ollama => {
            request_openai_streaming(
                &client,
                &api_key,
                cfg,
                mode,
                system_prompt,
                history,
                on_delta,
            )
        }
        AgentProviderKind::Anthropic => request_anthropic_streaming(
            &client,
            &api_key,
            cfg,
            mode,
            system_prompt,
            history,
            on_delta,
        ),
    }
}

/// Convenience non-streaming wrapper kept for callers/tests.
///
/// # Errors
///
/// Returns [`AgentError`] on missing configuration, network error, or malformed response.
pub fn request_provider_step(
    cfg: &ProviderRequestConfig,
    system_prompt: &str,
    history: &[AgentTurnMessage],
) -> Result<ProviderStepResponse, AgentError> {
    request_provider_step_streaming(cfg, AgentMode::Write, system_prompt, history, &mut |_| {})
}

#[expect(clippy::too_many_lines)]
fn request_gemini_streaming(
    client: &reqwest::blocking::Client,
    api_key: &str,
    cfg: &ProviderRequestConfig,
    mode: AgentMode,
    system_prompt: &str,
    history: &[AgentTurnMessage],
    on_delta: &mut dyn FnMut(&str),
) -> Result<ProviderStepResponse, AgentError> {
    let model = cfg.effective_model();
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse&key={api_key}"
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
            "functionDeclarations": tool_definitions_for_mode(mode)
        }]
    });

    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().unwrap_or_default();
        return Err(AgentError::Provider(format!("HTTP {status}: {text}")));
    }

    let mut full_text = String::new();
    let mut tool_calls = Vec::new();
    let mut input_tokens = 0_u64;
    let mut output_tokens = 0_u64;

    let reader = BufReader::new(resp);
    for line in reader.lines().map_while(Result::ok) {
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        let Ok(payload) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(usage) = payload.get("usageMetadata") {
            if let Some(p) = usage.get("promptTokenCount").and_then(Value::as_u64) {
                input_tokens = p;
            }
            if let Some(c) = usage.get("candidatesTokenCount").and_then(Value::as_u64) {
                output_tokens = c;
            }
        }
        if let Some(parts) = payload
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
        {
            for part in parts {
                if let Some(t) = part.get("text").and_then(Value::as_str)
                    && !t.is_empty()
                {
                    full_text.push_str(t);
                    on_delta(t);
                }
                if let Some(fc) = part.get("functionCall")
                    && let Some(name) = fc.get("name").and_then(Value::as_str)
                {
                    let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                    let idx = tool_calls.len();
                    tool_calls.push(ProviderToolCall {
                        id: format!("call_{idx}_{name}"),
                        name: name.to_owned(),
                        args,
                    });
                }
            }
        }
    }

    Ok(ProviderStepResponse {
        text: full_text,
        tool_calls,
        input_tokens,
        output_tokens,
    })
}

#[expect(clippy::too_many_lines)]
fn request_openai_streaming(
    client: &reqwest::blocking::Client,
    api_key: &str,
    cfg: &ProviderRequestConfig,
    mode: AgentMode,
    system_prompt: &str,
    history: &[AgentTurnMessage],
    on_delta: &mut dyn FnMut(&str),
) -> Result<ProviderStepResponse, AgentError> {
    let url = format!("{}/chat/completions", cfg.openai_base_url());
    let model = cfg.effective_model();

    let messages = build_openai_messages(system_prompt, history);
    let tools: Vec<Value> = tool_definitions_for_mode(mode)
        .into_iter()
        .map(|def| json!({ "type": "function", "function": def }))
        .collect();

    let mut body = json!({
        "model": model,
        "messages": messages,
        "tools": tools,
        "stream": true,
    });
    if matches!(
        cfg.kind,
        AgentProviderKind::OpenAi | AgentProviderKind::OpenRouter
    ) {
        body["stream_options"] = json!({ "include_usage": true });
    }

    let mut req = client.post(&url).json(&body);
    if !api_key.is_empty() {
        req = req.bearer_auth(api_key);
    }
    if matches!(cfg.kind, AgentProviderKind::OpenRouter) {
        req = req.header("X-Title", "Folio Desktop");
    }

    let resp = req
        .send()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().unwrap_or_default();
        return Err(AgentError::Provider(format!("HTTP {status}: {text}")));
    }

    let mut full_text = String::new();
    let mut partial_calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
    let mut input_tokens = 0_u64;
    let mut output_tokens = 0_u64;

    let reader = BufReader::new(resp);
    for line in reader.lines().map_while(Result::ok) {
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            break;
        }
        let Ok(payload) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(usage) = payload.get("usage") {
            if let Some(p) = usage.get("prompt_tokens").and_then(Value::as_u64) {
                input_tokens = p;
            }
            if let Some(c) = usage.get("completion_tokens").and_then(Value::as_u64) {
                output_tokens = c;
            }
        }
        let Some(delta) = payload.pointer("/choices/0/delta") else {
            continue;
        };
        if let Some(chunk) = delta.get("content").and_then(Value::as_str)
            && !chunk.is_empty()
        {
            full_text.push_str(chunk);
            on_delta(chunk);
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for call in calls {
                let idx = call
                    .get("index")
                    .and_then(Value::as_u64)
                    .map_or(0, |n| usize::try_from(n).unwrap_or(0));
                let entry = partial_calls
                    .entry(idx)
                    .or_insert_with(|| (String::new(), String::new(), String::new()));
                if let Some(id) = call.get("id").and_then(Value::as_str) {
                    entry.0.push_str(id);
                }
                if let Some(func) = call.get("function") {
                    if let Some(name) = func.get("name").and_then(Value::as_str) {
                        entry.1.push_str(name);
                    }
                    if let Some(args) = func.get("arguments").and_then(Value::as_str) {
                        entry.2.push_str(args);
                    }
                }
            }
        }
    }

    let tool_calls = partial_calls
        .into_iter()
        .filter(|(_, (_, name, _))| !name.is_empty())
        .map(|(idx, (id, name, args_str))| {
            let call_id = if id.is_empty() {
                format!("call_{idx}_{name}")
            } else {
                id
            };
            let args: Value = serde_json::from_str(&args_str).unwrap_or_else(|_| json!({}));
            ProviderToolCall {
                id: call_id,
                name,
                args,
            }
        })
        .collect();

    Ok(ProviderStepResponse {
        text: full_text,
        tool_calls,
        input_tokens,
        output_tokens,
    })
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

#[expect(clippy::too_many_lines)]
fn request_anthropic_streaming(
    client: &reqwest::blocking::Client,
    api_key: &str,
    cfg: &ProviderRequestConfig,
    mode: AgentMode,
    system_prompt: &str,
    history: &[AgentTurnMessage],
    on_delta: &mut dyn FnMut(&str),
) -> Result<ProviderStepResponse, AgentError> {
    let model = cfg.effective_model();
    let messages = build_anthropic_messages(history);
    let tools: Vec<Value> = tool_definitions_for_mode(mode)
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
        "stream": true,
    });

    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .map_err(|err| AgentError::Provider(err.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().unwrap_or_default();
        return Err(AgentError::Provider(format!("HTTP {status}: {text}")));
    }

    let mut full_text = String::new();
    let mut partial_calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
    let mut input_tokens = 0_u64;
    let mut output_tokens = 0_u64;

    let reader = BufReader::new(resp);
    for line in reader.lines().map_while(Result::ok) {
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        let Ok(payload) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        match payload.get("type").and_then(Value::as_str) {
            Some("message_start") => {
                if let Some(p) = payload
                    .pointer("/message/usage/input_tokens")
                    .and_then(Value::as_u64)
                {
                    input_tokens = p;
                }
            }
            Some("message_delta") => {
                if let Some(c) = payload
                    .pointer("/usage/output_tokens")
                    .and_then(Value::as_u64)
                {
                    output_tokens = c;
                }
            }
            Some("content_block_start") => {
                let idx = payload
                    .get("index")
                    .and_then(Value::as_u64)
                    .map_or(0, |n| usize::try_from(n).unwrap_or(0));
                if let Some(block) = payload.get("content_block")
                    && block.get("type").and_then(Value::as_str) == Some("tool_use")
                {
                    let id = block
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("tool_use")
                        .to_owned();
                    let name = block
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    partial_calls.insert(idx, (id, name, String::new()));
                }
            }
            Some("content_block_delta") => {
                let idx = payload
                    .get("index")
                    .and_then(Value::as_u64)
                    .map_or(0, |n| usize::try_from(n).unwrap_or(0));
                if let Some(delta) = payload.get("delta") {
                    match delta.get("type").and_then(Value::as_str) {
                        Some("text_delta") => {
                            if let Some(chunk) = delta.get("text").and_then(Value::as_str)
                                && !chunk.is_empty()
                            {
                                full_text.push_str(chunk);
                                on_delta(chunk);
                            }
                        }
                        Some("input_json_delta") => {
                            if let Some(chunk) = delta.get("partial_json").and_then(Value::as_str)
                                && let Some(entry) = partial_calls.get_mut(&idx)
                            {
                                entry.2.push_str(chunk);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    let tool_calls = partial_calls
        .into_values()
        .filter(|(_, name, _)| !name.is_empty())
        .map(|(id, name, args_str)| {
            let args: Value = serde_json::from_str(&args_str).unwrap_or_else(|_| json!({}));
            ProviderToolCall { id, name, args }
        })
        .collect();

    Ok(ProviderStepResponse {
        text: full_text,
        tool_calls,
        input_tokens,
        output_tokens,
    })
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
