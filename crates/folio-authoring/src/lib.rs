//! Bounded Context: **Workspace & Document Authoring** (`folio-authoring`).
//!
//! Organized in strict 4-layer DDD + Hexagonal Ports & Adapters:
//! - [`domain`]: Core workspace/document contracts & ports (zero I/O).
//! - [`application`]: Project scaffolding & document compilation runtime ([`runtime`]).
//! - [`infrastructure`]: Concrete [`workspace`] adapter and pluggable compiler [`engines`] ([`typst`]).
//! - [`presentation`]: Request DTOs, syntactic validation, error mapping, and [`AuthoringController`].

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;

pub use application::runtime;
pub use infrastructure::{engines, typst, workspace};
