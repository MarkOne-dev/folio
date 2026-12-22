//! Helper types, visual branch graph lanes, and Commit Detail view for Source Control.

use std::path::PathBuf;

use folio_vcs::FileStatus;
use gpui_kit::SharedString;

/// Active tab displayed inside the Source Control sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitSidebarTab {
    /// Working tree staged and unstaged changes.
    #[default]
    Changes,
    /// Linear commit history list (commits only).
    History,
    /// Visual commit graph / branch tree across branches.
    Graph,
    /// Interactive Git analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`).
    Charts,
}

/// Selected plot filter inside the Git Charts view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitChartKind {
    /// Show all Git plots together.
    #[default]
    All,
    /// Commit activity trend (`AreaChart` Visitors-style).
    CommitActivity,
    /// Commits grouped by author (`BarChart`).
    Authors,
    /// Working tree file status breakdown (`PieChart` donut).
    WorkingTree,
    /// Cumulative commit count over history (`LineChart`).
    CommitGrowth,
}

/// Compact single-character badge letter representing a Git file status.
#[must_use]
pub const fn status_letter(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Added => "A",
        FileStatus::Modified => "M",
        FileStatus::Deleted => "D",
        FileStatus::Renamed => "R",
        FileStatus::Untracked => "U",
        FileStatus::Conflicted => "C",
    }
}

/// Identifies a file currently displayed in the main Diff viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveDiff {
    /// Repository-relative path of the diffed file.
    pub path: PathBuf,
    /// Whether the diff compares staged index vs `HEAD`.
    pub staged: bool,
    /// Display label shown in the diff header.
    pub label: SharedString,
}

mod commit_detail;
mod graph;
pub use commit_detail::render_commit_detail;
pub use graph::{
    CommitDetailActions, CommitDetailLabels, CommitDiffStatus, lane_color, render_git_ref_badges,
    render_graph_lanes_sized, render_uncommitted_graph_lane,
};
