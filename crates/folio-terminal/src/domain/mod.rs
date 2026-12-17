//! Domain layer for Integrated Terminal (`folio-terminal`, zero I/O).

use std::path::PathBuf;

use folio_kernel::DomainResult;

/// Dimensions of a terminal grid in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    /// Column count.
    pub cols: u16,
    /// Row count.
    pub rows: u16,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self { cols: 80, rows: 24 }
    }
}

/// Specification for spawning a terminal session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalSpec {
    /// Optional explicit shell executable (defaults to system `$SHELL`).
    pub shell: Option<String>,
    /// Working directory for the shell process.
    pub cwd: PathBuf,
    /// Initial grid size.
    pub size: TerminalSize,
}

/// Domain port for interacting with an active PTY session.
pub trait TerminalPort {
    /// Sends raw UTF-8/ANSI bytes to the terminal process.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] on write failure.
    fn write_bytes(&self, bytes: &[u8]) -> DomainResult<()>;

    /// Resizes the PTY grid.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] on resize failure.
    fn resize(&self, size: TerminalSize) -> DomainResult<()>;

    /// Returns `true` if the underlying shell process is still running.
    fn is_alive(&self) -> bool;
}
