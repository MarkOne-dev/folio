//! Bounded Context: **Version Control** (`folio-vcs`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Repository entities, diff/status models, and [`VcsProvider`] port (zero I/O).
//! - [`application`]: Commit orchestration and commit-graph layout use cases.
//! - [`infrastructure`]: Concrete [`GitCliProvider`] adapter.
//! - [`presentation`]: Request DTOs, syntactic validation, error mapping, and [`VcsController`].

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;

pub use application::{GraphEdge, GraphRow, layout_graph};
pub use domain::{
    BlameLine, BranchInfo, CommitDetail, CommitFileStat, CommitSummary, ContributorStat, FileDiff,
    FileStatus, FileStatusEntry, PeriodChurnPoint, RepoInsights, RepoStatus, VcsError, VcsProvider,
};
pub use infrastructure::GitCliProvider;
