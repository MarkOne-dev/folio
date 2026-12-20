//! Hexagonal compiler/rendering engine adapters (Typst, Tectonic, Pandoc, and custom CLI engines).

pub mod generic_cli;
pub mod pdf_rasterizer;
pub mod typst;

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SHADOW_SEQ: AtomicU64 = AtomicU64::new(1);

/// Resolves a workspace document path (which may be relative to `ws_root` or absolute)
/// into an absolute path verified to lie inside `ws_root`.
pub(super) fn resolve_doc_path_in_workspace(
    doc_path: &Path,
    ws_root: Option<&Path>,
) -> Option<PathBuf> {
    let root = ws_root?;
    if doc_path.is_absolute() {
        doc_path
            .starts_with(root)
            .then(|| doc_path.to_path_buf())
    } else if doc_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        None
    } else {
        Some(root.join(doc_path))
    }
}

/// RAII temporary shadow file placed in a document's own directory so CLI engines
/// resolve relative asset/import paths from the document's real folder.
pub(super) struct TempShadowFile {
    pub(super) path: PathBuf,
}

impl TempShadowFile {
    /// Creates a hidden shadow file beside `doc_path` when `doc_path` resolves inside `ws_root`.
    pub(super) fn create_for_document(
        doc_path: &Path,
        ws_root: Option<&Path>,
        default_ext: &str,
        content: &str,
    ) -> Option<Self> {
        let resolved = resolve_doc_path_in_workspace(doc_path, ws_root)?;
        let dir = resolved.parent()?;
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or(default_ext);
        let seq = SHADOW_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".folio-preview-{}-{seq}.{ext}", std::process::id()));
        fs::write(&path, content).ok()?;
        Some(Self { path })
    }
}

impl Drop for TempShadowFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::{TempShadowFile, resolve_doc_path_in_workspace};
    use std::fs;
    use std::path::Path;

    #[test]
    fn resolves_relative_workspace_doc_path_and_creates_shadow_in_subdir() {
        let root = std::env::temp_dir().join(format!("folio-shadow-test-{}", std::process::id()));
        let chapter_dir = root.join("chapters").join("chapter-1");
        assert!(fs::create_dir_all(&chapter_dir).is_ok());

        let rel_doc = Path::new("chapters/chapter-1/main.typ");
        let resolved = resolve_doc_path_in_workspace(rel_doc, Some(&root));
        assert_eq!(
            resolved.as_deref(),
            Some(chapter_dir.join("main.typ").as_path())
        );

        let shadow = TempShadowFile::create_for_document(rel_doc, Some(&root), "typ", "= Hi");
        assert!(shadow.is_some());
        if let Some(shadow) = shadow {
            assert_eq!(shadow.path.parent(), Some(chapter_dir.as_path()));
            assert!(shadow.path.is_file());

            let shadow_path = shadow.path.clone();
            drop(shadow);
            assert!(!shadow_path.exists());
        }

        let _ = fs::remove_dir_all(&root);
    }
}
