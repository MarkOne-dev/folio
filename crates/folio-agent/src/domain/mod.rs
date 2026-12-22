//! Domain layer for the AI Agent & Orchestration Bounded Context (zero I/O).

use folio_kernel::DomainError;
use thiserror::Error;

/// Errors emitted by the `folio-agent` bounded context.
#[derive(Debug, Error)]
pub enum AgentError {
    /// Filesystem I/O failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// HTTP or JSON error communicating with an LLM provider.
    #[error("provider request failed: {0}")]
    Provider(String),
    /// Missing API key or invalid configuration.
    #[error("configuration error: {0}")]
    Config(String),
    /// Error propagated from a shared domain/extension layer.
    #[error(transparent)]
    Domain(#[from] DomainError),
}

/// High-level lifecycle state of an agent thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentThreadStatus {
    /// Waiting for user prompt.
    Idle,
    /// Executing an LLM turn or tool call.
    Running,
    /// Waiting for interactive user permission on a tool call.
    AwaitingPermission,
}
