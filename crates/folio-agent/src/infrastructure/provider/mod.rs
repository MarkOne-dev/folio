//! LLM provider adapters (Gemini, OpenAI-compatible, Anthropic, `OpenRouter`, Ollama)
//! with real-time SSE streaming, token usage reporting, and model discovery.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AgentError;
use crate::infrastructure::tools::AgentMode;


mod backends;
use backends::{request_anthropic_streaming, request_gemini_streaming, request_openai_streaming};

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
