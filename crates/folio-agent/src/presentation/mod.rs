//! Presentation layer for `folio-agent`: DTOs, syntactic validation, and `AgentController`.

use serde::{Deserialize, Serialize};

use crate::domain::AgentError;

/// Standardized error DTO for agent operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentErrorDto {
    /// Machine-readable error kind (`config`, `provider`, `io`, `domain`).
    pub kind: &'static str,
    /// Human-readable error message.
    pub message: String,
}

impl From<&AgentError> for AgentErrorDto {
    fn from(err: &AgentError) -> Self {
        let kind = match err {
            AgentError::Config(_) => "config",
            AgentError::Provider(_) => "provider",
            AgentError::Io(_) => "io",
            AgentError::Domain(_) => "domain",
        };
        Self {
            kind,
            message: err.to_string(),
        }
    }
}

/// Request DTO for submitting a prompt to an agent thread.
#[derive(Debug, Clone, Deserialize)]
pub struct SubmitPromptRequest {
    /// Raw prompt text.
    pub prompt: String,
}

impl SubmitPromptRequest {
    /// Performs syntactic validation (non-empty trimmed prompt).
    ///
    /// # Errors
    /// Returns [`AgentErrorDto`] if `prompt` is empty or whitespace-only.
    pub fn normalized_prompt(&self) -> Result<&str, AgentErrorDto> {
        let trimmed = self.prompt.trim();
        if trimmed.is_empty() {
            return Err(AgentErrorDto {
                kind: "validation",
                message: "prompt cannot be empty".to_owned(),
            });
        }
        Ok(trimmed)
    }
}

/// Presentation controller for `folio-agent`.
pub struct AgentController;

impl AgentController {
    /// Validates a [`SubmitPromptRequest`] syntactically before dispatching an agent turn.
    ///
    /// # Errors
    /// Returns [`AgentErrorDto`] if the prompt is blank.
    pub fn validate_prompt(request: &SubmitPromptRequest) -> Result<&str, AgentErrorDto> {
        request.normalized_prompt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_prompt_rejects_blank_input() {
        let req = SubmitPromptRequest {
            prompt: "   \n  ".to_owned(),
        };
        assert!(AgentController::validate_prompt(&req).is_err());
    }
}
