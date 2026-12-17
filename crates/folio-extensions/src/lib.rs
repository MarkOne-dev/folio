//! Bounded Context: **Extensions & Registries** (`folio-extensions`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Pure entities, value objects, compatibility rules, and port traits (zero I/O).
//! - [`application`]: Use cases and query handlers orchestrating domain rules via ports.
//! - [`infrastructure`]: Concrete filesystem cache and HTTP registry adapters.
//! - [`presentation`]: Framework-agnostic Request/Response DTOs, syntactic validation, error mapping, and controller.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;
