use std::path::{Path, PathBuf};

use thiserror::Error;

/// Aggregated contribution metrics for a single Git author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContributorStat {
    /// Author display name.
    pub name: String,
    /// Author email address (used for avatar lookup).
    pub email: String,
    /// Total commits authored.
    pub commits: usize,
    /// Total lines added across inspected commits.
    pub additions: u64,
    /// Total lines deleted across inspected commits.
    pub deletions: u64,
    /// Total file modifications across inspected commits.
    pub files_changed: usize,
}

/// Aggregated commit and code-churn metrics for a single relative-date bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodChurnPoint {
    /// Period label (e.g. `"2 days ago"`).
    pub label: String,
    /// Number of commits in this period.
    pub commits: usize,
    /// Total lines added in this period.
    pub additions: u64,
    /// Total lines deleted in this period.
    pub deletions: u64,
}

/// Repository-wide contributor and code-churn analytics parsed from `git log --numstat`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoInsights {
    /// Contributors sorted by commit count descending.
    pub contributors: Vec<ContributorStat>,
    /// Chronological (oldest -> newest) timeline buckets.
    pub timeline: Vec<PeriodChurnPoint>,
    /// Total commits inspected.
    pub total_commits: usize,
    /// Total lines added across inspected commits.
    pub total_additions: u64,
    /// Total lines deleted across inspected commits.
    pub total_deletions: u64,
}

/// Errors returned by VCS providers.
#[derive(Debug, Error)]
pub enum VcsError {
    /// Directory is not inside a recognized repository.
    #[error("not a git repository: {0}")]
    NotARepository(PathBuf),

    /// Requested VCS command exited with a non-zero status.
    #[error("vcs command failed: {message}")]
    CommandFailed {
        /// Diagnostic error text captured from the VCS backend.
        message: String,
    },

    /// Underlying I/O or process spawn failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Change state of a file inside a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileStatus {
    /// Newly added file.
    Added,
    /// Modified existing file.
    Modified,
    /// Deleted file.
    Deleted,
    /// Renamed file.
    Renamed,
    /// Untracked file not yet added to version control.
    Untracked,
    /// File has unresolved merge conflicts.
    Conflicted,
}

/// Status entry for a single workspace-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStatusEntry {
    path: PathBuf,
    staged: Option<FileStatus>,
    unstaged: Option<FileStatus>,
}

impl FileStatusEntry {
    /// Creates a new status entry.
    #[must_use]
    pub const fn new(
        path: PathBuf,
        staged: Option<FileStatus>,
        unstaged: Option<FileStatus>,
    ) -> Self {
        Self {
            path,
            staged,
            unstaged,
        }
    }

    /// Returns the workspace-relative file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the staged status, if any.
    #[must_use]
    pub const fn staged(&self) -> Option<FileStatus> {
        self.staged
    }

    /// Returns the unstaged working-tree status, if any.
    #[must_use]
    pub const fn unstaged(&self) -> Option<FileStatus> {
        self.unstaged
    }
}

/// Summary of a repository's current branch and file changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoStatus {
    branch: Option<String>,
    entries: Vec<FileStatusEntry>,
}

impl RepoStatus {
    /// Creates a repository status snapshot.
    #[must_use]
    pub const fn new(branch: Option<String>, entries: Vec<FileStatusEntry>) -> Self {
        Self { branch, entries }
    }

    /// Returns the active branch name, or `None` when in detached HEAD state.
    #[must_use]
    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    /// Returns changed and untracked file entries.
    #[must_use]
    pub fn entries(&self) -> &[FileStatusEntry] {
        &self.entries
    }

    /// Returns `true` when there are no staged, unstaged, or untracked changes.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Unified diff patch for a single file, ready to feed into a UI diff viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    path: PathBuf,
    staged: bool,
    patch: String,
}

impl FileDiff {
    /// Creates a new file diff value.
    #[must_use]
    pub const fn new(path: PathBuf, staged: bool, unified_patch: String) -> Self {
        Self {
            path,
            staged,
            patch: unified_patch,
        }
    }

