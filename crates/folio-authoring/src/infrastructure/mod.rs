//! Infrastructure layer: Concrete workspace, Typst engine, and runtime adapters.

use std::path::{Path, PathBuf};

use folio_kernel::{DomainError, DomainResult};

pub use folio_core as core;
pub use folio_engine_typst as typst;
pub use folio_runtime as runtime;
pub use folio_workspace as workspace;

use crate::domain::ProjectScaffoldPort;

/// Concrete [`ProjectScaffoldPort`] backed by [`folio_workspace::scaffold_project`].
#[derive(Debug, Default, Clone, Copy)]
pub struct WorkspaceScaffoldAdapter;

impl ProjectScaffoldPort for WorkspaceScaffoldAdapter {
    fn scaffold(&self, target_dir: &Path, name: &str, template_id: &str) -> DomainResult<PathBuf> {
        let registry = folio_workspace::TemplateRegistry::with_defaults();
        let template = registry.find(template_id).ok_or_else(|| {
            DomainError::NotFound(format!("unknown project template: {template_id}"))
        })?;
        folio_workspace::scaffold_project(target_dir, name, template, false)
            .map(|res| res.root)
            .map_err(|err| DomainError::Infrastructure(err.to_string()))
    }
}
