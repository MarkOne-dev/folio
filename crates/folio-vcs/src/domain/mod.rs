//! Domain layer for Version Control (`folio-vcs`, zero I/O).

mod model;

pub use model::{
    BranchInfo, CommitDetail, CommitFileStat, CommitSummary, FileDiff, FileStatus, FileStatusEntry,
    RepoStatus, VcsError, VcsProvider,
};
