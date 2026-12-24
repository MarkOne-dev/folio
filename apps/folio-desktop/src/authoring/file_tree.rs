//! Hierarchical directory tree builder for the project explorer using `gpui-kit` `TreeItem`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use folio_kernel::DocumentId;
use gpui_kit::component::tree::TreeItem;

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
    /// Returns `true` when the tree contains no directories or files.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.root.dirs.is_empty() && self.root.files.is_empty()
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

    /// Converts this tree into `gpui-kit` [`TreeItem`]s sorted directories-first.
    #[must_use]
    pub fn to_tree_items(&self, expanded: &BTreeSet<PathBuf>) -> Vec<TreeItem> {
        build_tree_items(&self.root, Path::new(""), expanded)
    }
}

fn build_tree_items(
    dir: &DirBuilder,
    prefix: &Path,
    expanded: &BTreeSet<PathBuf>,
) -> Vec<TreeItem> {
    let mut items = Vec::with_capacity(dir.dirs.len() + dir.files.len());
    for (name, child) in &dir.dirs {
        let path = prefix.join(name);
        let is_expanded = expanded.contains(&path);
        let children = build_tree_items(child, &path, expanded);
        items.push(
            TreeItem::new(format!("dir:{}", path.display()), name.clone())
                .folder(true)
                .expanded(is_expanded)
                .children(children),
        );
    }

    for (name, (_id, rel_path)) in &dir.files {
        items.push(TreeItem::new(
            format!("file:{}", rel_path.display()),
            name.clone(),
        ));
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_tree_should_sort_directories_before_files_and_respect_expand_state() {
        let mut tree = FileTree::default();
        tree.insert(DocumentId::new("README.md"), PathBuf::from("README.md"));
        tree.insert(
            DocumentId::new("docs/guides/intro.typ"),
            PathBuf::from("docs/guides/intro.typ"),
        );
        tree.insert(
            DocumentId::new("docs/index.md"),
            PathBuf::from("docs/index.md"),
        );

        let mut expanded = BTreeSet::new();
        expanded.insert(PathBuf::from("docs"));

        let items = tree.to_tree_items(&expanded);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id.as_ref(), "dir:docs");
        assert!(items[0].is_folder());
        assert!(items[0].is_expanded());
        assert_eq!(items[0].children.len(), 2);
        assert_eq!(
            items[0].children[0].id.as_ref().replace('\\', "/"),
            "dir:docs/guides"
        );
        assert!(!items[0].children[0].is_expanded());
        assert_eq!(items[0].children[1].id.as_ref(), "file:docs/index.md");
        assert_eq!(items[1].id.as_ref(), "file:README.md");
    }
}
