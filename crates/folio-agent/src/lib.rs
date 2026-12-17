//! Workspace-aware agentic runtime, open-standard skills (`AGENTS.md` / `SKILL.md`),
//! safe file tools with checkpoints, and project migration detection for Folio.

pub mod acp;
pub use folio_extensions::infrastructure::{acp_registry, icon_theme_registry, lsp_registry};
pub mod lsp;
pub mod migration;
pub mod provider;
pub mod runtime;
pub mod skills;
pub mod threads;
pub mod tools;

use thiserror::Error;

/// Errors emitted by [`folio-agent`](crate).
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
    Domain(#[from] folio_kernel::DomainError),
}
