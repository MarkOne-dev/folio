use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};

use super::WorkspaceError;

/// Directories ignored when translating filesystem watcher notifications.
const IGNORED_COMPONENTS: &[&str] = &[".git", "target", "node_modules"];

/// Normalized filesystem change event emitted by [`WorkspaceWatcher`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceEvent {
    /// A file or directory was created inside the workspace.
    Created(PathBuf),
    /// A file's contents or metadata changed inside the workspace.
    Modified(PathBuf),
    /// A file or directory was removed from the workspace.
    Removed(PathBuf),
}

/// Watches a workspace root directory recursively and forwards normalized events over a channel.
pub struct WorkspaceWatcher {
    _watcher: RecommendedWatcher,
    receiver: Receiver<WorkspaceEvent>,
}

impl WorkspaceWatcher {
    /// Starts watching `root` recursively.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::Watcher`] if the underlying OS watcher fails to start.
    pub fn watch(root: &Path) -> Result<Self, WorkspaceError> {
        let root_buf = root.to_path_buf();
        let (sender, receiver) = mpsc::channel();

        let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
            let Ok(event) = result else {
                return;
            };
            for mapped in translate_event(&root_buf, &event) {
                if sender.send(mapped).is_err() {
                    return;
                }
            }
        })?;

        watcher.watch(root, RecursiveMode::Recursive)?;

        Ok(Self {
            _watcher: watcher,
            receiver,
        })
    }

    /// Returns a reference to the channel receiver yielding [`WorkspaceEvent`] items.
    #[must_use]
    pub const fn events(&self) -> &Receiver<WorkspaceEvent> {
        &self.receiver
    }
}

fn translate_event(root: &Path, event: &Event) -> Vec<WorkspaceEvent> {
    let mut mapped = Vec::new();

    for path in &event.paths {
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        if is_ignored(relative) {
            continue;
        }

        let item = match event.kind {
            EventKind::Create(_) => WorkspaceEvent::Created(relative.to_path_buf()),
            EventKind::Modify(ModifyKind::Name(_)) => {
                if path.exists() {
                    WorkspaceEvent::Created(relative.to_path_buf())
                } else {
                    WorkspaceEvent::Removed(relative.to_path_buf())
                }
            }
            EventKind::Modify(_) => WorkspaceEvent::Modified(relative.to_path_buf()),
            EventKind::Remove(_) => WorkspaceEvent::Removed(relative.to_path_buf()),
            _ => continue,
        };
        mapped.push(item);
    }

    mapped
}

fn is_ignored(relative: &Path) -> bool {
    relative.components().any(|component| match component {
        Component::Normal(name) => name.to_str().is_some_and(|s| {
            IGNORED_COMPONENTS.contains(&s)
                || s.starts_with(".folio-tmp-")
                || s.starts_with(".folio-preview-")
        }),
        _ => false,
    })
}
