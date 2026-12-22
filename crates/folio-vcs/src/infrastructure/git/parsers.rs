use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::{
    BlameLine, CommitFileStat, CommitSummary, ContributorStat, FileStatus, FileStatusEntry,
    PeriodChurnPoint, RepoInsights, RepoStatus, VcsError,
};

pub(super) fn parse_repo_insights(raw: &str, rec_marker: &str, field_sep: char) -> RepoInsights {
    let mut by_author: BTreeMap<String, ContributorStat> = BTreeMap::new();
    let mut timeline: Vec<PeriodChurnPoint> = Vec::new();
    let mut total_commits = 0_usize;
    let mut total_additions = 0_u64;
    let mut total_deletions = 0_u64;
    let mut current_author_key: Option<String> = None;
    let mut current_period_idx: Option<usize> = None;

    for line in raw.lines() {
        if let Some(header) = line.strip_prefix(rec_marker) {
            let mut parts = header.splitn(3, field_sep);
            let name = parts.next().unwrap_or("Unknown").trim().to_owned();
            let email = parts.next().unwrap_or("").trim().to_owned();
            let rel_date = parts.next().unwrap_or("").trim().to_owned();
            let key = if email.is_empty() {
                name.to_ascii_lowercase()
            } else {
                email.to_ascii_lowercase()
            };
            total_commits += 1;

            let entry = by_author
                .entry(key.clone())
                .or_insert_with(|| ContributorStat {
                    name: name.clone(),
                    email: email.clone(),
                    commits: 0,
                    additions: 0,
                    deletions: 0,
                    files_changed: 0,
                });
            entry.commits += 1;
            current_author_key = Some(key);

            let period_idx = if let Some(idx) = timeline.iter().position(|p| p.label == rel_date) {
                idx
            } else {
                timeline.push(PeriodChurnPoint {
                    label: rel_date,
                    commits: 0,
                    additions: 0,
                    deletions: 0,
                });
                timeline.len() - 1
            };
            timeline[period_idx].commits += 1;
            current_period_idx = Some(period_idx);
            continue;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut cols = trimmed.splitn(3, '\t');
        let Some(add_raw) = cols.next() else {
            continue;
        };
        let Some(del_raw) = cols.next() else {
            continue;
        };
        if cols.next().is_none() {
            continue;
        }
        let add = add_raw.trim().parse::<u64>().unwrap_or(0);
        let del = del_raw.trim().parse::<u64>().unwrap_or(0);
        total_additions += add;
        total_deletions += del;

        if let Some(key) = &current_author_key
            && let Some(stat) = by_author.get_mut(key)
        {
            stat.additions += add;
            stat.deletions += del;
            stat.files_changed += 1;
        }
        if let Some(idx) = current_period_idx {
            timeline[idx].additions += add;
            timeline[idx].deletions += del;
        }
    }

    let mut contributors: Vec<ContributorStat> = by_author.into_values().collect();
    contributors.sort_by(|a, b| {
        b.commits
            .cmp(&a.commits)
            .then_with(|| (b.additions + b.deletions).cmp(&(a.additions + a.deletions)))
    });
    timeline.reverse();

    RepoInsights {
        contributors,
        timeline,
        total_commits,
        total_additions,
        total_deletions,
    }
}

pub(super) fn parse_commit_log(raw: &str, field_sep: char, rec_sep: char) -> Vec<CommitSummary> {
    raw.split(rec_sep)
        .filter_map(|record| {
            let trimmed = record.trim_matches(['\r', '\n']);
            if trimmed.is_empty() {
                return None;
            }
            let parts: Vec<&str> = trimmed.split(field_sep).collect();
            if parts.len() < 8 {
                return None;
            }
            Some(build_commit_summary(&parts))
        })
        .collect()
}

pub(super) fn parse_commit_meta(
    raw: &str,
    field_sep: char,
    requested_hash: &str,
) -> Result<(CommitSummary, String), VcsError> {
    let parts: Vec<&str> = raw.splitn(9, field_sep).collect();
    if parts.len() < 8 {
        return Err(VcsError::CommandFailed {
            message: format!("failed to parse metadata for commit {requested_hash}"),
        });
    }
    let summary = build_commit_summary(&parts);
    let body = parts
        .get(8)
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    Ok((summary, body))
}

fn build_commit_summary(parts: &[&str]) -> CommitSummary {
    let parents: Vec<String> = parts[2]
        .split_whitespace()
        .filter(|p| !p.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    let refs: Vec<String> = parts[3]
        .split(',')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    CommitSummary {
        hash: parts[0].to_owned(),
        short_hash: parts[1].to_owned(),
        parents,
        refs,
        author_name: parts[4].to_owned(),
        author_email: parts[5].to_owned(),
        relative_date: parts[6].to_owned(),
        subject: parts[7].to_owned(),
    }
}

pub(super) fn parse_porcelain_status(output: &str) -> RepoStatus {
    let mut branch = None;
    let mut entries = Vec::new();

    for line in output.lines() {
        if let Some(header) = line.strip_prefix("## ") {
            branch = parse_branch_header(header);
            continue;
        }
        if line.len() < 4 {
            continue;
        }

        let bytes = line.as_bytes();
        let index_code = bytes[0] as char;
        let worktree_code = bytes[1] as char;
        let raw_path = line[3..].trim();
        let path_str = raw_path.rsplit(" -> ").next().unwrap_or(raw_path);

        if index_code == '?' && worktree_code == '?' {
            entries.push(FileStatusEntry::new(
                PathBuf::from(path_str),
                None,
                Some(FileStatus::Untracked),
            ));
            continue;
        }

        if is_conflict(index_code, worktree_code) {
            entries.push(FileStatusEntry::new(
                PathBuf::from(path_str),
                Some(FileStatus::Conflicted),
                Some(FileStatus::Conflicted),
            ));
            continue;
        }

        let staged = map_status_code(index_code);
        let unstaged = map_status_code(worktree_code);
        entries.push(FileStatusEntry::new(
            PathBuf::from(path_str),
            staged,
            unstaged,
        ));
    }

    RepoStatus::new(branch, entries)
}

pub(super) fn parse_branch_header(header: &str) -> Option<String> {
    let trimmed = header.trim();
    if let Some(name) = trimmed.strip_prefix("No commits yet on ") {
        return Some(name.trim().to_owned());
    }
    if trimmed.starts_with("HEAD (no branch)") {
        return None;
    }
    trimmed
        .split("...")
        .next()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
}

const fn is_conflict(index_code: char, worktree_code: char) -> bool {
    matches!(
        (index_code, worktree_code),
        ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D')
    )
}

const fn map_status_code(code: char) -> Option<FileStatus> {
    match code {
        'A' => Some(FileStatus::Added),
        'M' => Some(FileStatus::Modified),
        'D' => Some(FileStatus::Deleted),
        'R' | 'C' => Some(FileStatus::Renamed),
        _ => None,
    }
}

pub(super) fn parse_numstat(output: &str) -> Vec<CommitFileStat> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let added = parts.next()?.trim();
            let deleted = parts.next()?.trim();
            let path = parts.next()?.trim();
            if path.is_empty() {
                return None;
            }
            Some(CommitFileStat {
                path: path.to_owned(),
                additions: if added == "-" {
                    None
                } else {
                    added.parse().ok()
                },
                deletions: if deleted == "-" {
                    None
                } else {
                    deleted.parse().ok()
                },
            })
        })
        .collect()
}

