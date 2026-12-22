use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{
    BlameLine, BranchInfo, CommitDetail, CommitFileStat, CommitSummary, ContributorStat, FileDiff,
    FileStatus, FileStatusEntry, PeriodChurnPoint, RepoInsights, RepoStatus, VcsError, VcsProvider,
};

/// [`VcsProvider`] implementation backed by the system `git` executable.
#[derive(Debug, Default, Clone, Copy)]
pub struct GitCliProvider;

impl GitCliProvider {
    /// Creates a new Git CLI provider.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    fn run_git(repo_root: &Path, args: &[&str]) -> Result<String, VcsError> {
        let output = Command::new("git")
            .env("LC_ALL", "C")
            .arg("-C")
            .arg(repo_root)
            .args(args)
            .output()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            if stderr.contains("not a git repository") {
                return Err(VcsError::NotARepository(repo_root.to_path_buf()));
            }
            return Err(VcsError::CommandFailed { message: stderr });
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

impl VcsProvider for GitCliProvider {
    fn status(&self, repo_root: &Path) -> Result<RepoStatus, VcsError> {
        let stdout = Self::run_git(repo_root, &["status", "--porcelain=v1", "--branch"])?;
        Ok(parse_porcelain_status(&stdout))
    }

    fn diff_file(
        &self,
        repo_root: &Path,
        relative_path: &Path,
        staged: bool,
    ) -> Result<FileDiff, VcsError> {
        let path_str = relative_path.to_string_lossy();
        let patch = if staged {
            Self::run_git(repo_root, &["diff", "--cached", "--", &path_str])?
        } else {
            Self::run_git(repo_root, &["diff", "--", &path_str])?
        };
        Ok(FileDiff::new(relative_path.to_path_buf(), staged, patch))
    }

    fn stage_file(&self, repo_root: &Path, relative_path: &Path) -> Result<(), VcsError> {
        let path_str = relative_path.to_string_lossy();
        let _ = Self::run_git(repo_root, &["add", "--", &path_str])?;
        Ok(())
    }

    fn unstage_file(&self, repo_root: &Path, relative_path: &Path) -> Result<(), VcsError> {
        let path_str = relative_path.to_string_lossy();
        let _ = Self::run_git(repo_root, &["reset", "HEAD", "--", &path_str])?;
        Ok(())
    }

    fn stage_all(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = Self::run_git(repo_root, &["add", "-A"])?;
        Ok(())
    }

    fn unstage_all(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = Self::run_git(repo_root, &["reset", "HEAD", "--"])?;
        Ok(())
    }

    fn discard_file(
        &self,
        repo_root: &Path,
        relative_path: &Path,
        untracked: bool,
    ) -> Result<(), VcsError> {
        let path_str = relative_path.to_string_lossy();
        if untracked {
            let _ = Self::run_git(repo_root, &["clean", "-fd", "--", &path_str])?;
        } else {
            let _ = Self::run_git(repo_root, &["checkout", "--", &path_str])?;
        }
        Ok(())
    }

    fn uncommit_last(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = Self::run_git(repo_root, &["reset", "--soft", "HEAD^"])?;
        Ok(())
    }

    fn push(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = Self::run_git(repo_root, &["push"])?;
        Ok(())
    }

    fn pull(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = Self::run_git(repo_root, &["pull"])?;
        Ok(())
    }

    fn commit(&self, repo_root: &Path, message: &str) -> Result<String, VcsError> {
        let _ = Self::run_git(repo_root, &["commit", "-m", message])?;
        let hash = Self::run_git(repo_root, &["rev-parse", "HEAD"])?;
        Ok(hash.trim().to_owned())
    }

    fn commit_log(&self, repo_root: &Path, limit: usize) -> Result<Vec<CommitSummary>, VcsError> {
        const FIELD_SEP: char = '\x1f';
        const REC_SEP: char = '\x1e';
        let limit_arg = format!("-n{limit}");
        let format_arg = format!(
            "--format=%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%D{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%cr{FIELD_SEP}%s{REC_SEP}"
        );
        let stdout = Self::run_git(
            repo_root,
            &["log", "--all", "--date-order", &limit_arg, &format_arg],
        )?;

        Ok(parse_commit_log(&stdout, FIELD_SEP, REC_SEP))
    }

    fn commit_detail(&self, repo_root: &Path, hash: &str) -> Result<CommitDetail, VcsError> {
        let mut detail = self.commit_metadata(repo_root, hash)?;
        detail.patch = Self::run_git(repo_root, &["show", "--pretty=format:", "--patch", hash])?;
        Ok(detail)
    }

