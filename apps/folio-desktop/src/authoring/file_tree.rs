//! Hierarchical directory tree builder and flattener for the Zed-style project explorer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use folio_kernel::DocumentId;

/// A single visible row produced by flattening an expanded [`FileTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisibleTreeRow {
    /// A collapsible directory row.
    Directory {
        /// Display name of this folder segment.
        name: String,
        /// Workspace-relative path used as stable identity and expand key.
        path: PathBuf,
        /// Nesting depth starting at 0.
        depth: usize,
        /// Whether this directory is currently expanded.
        expanded: bool,
    },
    /// A selectable documentation file row.
    File {
        /// File name with extension.
        name: String,
        /// Stable document identifier.
        id: DocumentId,
        /// Workspace-relative file path.
        relative_path: PathBuf,
        /// Nesting depth starting at 0.
        depth: usize,
    },
}

#[derive(Debug, Default)]
struct DirBuilder {
    dirs: BTreeMap<String, Self>,
    files: BTreeMap<String, (DocumentId, PathBuf)>,
}

/// Tree representation of workspace documents sorted directories-first.
#[derive(Debug, Default)]
pub struct FileTree {
    root: DirBuilder,
}

impl FileTree {
    /// Builds a tree from an iterator of `(DocumentId, relative_path)` pairs.
    #[must_use]
    pub fn from_entries(entries: impl IntoIterator<Item = (DocumentId, PathBuf)>) -> Self {
        let mut tree = Self::default();
        for (id, rel_path) in entries {
            tree.insert(id, rel_path);
        }
        tree
    }

    /// Builds a complete explorer tree from a [`folio_authoring::workspace::Workspace`],
    /// including supported documents, image assets, all other workspace files, and empty directories.
    #[must_use]
    pub fn from_workspace(ws: &folio_authoring::workspace::Workspace) -> Self {
        let mut tree = Self::default();
        for dir in ws.directory_paths() {
            tree.insert_dir(dir);
        }
        for entry in ws.entries() {
            tree.insert(entry.id().clone(), entry.relative_path().to_path_buf());
        }
        for path in ws.asset_paths().chain(ws.other_file_paths()) {
            tree.insert(DocumentId::from_path(path), path.clone());
        }
        tree
    }

    fn insert_dir(&mut self, rel_dir: &Path) {
        let mut current = &mut self.root;
        for component in rel_dir.components() {
            if let Component::Normal(name) = component {
                let seg = name.to_string_lossy().into_owned();
                current = current.dirs.entry(seg).or_default();
            }
        }
    }

    fn insert(&mut self, id: DocumentId, rel_path: PathBuf) {
        let parts: Vec<String> = rel_path
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();

        let Some((file_name, parent_dirs)) = parts.split_last() else {
            return;
        };

        let mut current = &mut self.root;
        for segment in parent_dirs {
            current = current.dirs.entry(segment.clone()).or_default();
        }
        current.files.insert(file_name.clone(), (id, rel_path));
    }

    /// Returns all currently visible rows in display order (directories before files).
    #[must_use]
    pub fn flatten(&self, expanded: &BTreeSet<PathBuf>) -> Vec<VisibleTreeRow> {
        let mut rows = Vec::new();
        flatten_dir(&self.root, Path::new(""), 0, expanded, &mut rows);
        rows
    }

    /// Collects all directory paths in the tree (useful for defaulting folders expanded).
    #[must_use]
    pub fn all_dir_paths(&self) -> BTreeSet<PathBuf> {
        let mut dirs = BTreeSet::new();
        collect_dirs(&self.root, Path::new(""), &mut dirs);
        dirs
    }
}

fn collect_dirs(dir: &DirBuilder, prefix: &Path, out: &mut BTreeSet<PathBuf>) {
    for (name, child) in &dir.dirs {
        let path = prefix.join(name);
        out.insert(path.clone());
        collect_dirs(child, &path, out);
    }
}

fn flatten_dir(
    dir: &DirBuilder,
    prefix: &Path,
    depth: usize,
    expanded: &BTreeSet<PathBuf>,
    out: &mut Vec<VisibleTreeRow>,
) {
    for (name, child) in &dir.dirs {
        let path = prefix.join(name);
        let is_expanded = expanded.contains(&path);
        out.push(VisibleTreeRow::Directory {
            name: name.clone(),
            path: path.clone(),
            depth,
            expanded: is_expanded,
        });
        if is_expanded {
            flatten_dir(child, &path, depth + 1, expanded, out);
        }
    }

    for (name, (id, rel_path)) in &dir.files {
        out.push(VisibleTreeRow::File {
            name: name.clone(),
            id: id.clone(),
            relative_path: rel_path.clone(),
            depth,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_tree_should_sort_directories_before_files_and_respect_expand_state() {
        let entries = vec![
            (DocumentId::new("README.md"), PathBuf::from("README.md")),
            (
                DocumentId::new("docs/guides/intro.typ"),
                PathBuf::from("docs/guides/intro.typ"),
            ),
            (
                DocumentId::new("docs/index.md"),
                PathBuf::from("docs/index.md"),
            ),
        ];

        let tree = FileTree::from_entries(entries);
        let mut expanded = BTreeSet::new();
        expanded.insert(PathBuf::from("docs"));

        let rows = tree.flatten(&expanded);
        assert_eq!(rows.len(), 4);
        assert!(matches!(
            &rows[0],
            VisibleTreeRow::Directory { name, depth: 0, expanded: true, .. } if name == "docs"
        ));
        assert!(matches!(
            &rows[1],
            VisibleTreeRow::Directory { name, depth: 1, expanded: false, .. } if name == "guides"
        ));
        assert!(matches!(
            &rows[2],
            VisibleTreeRow::File { name, depth: 1, .. } if name == "index.md"
        ));
        assert!(matches!(
            &rows[3],
            VisibleTreeRow::File { name, depth: 0, .. } if name == "README.md"
        ));
    }
}
