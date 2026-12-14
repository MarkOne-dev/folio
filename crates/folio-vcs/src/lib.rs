//! Version control system abstraction and Git CLI provider for Folio.

mod git;
mod graph;
mod model;

pub use git::GitCliProvider;
pub use graph::{GraphRow, layout_graph};
pub use model::{
    BranchInfo, CommitDetail, CommitFileStat, CommitSummary, FileDiff, FileStatus, FileStatusEntry,
    RepoStatus, VcsError, VcsProvider,
};