    fn commit_metadata(&self, repo_root: &Path, hash: &str) -> Result<CommitDetail, VcsError> {
        const FIELD_SEP: char = '\x1f';
        let format_arg = format!(
            "--format=%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%D{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%cr{FIELD_SEP}%s{FIELD_SEP}%b"
        );
        let meta = Self::run_git(repo_root, &["show", "--no-patch", &format_arg, hash])?;
        let (summary, body) = parse_commit_meta(&meta, FIELD_SEP, hash)?;

        let numstat_out =
            Self::run_git(repo_root, &["show", "--pretty=format:", "--numstat", hash])?;
        let file_stats = parse_numstat(&numstat_out);
        let files_changed: Vec<String> = file_stats.iter().map(|s| s.path.clone()).collect();

        Ok(CommitDetail {
            summary,
            body,
            files_changed,
            file_stats,
            patch: String::new(),
        })
    }

    fn commit_file_patch(
        &self,
        repo_root: &Path,
        hash: &str,
        file_path: &str,
    ) -> Result<String, VcsError> {
        Self::run_git(
            repo_root,
            &["show", "--pretty=format:", "--patch", hash, "--", file_path],
        )
    }

    fn list_branches(&self, repo_root: &Path) -> Result<Vec<BranchInfo>, VcsError> {
        let stdout = Self::run_git(
            repo_root,
            &[
                "for-each-ref",
                "--format=%(HEAD)|%(refname)",
                "refs/heads",
                "refs/remotes",
            ],
        )?;
        let mut branches: Vec<BranchInfo> = stdout
            .lines()
            .filter_map(|line| {
                let (head_flag, full_ref) = line.split_once('|')?;
                let full_ref = full_ref.trim();
                if let Some(local) = full_ref.strip_prefix("refs/heads/") {
                    if local.is_empty() {
                        return None;
                    }
                    return Some(BranchInfo {
                        name: local.to_owned(),
                        is_current: head_flag.trim() == "*",
                        is_remote: false,
                    });
                }
                if let Some(remote) = full_ref.strip_prefix("refs/remotes/") {
                    if remote.is_empty()
                        || remote.ends_with("/HEAD")
                        || !remote.contains('/')
                    {
                        return None;
                    }
                    return Some(BranchInfo {
                        name: remote.to_owned(),
                        is_current: false,
                        is_remote: true,
                    });
                }
                None
            })
            .collect();
        branches.sort_by(|a, b| a.is_remote.cmp(&b.is_remote).then_with(|| a.name.cmp(&b.name)));
        Ok(branches)
    }

    fn checkout_branch(&self, repo_root: &Path, name: &str) -> Result<(), VcsError> {
        let local_ref = format!("refs/heads/{name}");
        let remote_ref = format!("refs/remotes/{name}");
        let is_local = Self::run_git(repo_root, &["rev-parse", "--verify", "--quiet", &local_ref]).is_ok();
        let is_remote = !is_local
            && Self::run_git(repo_root, &["rev-parse", "--verify", "--quiet", &remote_ref]).is_ok();
        if is_remote && let Some((_, short_local)) = name.split_once('/') {
            let target_local_ref = format!("refs/heads/{short_local}");
            if Self::run_git(
                repo_root,
                &["rev-parse", "--verify", "--quiet", &target_local_ref],
            )
            .is_ok()
            {
                let _ = Self::run_git(repo_root, &["checkout", short_local])?;
            } else {
                let _ = Self::run_git(repo_root, &["checkout", "--track", name])?;
            }
            return Ok(());
        }
        let _ = Self::run_git(repo_root, &["checkout", name])?;
        Ok(())
    }

    fn create_branch(&self, repo_root: &Path, name: &str) -> Result<(), VcsError> {
        let _ = Self::run_git(repo_root, &["checkout", "-b", name])?;
        Ok(())
    }

    fn repo_insights(&self, repo_root: &Path, limit: usize) -> Result<RepoInsights, VcsError> {
        const REC_MARKER: &str = "@@FOLIO_COMMIT@@";
        const FIELD_SEP: char = '\x1f';
        let limit_arg = format!("-n{limit}");
        let format_arg = format!("--format={REC_MARKER}%an{FIELD_SEP}%ae{FIELD_SEP}%cr");
        let stdout = Self::run_git(
            repo_root,
            &[
                "log",
                "--all",
                "--date-order",
                "--numstat",
                &limit_arg,
                &format_arg,
            ],
        )?;
        Ok(parse_repo_insights(&stdout, REC_MARKER, FIELD_SEP))
    }

    fn blame_file(&self, repo_root: &Path, relative_path: &Path) -> Result<Vec<BlameLine>, VcsError> {
        let rel = relative_path.to_string_lossy();
        let stdout = Self::run_git(repo_root, &["blame", "--line-porcelain", "--", rel.as_ref()])?;
        Ok(parse_porcelain_blame(&stdout))
    }
}

fn parse_repo_insights(raw: &str, rec_marker: &str, field_sep: char) -> RepoInsights {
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

fn parse_commit_log(raw: &str, field_sep: char, rec_sep: char) -> Vec<CommitSummary> {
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

fn parse_commit_meta(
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

fn parse_porcelain_status(output: &str) -> RepoStatus {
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

fn parse_branch_header(header: &str) -> Option<String> {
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

fn parse_numstat(output: &str) -> Vec<CommitFileStat> {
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

fn parse_porcelain_blame(output: &str) -> Vec<BlameLine> {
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