    /// Returns the repository-relative file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns `true` if this diff reflects staged changes against `HEAD`.
    #[must_use]
    pub const fn is_staged(&self) -> bool {
        self.staged
    }

    /// Returns the unified diff patch text.
    #[must_use]
    pub fn patch(&self) -> &str {
        &self.patch
    }
}

/// Summary metadata for a single commit in repository history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitSummary {
    /// Full commit hash.
    pub hash: String,
    /// Abbreviated commit hash.
    pub short_hash: String,
    /// Parent commit hashes (more than one indicates a merge commit).
    pub parents: Vec<String>,
    /// Branch and tag labels pointing to this commit (for example `main`, `HEAD -> develop`).
    pub refs: Vec<String>,
    /// Author display name.
    pub author_name: String,
    /// Author email address.
    pub author_email: String,
    /// Human-readable relative commit date.
    pub relative_date: String,
    /// First line of the commit message.
    pub subject: String,
}

impl CommitSummary {
    /// Returns `true` when this commit merges two or more parent commits.
    #[must_use]
    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }

    /// Returns up to two uppercase initials derived from the author's name.
    #[must_use]
    pub fn author_initials(&self) -> String {
        let mut initials = String::with_capacity(2);
        for word in self.author_name.split_whitespace().take(2) {
            if let Some(ch) = word.chars().next() {
                for upper in ch.to_uppercase() {
                    initials.push(upper);
                }
            }
        }
        if initials.is_empty() {
            "?".to_owned()
        } else {
            initials
        }
    }
}

/// Metadata for a local Git branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    /// Branch name (for example `main`, `develop`, or `origin/main`).
    pub name: String,
    /// Whether this branch is currently checked out (`HEAD`).
    pub is_current: bool,
    /// Whether this entry is a remote-tracking branch (`refs/remotes/...`).
    pub is_remote: bool,
}

/// Per-file addition and deletion counts for a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFileStat {
    /// Repository-relative path of the modified file.
    pub path: String,
    /// Lines added (`None` for binary files).
    pub additions: Option<usize>,
    /// Lines deleted (`None` for binary files).
    pub deletions: Option<usize>,
}

/// Full details and unified diff for a selected commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDetail {
    /// Summary metadata.
    pub summary: CommitSummary,
    /// Optional body lines following the commit subject.
    pub body: String,
    /// Repository-relative paths touched by this commit.
    pub files_changed: Vec<String>,
    /// Per-file addition/deletion stats from `--numstat`.
    pub file_stats: Vec<CommitFileStat>,
    /// Unified diff patch produced by the VCS backend.
    pub patch: String,
}

/// Blame attribution for a single `1`-based source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameLine {
    /// `1`-based line number in the current file.
    pub line: u32,
    /// Full 40-character commit SHA (all zeroes when uncommitted).
    pub commit_hash: String,
    /// Commit author display name.
    pub author: String,
    /// Author timestamp in Unix seconds.
    pub author_time_unix: i64,
    /// First line of the commit message.
    pub summary: String,
}

/// Contract for version control backends (Git CLI today, optional `gix` later).
pub trait VcsProvider: Send + Sync {
    /// Returns the current branch and changed files for `repo_root`.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if `repo_root` is not a repository or status fails.
    fn status(&self, repo_root: &Path) -> Result<RepoStatus, VcsError>;

    /// Returns the unified diff for a single file path.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if the diff command fails.
    fn diff_file(
        &self,
        repo_root: &Path,
        relative_path: &Path,
        staged: bool,
    ) -> Result<FileDiff, VcsError>;

    /// Stages a single file for the next commit.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if staging fails.
    fn stage_file(&self, repo_root: &Path, relative_path: &Path) -> Result<(), VcsError>;

    /// Unstages a single file without discarding working-tree changes.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if unstaging fails.
    fn unstage_file(&self, repo_root: &Path, relative_path: &Path) -> Result<(), VcsError>;

