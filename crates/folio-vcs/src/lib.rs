//! Version control system abstraction and Git CLI provider for Folio.

mod git;
mod model;

pub use git::GitCliProvider;
pub use model::{FileDiff, FileStatus, FileStatusEntry, RepoStatus, VcsError, VcsProvider};
