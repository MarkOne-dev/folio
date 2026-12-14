//! Workspace discovery, in-memory rope buffers, and filesystem watching for Folio.

mod buffer;
mod error;

pub use buffer::DocumentBuffer;
pub use error::WorkspaceError;
pub use folio_core;
