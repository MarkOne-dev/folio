//! Hexagonal compiler/rendering engine adapters (Typst, Tectonic, Pandoc, and custom CLI engines).

pub mod generic_cli;
pub mod typst;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SHADOW_SEQ: AtomicU64 = AtomicU64::new(1);

/// RAII temporary shadow file placed in a document's own directory so CLI engines
/// resolve relative asset/import paths from the document's real folder.
pub(super) struct TempShadowFile {
    pub(super) path: PathBuf,
}

impl TempShadowFile {
    /// Creates a hidden shadow file beside `doc_path` when `doc_path` lies inside `ws_root`.
    pub(super) fn create_for_document(
        doc_path: &Path,
        ws_root: Option<&Path>,
        default_ext: &str,
        content: &str,
    ) -> Option<Self> {
        let dir = ws_root
            .filter(|root| doc_path.starts_with(root))
            .and_then(|_| doc_path.parent())?;
        let ext = doc_path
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
