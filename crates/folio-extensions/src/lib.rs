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

pub(crate) fn hide_windows_console(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}