pub(super) fn parse_porcelain_blame(output: &str) -> Vec<BlameLine> {
    let mut lines = Vec::new();
    let mut commit_hash = String::new();
    let mut line_no: u32 = 0;
    let mut author = String::new();
    let mut author_time_unix: i64 = 0;
    let mut summary = String::new();

    for raw in output.lines() {
        if raw.starts_with('\t') {
            if line_no > 0 && !commit_hash.is_empty() {
                lines.push(BlameLine {
                    line: line_no,
                    commit_hash: commit_hash.clone(),
                    author: author.clone(),
                    author_time_unix,
                    summary: summary.clone(),
                });
            }
            commit_hash.clear();
            line_no = 0;
            author.clear();
            author_time_unix = 0;
            summary.clear();
            continue;
        }

        if commit_hash.is_empty() {
            let mut parts = raw.split_whitespace();
            if let (Some(sha), Some(_orig), Some(final_line)) =
                (parts.next(), parts.next(), parts.next())
                && sha.len() == 40
                && sha.bytes().all(|b| b.is_ascii_hexdigit())
                && let Ok(parsed_line) = final_line.parse::<u32>()
            {
                sha.clone_into(&mut commit_hash);
                line_no = parsed_line;
                continue;
            }
        }

        if let Some(val) = raw.strip_prefix("author ") {
            val.clone_into(&mut author);
        } else if let Some(val) = raw.strip_prefix("author-time ") {
            author_time_unix = val.trim().parse().unwrap_or(0);
        } else if let Some(val) = raw.strip_prefix("summary ") {
            val.clone_into(&mut summary);
        }
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_porcelain_blame_extracts_committed_and_uncommitted_lines() {
        let sample = "\
0123456789abcdef0123456789abcdef01234567 1 1 1
author MarkOne-dev
author-time 1700000000
summary feat: add cache ttl
filename src/avatars.rs
\tconst DISK_CACHE_TTL: u64 = 7;
0000000000000000000000000000000000000000 2 2 1
author Not Committed Yet
author-time 1700003600
summary Version of src/avatars.rs from worktree
filename src/avatars.rs
\tconst NEW_LINE: u64 = 1;
";
        let parsed = parse_porcelain_blame(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].line, 1);
        assert_eq!(parsed[0].author, "MarkOne-dev");
        assert_eq!(parsed[0].author_time_unix, 1_700_000_000);
        assert_eq!(parsed[0].summary, "feat: add cache ttl");
        assert_eq!(parsed[1].line, 2);
        assert_eq!(parsed[1].commit_hash, "0000000000000000000000000000000000000000");
    }
}
