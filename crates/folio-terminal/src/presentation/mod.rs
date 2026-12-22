//! Presentation layer for `folio-terminal`: DTOs, syntactic validation, and [`TerminalController`].

use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

use crate::application::resize_terminal;
use crate::domain::{TerminalPort, TerminalSize};

/// Standardized presentation error for terminal operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TerminalErrorDto {
    /// Machine-readable error kind.
    pub kind: &'static str,
    /// Human-readable error message.
    pub message: String,
}

impl From<DomainError> for TerminalErrorDto {
    fn from(err: DomainError) -> Self {
        let kind = match &err {
            DomainError::Validation(_) => "invalid_input",
            DomainError::Conflict(_) => "exited",
            DomainError::NotFound(_) => "not_found",
            DomainError::UnsupportedPlatform(_) => "unsupported_platform",
            DomainError::Infrastructure(_) => "io_error",
        };
        Self {
            kind,
            message: err.to_string(),
        }
    }
}

/// Request DTO for resizing a terminal view.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ResizeTerminalRequest {
    /// Requested columns.
    pub cols: u16,
    /// Requested rows.
    pub rows: u16,
}

impl ResizeTerminalRequest {
    /// Performs syntactic bounds validation before invoking application use cases.
    ///
    /// # Errors
    /// Returns [`TerminalErrorDto`] if dimensions are below `10x4`.
    pub fn validated(self) -> Result<TerminalSize, TerminalErrorDto> {
        if self.cols < 10 || self.rows < 4 {
            return Err(TerminalErrorDto {
                kind: "invalid_input",
                message: "terminal dimensions must be at least 10x4".to_owned(),
            });
        }
        Ok(TerminalSize {
            cols: self.cols,
            rows: self.rows,
        })
    }
}

/// Presentation controller for terminal operations.
pub struct TerminalController;

impl TerminalController {
    /// Validates [`ResizeTerminalRequest`] and delegates to [`resize_terminal`].
    ///
    /// # Errors
    /// Returns [`TerminalErrorDto`] on validation or PTY error.
    pub fn resize<P: TerminalPort>(
        port: &P,
        request: ResizeTerminalRequest,
    ) -> Result<(), TerminalErrorDto> {
        let size = request.validated()?;
        resize_terminal(port, size).map_err(TerminalErrorDto::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_rejects_tiny_dimensions_at_presentation_layer() {
        let req = ResizeTerminalRequest { cols: 2, rows: 1 };
        assert!(req.validated().is_err());
    }
}
