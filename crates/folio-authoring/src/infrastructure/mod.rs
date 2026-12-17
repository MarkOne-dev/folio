//! Infrastructure layer: Concrete workspace and Hexagonal document engine adapters.

pub mod engines;
pub mod workspace;

use std::path::{Path, PathBuf};

use folio_kernel::{DomainError, DomainResult};

pub use engines::typst;

use crate::domain::ProjectScaffoldPort;

/// Concrete [`ProjectScaffoldPort`] backed by [`workspace::scaffold_project`].
#[derive(Debug, Default, Clone, Copy)]
pub struct WorkspaceScaffoldAdapter;

impl ProjectScaffoldPort for WorkspaceScaffoldAdapter {
    fn scaffold(&self, target_dir: &Path, name: &str, template_id: &str) -> DomainResult<PathBuf> {
        let registry = workspace::TemplateRegistry::with_defaults();
        let template = registry.find(template_id).ok_or_else(|| {
            DomainError::NotFound(format!("unknown project template: {template_id}"))
        })?;
        workspace::scaffold_project(target_dir, name, template, false)
            .map(|res| res.root)
            .map_err(|err| DomainError::Infrastructure(err.to_string()))
    }
}
