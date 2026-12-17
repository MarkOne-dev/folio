//! Presentation layer for `folio-authoring`: DTOs, syntactic validation, and [`AuthoringController`].

use std::path::{Path, PathBuf};

use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

use crate::application::create_project;
use crate::domain::ProjectScaffoldPort;

/// Standardized presentation error for authoring operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthoringErrorDto {
    /// Machine-readable error kind.
    pub kind: &'static str,
    /// Human-readable error message.
    pub message: String,
}

impl From<DomainError> for AuthoringErrorDto {
    fn from(err: DomainError) -> Self {
        let kind = match &err {
            DomainError::Validation(_) => "invalid_input",
            DomainError::NotFound(_) => "not_found",
            DomainError::Conflict(_) => "conflict",
            DomainError::UnsupportedPlatform(_) => "unsupported_platform",
            DomainError::Infrastructure(_) => "io_error",
        };
        Self {
            kind,
            message: err.to_string(),
        }
    }
}

/// Request DTO for scaffolding a new project.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateProjectRequest {
    /// Project name entered by the user.
    pub name: String,
    /// Selected template identifier.
    pub template_id: String,
}

impl CreateProjectRequest {
    /// Performs syntactic validation before invoking application use cases.
    ///
    /// # Errors
    /// Returns [`AuthoringErrorDto`] if `name` or `template_id` is empty.
    pub fn validate(&self) -> Result<(&str, &str), AuthoringErrorDto> {
        let name = self.name.trim();
        let template = self.template_id.trim();
        if name.is_empty() || template.is_empty() {
            return Err(AuthoringErrorDto {
                kind: "invalid_input",
                message: "project name and template_id are required".to_owned(),
            });
        }
        Ok((name, template))
    }
}

/// Presentation controller for Workspace & Document Authoring.
pub struct AuthoringController;

impl AuthoringController {
    /// Validates [`CreateProjectRequest`] and delegates to [`create_project`].
    ///
    /// # Errors
    /// Returns [`AuthoringErrorDto`] on invalid input or scaffold failure.
    pub fn create_project<P: ProjectScaffoldPort>(
        port: &P,
        target_dir: &Path,
        request: &CreateProjectRequest,
    ) -> Result<PathBuf, AuthoringErrorDto> {
        let (name, template_id) = request.validate()?;
        create_project(port, target_dir, name, template_id).map_err(AuthoringErrorDto::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_project_rejects_blank_name_at_presentation_layer() {
        let req = CreateProjectRequest {
            name: "  ".to_owned(),
            template_id: "notes".to_owned(),
        };
        assert!(req.validate().is_err());
    }
}
