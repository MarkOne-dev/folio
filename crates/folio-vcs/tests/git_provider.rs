//! Integration tests for `folio-vcs` using an isolated temporary Git repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use folio_vcs::{FileStatus, GitCliProvider, VcsError, VcsProvider};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempRepo(PathBuf);

impl TempRepo {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "folio_vcs_test_{label}_{}_{nanos}_{seq}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        Self(dir)
    }

    fn init_git(&self) {
        let _ = Command::new("git")
            .args(["init", "-b", "main"])
            .arg(&self.0)
            .output();
        let _ = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(["config", "user.email", "folio@example.com"])
            .output();
        let _ = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(["config", "user.name", "Folio Test"])
            .output();
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn git_provider_should_return_error_outside_repository() {
    let temp = TempRepo::new("not_repo");
    let provider = GitCliProvider::new();

    let result = provider.status(temp.path());

    assert!(matches!(result, Err(VcsError::NotARepository(_))));
}

#[test]
fn git_provider_should_track_stage_diff_unstage_and_commit() {
    let repo = TempRepo::new("lifecycle");
    repo.init_git();
    let provider = GitCliProvider::new();
    let doc = Path::new("guide.typ");

    let _ = fs::write(repo.path().join(doc), "= v1\n");

    let status_untracked = provider.status(repo.path()).ok();
    assert_eq!(
        status_untracked.as_ref().and_then(|s| s.branch()),
        Some("main")
    );
    assert_eq!(
        status_untracked.as_ref().map(|s| s.entries()[0].unstaged()),
        Some(Some(FileStatus::Untracked))
    );

    assert!(provider.stage_file(repo.path(), doc).is_ok());
    let commit_hash = provider.commit(repo.path(), "feat: add guide");
    assert!(commit_hash.is_ok());

    let clean_status = provider.status(repo.path()).ok();
    assert!(
        clean_status
            .as_ref()
            .is_some_and(folio_vcs::RepoStatus::is_clean)
    );

    let _ = fs::write(repo.path().join(doc), "= v2\n");
    let diff = provider.diff_file(repo.path(), doc, false).ok();
    assert!(
        diff.as_ref()
            .is_some_and(|d| d.patch().contains("-= v1") && d.patch().contains("+= v2"))
    );

    assert!(provider.stage_file(repo.path(), doc).is_ok());
    let staged_diff = provider.diff_file(repo.path(), doc, true).ok();
    assert!(
        staged_diff
            .as_ref()
            .is_some_and(|d| d.is_staged() && d.patch().contains("+= v2"))
    );

    assert!(provider.unstage_file(repo.path(), doc).is_ok());
    let after_unstage = provider.status(repo.path()).ok();
    assert_eq!(
        after_unstage.as_ref().map(|s| s.entries()[0].staged()),
        Some(None)
    );
    assert_eq!(
        after_unstage.as_ref().map(|s| s.entries()[0].unstaged()),
        Some(Some(FileStatus::Modified))
    );
}
