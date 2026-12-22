//! Source Control analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`, `RadarChart`)
//! and contributor insights with profile avatars and code-churn (`+`/`-`) metrics.

mod render;
mod widgets;

use std::collections::BTreeMap;

use crate::shell::FolioShell;
use crate::vcs::panel::lane_color;
use folio_vcs::FileStatus;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::{Context, Hsla, SharedString};

#[derive(Clone)]
pub(super) struct ActivityPoint {
    label: SharedString,
    commits: f64,
    churn_k: f64,
    cumulative: f64,
}

#[derive(Clone)]
pub(super) struct NetChurnBar {
    label: SharedString,
    net: f64,
    additions: u64,
    deletions: u64,
}

#[derive(Clone)]
pub(super) struct AuthorBar {
    author: SharedString,
    commits: f64,
    additions: u64,
    deletions: u64,
    color: Hsla,
}

#[derive(Clone)]
pub(super) struct StatusSlice {
    label: SharedString,
    count: f32,
    color: Hsla,
}

#[derive(Clone)]
pub(super) struct RadarAxisPoint {
    axis: SharedString,
    first: f64,
    second: f64,
}

impl FolioShell {
    pub(super) fn build_activity_points(&self, max_buckets: usize) -> Vec<ActivityPoint> {
        if let Some(insights) = &self.repo_insights
            && !insights.timeline.is_empty()
        {
            let total = insights.timeline.len();
            let start = total.saturating_sub(max_buckets);
            let mut running = 0.0_f64;
            return insights.timeline[start..]
                .iter()
                .map(|p| {
                    #[expect(clippy::cast_precision_loss)]
                    let commits = p.commits as f64;
                    #[expect(clippy::cast_precision_loss)]
                    let churn_k = ((p.additions + p.deletions) as f64 / 100.0).max(0.1);
                    running += commits;
                    ActivityPoint {
                        label: p.label.clone().into(),
                        commits,
                        churn_k,
                        cumulative: running,
                    }
                })
                .collect();
        }

        let mut buckets: Vec<(SharedString, f64)> = Vec::new();
        for row in &self.commit_graph {
            let lbl: SharedString = row.commit.relative_date.clone().into();
            if let Some(existing) = buckets.iter_mut().find(|(l, _)| *l == lbl) {
                existing.1 += 1.0;
            } else if buckets.len() < max_buckets {
                buckets.push((lbl, 1.0));
            }
        }
        buckets.reverse();
        let mut running = 0.0_f64;
        buckets
            .into_iter()
            .map(|(label, commits)| {
                running += commits;
                ActivityPoint {
                    label,
                    commits,
                    churn_k: commits,
                    cumulative: running,
                }
            })
            .collect()
    }

    pub(super) fn build_net_churn_bars(&self, max_buckets: usize) -> Vec<NetChurnBar> {
        let Some(insights) = &self.repo_insights else {
            return Vec::new();
        };
        let total = insights.timeline.len();
        let start = total.saturating_sub(max_buckets);
        insights.timeline[start..]
            .iter()
            .map(|p| {
                #[expect(clippy::cast_precision_loss)]
                let net = p.additions as f64 - p.deletions as f64;
                NetChurnBar {
                    label: p.label.clone().into(),
                    net,
                    additions: p.additions,
                    deletions: p.deletions,
                }
            })
            .collect()
    }

    pub(super) fn build_author_bars(&self, max_authors: usize, cx: &Context<Self>) -> Vec<AuthorBar> {
        if let Some(insights) = &self.repo_insights
            && !insights.contributors.is_empty()
        {
            return insights
                .contributors
                .iter()
                .take(max_authors)
                .enumerate()
                .map(|(idx, c)| {
                    #[expect(clippy::cast_precision_loss)]
                    let commits = c.commits as f64;
                    AuthorBar {
                        author: c.name.clone().into(),
                        commits,
                        additions: c.additions,
                        deletions: c.deletions,
                        color: lane_color(idx, cx),
                    }
                })
                .collect();
        }

        let mut counts: BTreeMap<String, f64> = BTreeMap::new();
        for row in &self.commit_graph {
            *counts.entry(row.commit.author_name.clone()).or_insert(0.0) += 1.0;
        }
        let mut sorted: Vec<(String, f64)> = counts.into_iter().collect();
        sorted.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        sorted.truncate(max_authors);
        sorted
            .into_iter()
            .enumerate()
            .map(|(idx, (author, commits))| AuthorBar {
                author: author.into(),
                commits,
                additions: 0,
                deletions: 0,
                color: lane_color(idx, cx),
            })
            .collect()
    }

