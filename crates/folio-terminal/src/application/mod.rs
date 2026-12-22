//! Application layer: Use cases for `folio-terminal`.

use folio_kernel::{DomainError, DomainResult};

use crate::domain::{TerminalPort, TerminalSize};

/// Sends input bytes to an active [`TerminalPort`].
///
/// # Errors
/// Returns [`DomainError::Conflict`] if the session already exited.
pub fn send_terminal_input<P: TerminalPort>(port: &P, bytes: &[u8]) -> DomainResult<()> {
    if !port.is_alive() {
        return Err(DomainError::Conflict(
            "terminal process has already exited".to_owned(),
        ));
    }
    if bytes.is_empty() {
        return Ok(());
    }
    port.write_bytes(bytes)
}

/// Resizes an active [`TerminalPort`] after validating minimum cell dimensions.
///
/// # Errors
/// Returns [`DomainError::Validation`] if `cols` or `rows` is zero.
pub fn resize_terminal<P: TerminalPort>(port: &P, size: TerminalSize) -> DomainResult<()> {
    if size.cols == 0 || size.rows == 0 {
        return Err(DomainError::Validation(
            "terminal dimensions must be greater than zero".to_owned(),
        ));
    }
    port.resize(size)
}
