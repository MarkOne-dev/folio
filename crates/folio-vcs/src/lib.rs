//! Version control system abstraction and Git CLI provider for Folio.

mod model;

pub use model::{FileDiff, FileStatus, FileStatusEntry, RepoStatus, VcsError, VcsProvider};