    pub(super) fn build_working_tree_slices(&self, cx: &Context<Self>) -> Vec<StatusSlice> {
        let Some(status) = &self.git_status else {
            return Vec::new();
        };
        let mut staged_n = 0_u32;
        let mut modified_n = 0_u32;
        let mut untracked_n = 0_u32;
        let mut deleted_n = 0_u32;
        for entry in status.entries() {
            if entry.staged().is_some() {
                staged_n += 1;
            }
            if let Some(st) = entry.unstaged() {
                match st {
                    FileStatus::Untracked | FileStatus::Added => untracked_n += 1,
                    FileStatus::Deleted | FileStatus::Conflicted => deleted_n += 1,
                    FileStatus::Modified | FileStatus::Renamed => modified_n += 1,
                }
            }
        }
        let mut out = Vec::new();
        if staged_n > 0 {
            out.push(StatusSlice {
                label: "Staged".into(),
                #[expect(clippy::cast_precision_loss)]
                count: staged_n as f32,
                color: cx.theme().success,
            });
        }
        if modified_n > 0 {
            out.push(StatusSlice {
                label: "Modified".into(),
                #[expect(clippy::cast_precision_loss)]
                count: modified_n as f32,
                color: cx.theme().warning,
            });
        }
        if untracked_n > 0 {
            out.push(StatusSlice {
                label: "Untracked".into(),
                #[expect(clippy::cast_precision_loss)]
                count: untracked_n as f32,
                color: cx.theme().info,
            });
        }
        if deleted_n > 0 {
            out.push(StatusSlice {
                label: "Deleted".into(),
                #[expect(clippy::cast_precision_loss)]
                count: deleted_n as f32,
                color: cx.theme().danger,
            });
        }
        out
    }

    pub(super) fn build_contributor_radar(&self) -> Option<(String, String, Vec<RadarAxisPoint>)> {
        let insights = self.repo_insights.as_ref()?;
        let first = insights.contributors.first()?;
        let second = insights.contributors.get(1);

        let norm = |a: f64, b: f64| -> (f64, f64) {
            let max_v = a.max(b).max(1.0);
            ((a / max_v) * 100.0, (b / max_v) * 100.0)
        };
        #[expect(clippy::cast_precision_loss)]
        let (c1, c2) = norm(
            first.commits as f64,
            second.map_or(0.0, |s| s.commits as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (a1, a2) = norm(
            first.additions as f64,
            second.map_or(0.0, |s| s.additions as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (d1, d2) = norm(
            first.deletions as f64,
            second.map_or(0.0, |s| s.deletions as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (f1, f2) = norm(
            first.files_changed as f64,
            second.map_or(0.0, |s| s.files_changed as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (i1, i2) = norm(
            (first.additions + first.deletions) as f64,
            second.map_or(0.0, |s| (s.additions + s.deletions) as f64),
        );

        let points = vec![
            RadarAxisPoint {
                axis: "Commits".into(),
                first: c1,
                second: c2,
            },
            RadarAxisPoint {
                axis: "Added".into(),
                first: a1,
                second: a2,
            },
            RadarAxisPoint {
                axis: "Deleted".into(),
                first: d1,
                second: d2,
            },
            RadarAxisPoint {
                axis: "Files".into(),
                first: f1,
                second: f2,
            },
            RadarAxisPoint {
                axis: "Impact".into(),
                first: i1,
                second: i2,
            },
        ];
        Some((
            first.name.clone(),
            second.map_or_else(String::new, |s| s.name.clone()),
            points,
        ))
    }

}
