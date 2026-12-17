//! Presentation layer for the Version Control (`folio-vcs`) Bounded Context.

pub mod panel;

pub use panel::{
    ActiveDiff, CommitDetailActions, CommitDetailLabels, CommitDiffStatus, GitSidebarTab,
    lane_color, render_commit_detail, render_graph_lanes, status_letter,
};
