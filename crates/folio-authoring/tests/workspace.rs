//! Integration tests for `folio-workspace` buffers, discovery, resolver, and watcher.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use folio_authoring::workspace::{
    DocumentBuffer, Workspace, WorkspaceError, WorkspaceEvent, WorkspaceWatcher,
};
use folio_kernel::{DocumentFormat, DocumentId, WorkspaceFileResolver};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "folio_ws_test_{label}_{}_{nanos}_{seq}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn buffer_should_edit_increment_revision_and_validate_utf8_boundaries() {
    let mut buffer = DocumentBuffer::new(
        DocumentId::new("intro.typ"),
        PathBuf::from("intro.typ"),
        DocumentFormat::TYPST,
        "Hola áé",
    );

    assert_eq!(buffer.revision(), 1);
    assert!(!buffer.is_dirty());

    assert!(buffer.insert(6, "x").is_err());

    let inserted = buffer.insert(buffer.len_bytes(), "!");
    assert!(inserted.is_ok());
    assert_eq!(buffer.text(), "Hola áé!");
    assert_eq!(buffer.revision(), 2);
    assert!(buffer.is_dirty());

    let replaced = buffer.replace_range(0, 4, "Hi");
    assert!(replaced.is_ok());
    assert_eq!(buffer.text(), "Hi áé!");
    assert_eq!(buffer.snapshot().revision(), 3);

    buffer.mark_saved();
    assert!(!buffer.is_dirty());
}

#[test]
fn workspace_should_discover_supported_documents_and_skip_ignored_dirs() {
    let temp = TempDir::new("discover");
    let _ = fs::create_dir_all(temp.path().join("docs"));
    let _ = fs::create_dir_all(temp.path().join(".git"));
    let _ = fs::create_dir_all(temp.path().join("target"));
    let _ = fs::write(temp.path().join("docs/guide.typ"), "= Guide");
    let _ = fs::write(temp.path().join("README.md"), "# Folio");
    let _ = fs::write(temp.path().join("notes.txt"), "ignored");
    let _ = fs::write(temp.path().join(".git/HEAD.md"), "ignored");
    let _ = fs::write(temp.path().join("target/gen.typ"), "ignored");

    let workspace = Workspace::open(temp.path()).ok();
    assert!(workspace.is_some());
    let Some(workspace) = workspace else {
        return;
    };

    let found: Vec<String> = workspace
        .entries()
        .map(|e| e.id().as_str().replace('\\', "/"))
        .collect();
    assert_eq!(found, vec!["README.md", "docs/guide.typ"]);
}

#[test]
fn workspace_resolver_should_prefer_unsaved_open_buffer_over_disk() {
    let temp = TempDir::new("resolver");
    let file_rel = Path::new("main.typ");
    let _ = fs::write(temp.path().join(file_rel), "= Disk");

    let Some(mut workspace) = Workspace::open(temp.path()).ok() else {
        panic!("workspace should open");
    };
    let Some(id) = workspace.open_document(file_rel).ok() else {
        panic!("document should open");
    };

    if let Some(buffer) = workspace.buffer_mut(&id) {
        buffer.set_text("= Memory");
    }

    let bytes = workspace.read_bytes(file_rel).ok();
    assert_eq!(bytes.as_deref(), Some(b"= Memory".as_slice()));

    let saved = workspace.save_document(&id);
    assert!(saved.is_ok());
    assert_eq!(
        fs::read_to_string(temp.path().join(file_rel))
            .ok()
            .as_deref(),
        Some("= Memory")
    );
}

#[test]
fn workspace_should_reject_paths_outside_root() {
    let root = TempDir::new("root");
    let outside = TempDir::new("outside");
    let secret = outside.path().join("secret.md");
    let _ = fs::write(&secret, "secret");

    let Some(mut workspace) = Workspace::open(root.path()).ok() else {
        panic!("workspace should open");
    };
    let result = workspace.open_document(&secret);

    assert!(matches!(
        result,
        Err(WorkspaceError::PathOutsideWorkspace(_))
    ));
}

#[test]
fn watcher_should_emit_event_when_file_is_created() {
    let temp = TempDir::new("watcher");
    let Some(watcher) = WorkspaceWatcher::watch(temp.path()).ok() else {
        panic!("watcher should start");
    };

    let created_path = temp.path().join("chapter.typ");
    let _ = fs::write(&created_path, "= Chapter");

    let mut saw_chapter = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if let Ok(event) = watcher.events().recv_timeout(Duration::from_millis(100))
            && matches!(
                event,
                WorkspaceEvent::Created(ref p) | WorkspaceEvent::Modified(ref p)
                    if p == Path::new("chapter.typ")
            )
        {
            saw_chapter = true;
            break;
        }
    }

    assert!(saw_chapter);
}

#[test]
fn workspace_should_reload_clean_buffer_but_preserve_dirty_buffer() {
    let temp = TempDir::new("reload_clean");
    let file_rel = Path::new("notes.md");
    let _ = fs::write(temp.path().join(file_rel), "# Initial");

    let Ok(mut workspace) = Workspace::open(temp.path()) else {
        panic!("workspace should open");
    };
    let Ok(id) = workspace.open_document(file_rel) else {
        panic!("document should open");
    };

    let _ = fs::write(temp.path().join(file_rel), "# External Edit");
    assert!(workspace.reload_clean_buffer(&id));
    assert_eq!(
        workspace
            .buffer(&id)
            .map(folio_authoring::workspace::DocumentBuffer::text)
            .as_deref(),
        Some("# External Edit")
    );
    assert!(
        !workspace
            .buffer(&id)
            .is_some_and(folio_authoring::workspace::DocumentBuffer::is_dirty)
    );

    if let Some(buffer) = workspace.buffer_mut(&id) {
        buffer.set_text("# Unsaved Local");
    }
    let _ = fs::write(temp.path().join(file_rel), "# Another External Edit");
    assert!(!workspace.reload_clean_buffer(&id));
    assert_eq!(
        workspace
            .buffer(&id)
            .map(folio_authoring::workspace::DocumentBuffer::text)
            .as_deref(),
        Some("# Unsaved Local")
    );
}
