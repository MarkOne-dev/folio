use thiserror::Error;

use crate::{DocumentFormat, DocumentId};

/// Errors returned by core document, engine, and analyzer operations.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Requested document could not be found in the workspace.
    #[error("document not found: {0}")]
    DocumentNotFound(DocumentId),

    /// No registered engine supports the document format.
    #[error("unsupported document format: {0:?}")]
    UnsupportedFormat(DocumentFormat),

    /// A document engine failed to compile or render the document.
    #[error("{engine} engine failed: {reason}")]
    EngineFailure {
        /// Identifier of the failing engine.
        engine: String,
        /// Technical reason for logs and diagnostics.
        reason: String,
    },

    /// Operation was cancelled before completion.
    #[error("operation cancelled")]
    Cancelled,

    /// Underlying filesystem or I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
