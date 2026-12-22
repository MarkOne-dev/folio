use std::path::Path;
use std::process::Command;

use crate::{
    BlameLine, BranchInfo, CommitDetail, CommitSummary, FileDiff, RepoInsights, RepoStatus,
    VcsError, VcsProvider,
};


mod parsers;

use parsers::{
    parse_commit_log, parse_commit_meta, parse_numstat, parse_porcelain_blame,
    parse_porcelain_status, parse_repo_insights,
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

