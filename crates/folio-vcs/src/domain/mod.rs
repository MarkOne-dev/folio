//! Domain layer for Version Control (`folio-vcs`, zero I/O).

mod model;

pub use model::{
    BlameLine, BranchInfo, CommitDetail, CommitFileStat, CommitSummary, ContributorStat, FileDiff,
    FileStatus, FileStatusEntry, PeriodChurnPoint, RepoInsights, RepoStatus, VcsError, VcsProvider,
};
