//! Bounded Context: **Integrated Terminal** (`folio-terminal`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Terminal value objects (`TerminalSize`, `TerminalSpec`) and [`TerminalPort`] (zero I/O).
//! - [`application`]: Session lifecycle, input, and resize use cases.
//! - [`infrastructure`]: `portable-pty` & shell detection adapter.
//! - [`presentation`]: Request DTOs, syntactic validation, and [`TerminalController`].

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;
