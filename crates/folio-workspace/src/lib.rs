//! Workspace discovery, in-memory rope buffers, and filesystem watching for Folio.

mod buffer;
mod error;
mod workspace;

pub use buffer::DocumentBuffer;
pub use error::WorkspaceError;
pub use folio_core;
pub use workspace::{DocumentEntry, Workspace};
