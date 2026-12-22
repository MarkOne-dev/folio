//! Bounded Context: **AI Agent & Orchestration** (`folio-agent`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Core agent domain errors, states, and contracts (zero I/O).
//! - [`application`]: Agent turn runtime and workspace migration inspection.
//! - [`infrastructure`]: ACP stdio client, LLM HTTP providers, FS tools, skills, and thread persistence.
//! - [`presentation`]: Prompt DTOs, syntactic validation, error mapping, and `AgentController`.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;

pub use domain::AgentError;