    /// Commits currently staged changes with the provided message, returning the commit hash.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if committing fails.
    fn commit(&self, repo_root: &Path, message: &str) -> Result<String, VcsError>;

    /// Returns recent commits across all branches ordered by date, with parent hashes and refs.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if reading the commit log fails.
    fn commit_log(&self, repo_root: &Path, limit: usize) -> Result<Vec<CommitSummary>, VcsError>;

    /// Returns full metadata, changed file list, and unified diff for a single commit.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if the commit cannot be inspected.
    fn commit_detail(&self, repo_root: &Path, hash: &str) -> Result<CommitDetail, VcsError>;

    /// Returns commit metadata and per-file stats without fetching the full unified patch.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if inspecting the commit fails.
    fn commit_metadata(&self, repo_root: &Path, hash: &str) -> Result<CommitDetail, VcsError>;

    /// Returns the unified diff patch for a single file within a commit.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if inspecting the file patch fails.
    fn commit_file_patch(
        &self,
        repo_root: &Path,
        hash: &str,
        file_path: &str,
    ) -> Result<String, VcsError>;

    /// Lists local branches sorted alphabetically with the current branch flagged.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if listing branches fails.
    fn list_branches(&self, repo_root: &Path) -> Result<Vec<BranchInfo>, VcsError>;

    /// Switches the working tree to an existing local branch.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if checkout fails.
    fn checkout_branch(&self, repo_root: &Path, name: &str) -> Result<(), VcsError>;

    /// Creates a new local branch from `HEAD` and checks it out.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if branch creation fails.
    fn create_branch(&self, repo_root: &Path, name: &str) -> Result<(), VcsError>;

    /// Stages all modified, added, deleted, and untracked files.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if staging fails.
    fn stage_all(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = repo_root;
        Err(VcsError::CommandFailed {
            message: "stage_all not supported".to_owned(),
        })
    }

    /// Unstages all currently staged files without discarding working-tree changes.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if unstaging fails.
    fn unstage_all(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = repo_root;
        Err(VcsError::CommandFailed {
            message: "unstage_all not supported".to_owned(),
        })
    }

    /// Discards working-tree changes for a single file (or removes it if untracked).
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if discarding fails.
    fn discard_file(
        &self,
        repo_root: &Path,
        relative_path: &Path,
        untracked: bool,
    ) -> Result<(), VcsError> {
        let _ = (repo_root, relative_path, untracked);
        Err(VcsError::CommandFailed {
            message: "discard_file not supported".to_owned(),
        })
    }

    /// Soft-resets the last commit (`git reset --soft HEAD^`), keeping changes staged.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if uncommitting fails.
    fn uncommit_last(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = repo_root;
        Err(VcsError::CommandFailed {
            message: "uncommit_last not supported".to_owned(),
        })
    }

    /// Returns line-by-line blame attribution for `relative_path`.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if running `git blame` fails.
    fn blame_file(&self, repo_root: &Path, relative_path: &Path) -> Result<Vec<BlameLine>, VcsError> {
        let _ = (repo_root, relative_path);
        Err(VcsError::CommandFailed {
            message: "blame_file not supported".to_owned(),
        })
    }

    /// Pushes local commits to the configured upstream remote.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if pushing fails.
    fn push(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = repo_root;
        Err(VcsError::CommandFailed {
            message: "push not supported".to_owned(),
        })
    }

    /// Pulls remote commits into the current branch.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if pulling fails.
    fn pull(&self, repo_root: &Path) -> Result<(), VcsError> {
        let _ = repo_root;
        Err(VcsError::CommandFailed {
            message: "pull not supported".to_owned(),
        })
    }

    /// Computes contributor and code-churn analytics from recent commit history.
    ///
    /// # Errors
    ///
    /// Returns [`VcsError`] if reading git history fails.
    fn repo_insights(&self, repo_root: &Path, limit: usize) -> Result<RepoInsights, VcsError> {
        let _ = (repo_root, limit);
        Err(VcsError::CommandFailed {
            message: "repo_insights not supported".to_owned(),
        })
    }
}
