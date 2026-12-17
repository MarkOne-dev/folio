use std::path::PathBuf;

use folio_kernel::DocumentId;
use thiserror::Error;

/// Errors produced by workspace discovery, buffer edits, and file watching.
#[derive(Debug, Error)]
pub enum WorkspaceError {
    /// Workspace root directory does not exist or is not a directory.
    #[error("workspace root is not a valid directory: {0}")]
    InvalidRoot(PathBuf),

    /// Attempted to access a path outside the workspace root.
    #[error("path escapes workspace root: {0}")]
    PathOutsideWorkspace(PathBuf),

    /// Requested buffer is not currently open.
    #[error("buffer not open: {0}")]
    BufferNotFound(DocumentId),

    /// Requested byte range is out of bounds or not on UTF-8 character boundaries.
    #[error("invalid byte range [{start}..{end}] for buffer of length {len}")]
    InvalidByteRange {
        /// Requested start offset in bytes.
        start: usize,
        /// Requested end offset in bytes.
        end: usize,
        /// Total buffer length in bytes.
        len: usize,
    },

    /// Filesystem watcher failed to initialize or watch a directory.
    #[error("watcher error: {0}")]
    Watcher(#[from] notify::Error),

    /// Underlying filesystem error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
