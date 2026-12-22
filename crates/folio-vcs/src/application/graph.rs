//! Pure-Rust commit lane and edge computation for rendering a visual Git branch graph.

use crate::CommitSummary;

/// A directed visual edge connecting a lane in the current row to a lane in the next row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphEdge {
    /// Source lane index at this commit row's midpoint.
    pub from_lane: usize,
    /// Destination lane index at the bottom of this row (matching the next row's incoming lane).
    pub to_lane: usize,
    /// Lane index whose palette color should be used for this edge.
    pub color_lane: usize,
}

/// A commit paired with its computed lane and edge geometry for graph rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    /// Commit metadata.
    pub commit: CommitSummary,
    /// Zero-based horizontal lane index for this commit's node.
    pub lane: usize,
    /// Total active lane slots on this row (at least `lane + 1`).
    pub active_lanes: usize,
    /// Whether each slot index has an incoming branch line from the row above.
    pub incoming_lanes: Vec<bool>,
    /// Visual edges from this row's midpoint down to the next row.
    pub outgoing_edges: Vec<GraphEdge>,
    /// Whether each slot index has a continuing branch line passing through this row.
    pub lane_lines: Vec<bool>,
}

/// Assigns stable visual lanes and parent-child edges to a list of commits.
#[must_use]
pub fn layout_graph(commits: Vec<CommitSummary>) -> Vec<GraphRow> {
    let mut active: Vec<Option<String>> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());

    for commit in commits {
        let incoming_lanes: Vec<bool> = active.iter().map(Option::is_some).collect();

        // Find all lanes currently expecting this commit hash.
        let matching_lanes: Vec<usize> = active
            .iter()
            .enumerate()
            .filter_map(|(idx, slot)| (slot.as_deref() == Some(commit.hash.as_str())).then_some(idx))
            .collect();

        let lane = if let Some(&first_match) = matching_lanes.first() {
            first_match
        } else if let Some(empty) = active.iter().position(Option::is_none) {
            active[empty] = Some(commit.hash.clone());
            empty
        } else {
            active.push(Some(commit.hash.clone()));
            active.len() - 1
        };

        let lane_lines: Vec<bool> = active.iter().map(Option::is_some).collect();
        let mut outgoing_edges = Vec::new();

        // Collapsing lanes (branches that forked from this commit and now converge onto `lane`)
        // draw incoming curves from their upper lane? No: in `top -> bottom` (newest -> oldest),
        // multiple children expecting the same parent (`matching_lanes`) converge INTO `lane` at this row!
        // We record those converging lanes as incoming, and free the duplicate slots.
        for &dup_lane in matching_lanes.iter().skip(1) {
            active[dup_lane] = None;
        }

        // Continuing pass-through lanes (every active slot other than `lane`).
        for (idx, slot) in active.iter().enumerate() {
            if idx != lane && slot.is_some() {
                outgoing_edges.push(GraphEdge {
                    from_lane: idx,
                    to_lane: idx,
                    color_lane: idx,
                });
            }
        }

        // Advance `lane` to its first parent, or merge into an already-tracked lane if that parent
        // is already expected by another branch.
        if let Some(first_parent) = commit.parents.first() {
            if let Some(existing_parent_lane) = active
                .iter()
                .enumerate()
                .find_map(|(idx, slot)| {
                    (idx != lane && slot.as_deref() == Some(first_parent.as_str())).then_some(idx)
                })
            {
                active[lane] = None;
                outgoing_edges.push(GraphEdge {
                    from_lane: lane,
                    to_lane: existing_parent_lane,
                    color_lane: lane,
                });
            } else {
                active[lane] = Some(first_parent.clone());
                outgoing_edges.push(GraphEdge {
                    from_lane: lane,
                    to_lane: lane,
                    color_lane: lane,
                });
            }
        } else {
            active[lane] = None;
        }

        // Open or reuse lanes for additional merge parents (2nd, 3rd, ... parents).
        for extra_parent in commit.parents.iter().skip(1) {
            let target_lane = if let Some(existing) = active
                .iter()
                .position(|slot| slot.as_deref() == Some(extra_parent.as_str()))
            {
                existing
            } else if let Some(empty) = active.iter().position(Option::is_none) {
                active[empty] = Some(extra_parent.clone());
                empty
            } else {
                active.push(Some(extra_parent.clone()));
                active.len() - 1
            };
            outgoing_edges.push(GraphEdge {
                from_lane: lane,
                to_lane: target_lane,
                color_lane: target_lane,
            });
        }

        while active.last().is_some_and(Option::is_none) {
            active.pop();
        }

        let max_outgoing_lane = outgoing_edges
            .iter()
            .map(|e| e.from_lane.max(e.to_lane))
            .max()
            .unwrap_or(0);
        let active_lanes = incoming_lanes
            .len()
            .max(lane + 1)
            .max(max_outgoing_lane + 1);

        rows.push(GraphRow {
            commit,
            lane,
            active_lanes,
            incoming_lanes,
            outgoing_edges,
            lane_lines,
        });
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(hash: &str, parents: &[&str]) -> CommitSummary {
        CommitSummary {
            hash: hash.to_owned(),
            short_hash: hash.chars().take(7).collect(),
            parents: parents.iter().map(|p| (*p).to_owned()).collect(),
            refs: Vec::new(),
            author_name: "Dev".to_owned(),
            author_email: "dev@example.com".to_owned(),
            relative_date: "1m ago".to_owned(),
            subject: format!("commit {hash}"),
        }
    }

    #[test]
    fn computes_merge_and_fork_edges_cleanly() {
        // c4 (merge c3 + c2) -> c3 -> c2 -> c1 (root)
        let rows = layout_graph(vec![
            commit("c4", &["c3", "c2"]),
            commit("c3", &["c1"]),
            commit("c2", &["c1"]),
            commit("c1", &[]),
        ]);

        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].lane, 0);
        assert_eq!(rows[0].incoming_lanes, Vec::<bool>::new());
        assert_eq!(
            rows[0].outgoing_edges,
            vec![
                GraphEdge {
                    from_lane: 0,
                    to_lane: 0,
                    color_lane: 0
                },
                GraphEdge {
                    from_lane: 0,
                    to_lane: 1,
                    color_lane: 1
                },
            ]
        );

        // c2's first parent c1 is already tracked in lane 0, so lane 1 curves into lane 0.
        assert_eq!(rows[2].lane, 1);
        assert!(rows[2].outgoing_edges.contains(&GraphEdge {
            from_lane: 1,
            to_lane: 0,
            color_lane: 1
        }));

        // Root commit has no outgoing edges.
        assert_eq!(rows[3].lane, 0);
        assert_eq!(rows[3].outgoing_edges, Vec::<GraphEdge>::new());
    }
}
