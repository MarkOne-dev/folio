use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{FileDiff, FileStatus, FileStatusEntry, RepoStatus, VcsError, VcsProvider};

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

    fn commit(&self, repo_root: &Path, message: &str) -> Result<String, VcsError> {
        let _ = Self::run_git(repo_root, &["commit", "-m", message])?;
        let hash = Self::run_git(repo_root, &["rev-parse", "HEAD"])?;
        Ok(hash.trim().to_owned())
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
