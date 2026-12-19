//! Version control bounded context UI components, state, and views.

pub(crate) mod charts;
pub(crate) mod panel;
pub(crate) mod state;
pub(crate) mod views;

pub(crate) use panel::{ActiveDiff, CommitDiffStatus, GitChartKind, GitSidebarTab};
