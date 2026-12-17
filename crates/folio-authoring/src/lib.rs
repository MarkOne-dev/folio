//! Bounded Context: **Workspace & Document Authoring** (`folio-authoring`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Core workspace/document contracts & ports (zero I/O).
//! - [`application`]: Project scaffolding & document compilation use cases.
//! - [`infrastructure`]: Concrete adapters wrapping `folio-workspace`, `folio-engine-typst`, and `folio-runtime`.
//! - [`presentation`]: Request DTOs, syntactic validation, error mapping, and [`AuthoringController`].

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;
