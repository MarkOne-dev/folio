//! Integration tests for `folio-vcs` using an isolated temporary Git repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use folio_vcs::{FileStatus, GitCliProvider, VcsError, VcsProvider, layout_graph};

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

#[test]
fn git_provider_should_return_commit_log_graph_and_detail() {
    let repo = TempRepo::new("graph");
    repo.init_git();
    let provider = GitCliProvider::new();

    let _ = fs::write(repo.path().join("README.md"), "# Folio\n");
    assert!(
        provider
            .stage_file(repo.path(), Path::new("README.md"))
            .is_ok()
    );
    let first_hash = provider.commit(repo.path(), "chore: initial commit").ok();
    assert!(first_hash.is_some());

    let _ = Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["checkout", "-b", "feature/docs"])
        .output();
    let _ = fs::write(repo.path().join("guide.typ"), "= Guide\n");
    assert!(
        provider
            .stage_file(repo.path(), Path::new("guide.typ"))
            .is_ok()
    );
    assert!(
        provider
            .commit(repo.path(), "feat: add guide\n\nAdded intro guide.")
            .is_ok()
    );

    let _ = Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["checkout", "main"])
        .output();
    let _ = fs::write(repo.path().join("notes.md"), "notes\n");
    assert!(
        provider
            .stage_file(repo.path(), Path::new("notes.md"))
            .is_ok()
    );
    assert!(provider.commit(repo.path(), "docs: add notes").is_ok());

    let _ = Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args([
            "merge",
            "--no-ff",
            "feature/docs",
            "-m",
            "merge: feature/docs",
        ])
        .output();

    let commits = provider
        .commit_log(repo.path(), 20)
        .ok()
        .unwrap_or_default();
    assert_eq!(commits.len(), 4);
    assert!(commits[0].is_merge());
    assert_eq!(commits[0].author_initials(), "FT");

    let rows = layout_graph(commits.clone());
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().any(|row| row.active_lanes >= 2));

    let detail = provider.commit_detail(repo.path(), &commits[1].hash).ok();
    assert!(detail.is_some());
    if let Some(detail) = detail {
        assert_ne!(detail.files_changed, Vec::<String>::new());
        assert_ne!(detail.patch, "");
    }
}

#[test]
fn git_provider_should_list_create_and_checkout_branches() {
    let repo = TempRepo::new("branches");
    repo.init_git();
    let provider = GitCliProvider::new();

    let _ = fs::write(repo.path().join("README.md"), "# Folio\n");
    assert!(
        provider
            .stage_file(repo.path(), Path::new("README.md"))
            .is_ok()
    );
    assert!(provider.commit(repo.path(), "chore: init").is_ok());

    assert!(provider.create_branch(repo.path(), "develop").is_ok());
    let branches = provider.list_branches(repo.path()).ok().unwrap_or_default();
    assert_eq!(branches.len(), 2);
    assert!(branches.iter().any(|b| b.name == "develop" && b.is_current));
    assert!(branches.iter().any(|b| b.name == "main" && !b.is_current));

    assert!(provider.checkout_branch(repo.path(), "main").is_ok());
    let after = provider.list_branches(repo.path()).ok().unwrap_or_default();
    assert!(after.iter().any(|b| b.name == "main" && b.is_current));
}
