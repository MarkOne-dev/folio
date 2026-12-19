//! Application layer for Version Control (`folio-vcs`).

pub mod graph;

use std::path::Path;

use crate::domain::{VcsError, VcsProvider};
pub use graph::{GraphEdge, GraphRow, layout_graph};

/// Commits staged changes via [`VcsProvider`] after verifying a non-empty message.
///
/// # Errors
/// Returns [`VcsError`] if the message is blank or the provider fails.
pub fn commit_changes<P: VcsProvider>(
    provider: &P,
    repo_root: &Path,
    message: &str,
) -> Result<String, VcsError> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err(VcsError::CommandFailed {
            message: "commit message cannot be empty".to_owned(),
        });
    }
    provider.commit(repo_root, trimmed)
}
