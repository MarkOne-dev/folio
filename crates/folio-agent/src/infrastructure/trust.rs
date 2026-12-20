//! Persistent registry of user-trusted workspaces (similar to Zed's Worktree Trust).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Persistent set of canonical workspace paths explicitly trusted by the user.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrustedWorkspaceStore {
    /// Canonicalized (or normalized) workspace root paths.
    pub trusted_roots: BTreeSet<PathBuf>,
}

impl TrustedWorkspaceStore {
    /// Default persistence path (`~/.local/share/folio/trusted_workspaces.json`).
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join("folio").join("trusted_workspaces.json"))
    }

    /// Loads the store from disk, returning an empty store if missing or invalid.
    #[must_use]
    pub fn load_default() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Persists the store to disk (best-effort).
    pub fn save_default(&self) {
        let Some(path) = Self::default_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(encoded) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, encoded);
        }
    }

    fn normalize(path: &Path) -> PathBuf {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    }

    /// Returns `true` if `workspace_root` (or any ancestor directory) is trusted.
    #[must_use]
    pub fn is_trusted(&self, workspace_root: &Path) -> bool {
        let norm = Self::normalize(workspace_root);
        self.trusted_roots
            .iter()
            .any(|trusted| norm == *trusted || norm.starts_with(trusted))
    }

    /// Marks `workspace_root` as trusted.
    pub fn trust(&mut self, workspace_root: &Path) {
        self.trusted_roots.insert(Self::normalize(workspace_root));
    }

    /// Removes `workspace_root` from the trusted set.
    pub fn untrust(&mut self, workspace_root: &Path) {
        let norm = Self::normalize(workspace_root);
        self.trusted_roots.remove(&norm);
    }

    /// Removes all trusted workspace roots.
    pub fn clear(&mut self) {
        self.trusted_roots.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_workspace_store_tracks_exact_and_child_paths() {
        let temp = std::env::temp_dir().join(format!(
            "folio-trust-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let child = temp.join("project-a");
        assert!(fs::create_dir_all(&child).is_ok());

        let mut store = TrustedWorkspaceStore::default();
        assert!(!store.is_trusted(&child));

        store.trust(&temp);
        assert!(store.is_trusted(&temp));
        assert!(store.is_trusted(&child));

        store.untrust(&temp);
        assert!(!store.is_trusted(&child));

        store.trust(&child);
        assert!(store.is_trusted(&child));
        store.clear();
        assert!(!store.is_trusted(&child));

        let _ = fs::remove_dir_all(&temp);
    }
}
