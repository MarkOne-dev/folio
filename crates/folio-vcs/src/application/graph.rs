//! Pure-Rust commit lane computation for rendering a visual Git branch graph.

use crate::CommitSummary;

/// A commit paired with its computed lane geometry for graph rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    /// Commit metadata.
    pub commit: CommitSummary,
    /// Zero-based horizontal lane index for this commit's node.
    pub lane: usize,
    /// Total active lane slots on this row (at least `lane + 1`).
    pub active_lanes: usize,
    /// Whether each slot index has a continuing branch line passing through this row.
    pub lane_lines: Vec<bool>,
}

/// Assigns stable visual lanes to a topologically/date-ordered list of commits.
#[must_use]
pub fn layout_graph(commits: Vec<CommitSummary>) -> Vec<GraphRow> {
    let mut active: Vec<Option<String>> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());

    for commit in commits {
        let lane = if let Some(idx) = active
            .iter()
            .position(|slot| slot.as_deref() == Some(commit.hash.as_str()))
        {
            idx
        } else if let Some(empty) = active.iter().position(Option::is_none) {
            active[empty] = Some(commit.hash.clone());
            empty
        } else {
            active.push(Some(commit.hash.clone()));
            active.len() - 1
        };

        let lane_lines: Vec<bool> = active.iter().map(Option::is_some).collect();
        let active_lanes = lane_lines.len().max(lane + 1);

        // Advance lane to first parent, or free it at root commits.
        active[lane] = commit.parents.first().cloned();

        // Collapse duplicate references to the same commit across lanes.
        for (idx, slot) in active.iter_mut().enumerate() {
            if idx != lane && slot.as_deref() == Some(commit.hash.as_str()) {
                *slot = None;
            }
        }

        // Open new lanes for additional merge parents not already tracked.
        for extra_parent in commit.parents.iter().skip(1) {
            let already_tracked = active
                .iter()
                .any(|slot| slot.as_deref() == Some(extra_parent.as_str()));
            if !already_tracked {
                if let Some(empty) = active.iter().position(Option::is_none) {
                    active[empty] = Some(extra_parent.clone());
                } else {
                    active.push(Some(extra_parent.clone()));
                }
            }
        }

        while active.last().is_some_and(Option::is_none) {
            active.pop();
        }

        rows.push(GraphRow {
            commit,
            lane,
            active_lanes,
            lane_lines,
        });
    }

    rows
}
