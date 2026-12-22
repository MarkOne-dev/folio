//! Application layer: Use cases & compilation runtime for `folio-authoring`.

pub mod runtime;

use std::path::{Path, PathBuf};

use folio_kernel::{DomainError, DomainResult};

use crate::domain::ProjectScaffoldPort;

/// Creates a new project using [`ProjectScaffoldPort`] after verifying domain invariants.
///
/// # Errors
/// Returns [`DomainError::Validation`] if `name` or `template_id` is invalid.
pub fn create_project<P: ProjectScaffoldPort>(
    port: &P,
    target_dir: &Path,
    name: &str,
    template_id: &str,
) -> DomainResult<PathBuf> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(DomainError::Validation(
            "project name cannot be empty".to_owned(),
        ));
    }
    if template_id.trim().is_empty() {
        return Err(DomainError::Validation(
            "template id cannot be empty".to_owned(),
        ));
    }
    port.scaffold(target_dir, trimmed_name, template_id)
}
