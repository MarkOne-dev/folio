//! Domain layer for Workspace & Document Authoring (zero I/O).

use std::path::{Path, PathBuf};

use folio_kernel::DocumentFormat;
use folio_kernel::DomainResult;

/// Domain port for scaffolding new Folio projects.
pub trait ProjectScaffoldPort {
    /// Scaffolds a new project at `target_dir` using `template_id`.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] if validation or directory creation fails.
    fn scaffold(&self, target_dir: &Path, name: &str, template_id: &str) -> DomainResult<PathBuf>;
}

/// Summary value object for an authored document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentMeta {
    /// Document title or file name.
    pub title: String,
    /// Detected document format.
    pub format: DocumentFormat,
}
