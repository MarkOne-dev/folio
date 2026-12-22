use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};

use serde_json::{Value, json};

use crate::AgentError;
use crate::infrastructure::tools::{AgentMode, tool_definitions_for_mode};

use super::{
    AgentProviderKind, AgentTurnMessage, ProviderRequestConfig, ProviderStepResponse,
    ProviderToolCall,
};

#[expect(clippy::too_many_lines)]
pub(super) fn request_gemini_streaming(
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
pub(super) fn request_openai_streaming(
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
pub(super) fn request_anthropic_streaming(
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
