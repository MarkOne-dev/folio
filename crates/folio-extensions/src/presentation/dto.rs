//! Request/Response DTOs, syntactic validation, and error mapping for `folio-extensions`.

use std::collections::BTreeSet;

use folio_kernel::{DomainError, HostPlatform};
use serde::{Deserialize, Serialize};

use crate::domain::{ExtensionDescriptor, ExtensionKind, InstallFilter};

/// Standardized presentation error code (protocol-agnostic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresentationErrorCode {
    /// Input failed syntactic validation.
    InvalidInput,
    /// Target extension was not found.
    NotFound,
    /// Host OS/architecture is incompatible with the extension.
    UnsupportedPlatform,
    /// Operation conflicts with current state.
    Conflict,
    /// Upstream network or local storage adapter failed.
    Unavailable,
}

/// Standardized error DTO returned by [`super::ExtensionsController`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationError {
    /// Machine-readable error category.
    pub code: PresentationErrorCode,
    /// Human-readable message safe to show in UI/CLI.
    pub message: String,
}

impl From<DomainError> for PresentationError {
    fn from(err: DomainError) -> Self {
        let code = match &err {
            DomainError::Validation(_) => PresentationErrorCode::InvalidInput,
            DomainError::NotFound(_) => PresentationErrorCode::NotFound,
            DomainError::UnsupportedPlatform(_) => PresentationErrorCode::UnsupportedPlatform,
            DomainError::Conflict(_) => PresentationErrorCode::Conflict,
            DomainError::Infrastructure(_) => PresentationErrorCode::Unavailable,
        };
        Self {
            code,
            message: err.to_string(),
        }
    }
}

/// Request DTO for querying extensions.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchExtensionsRequest {
    /// Raw search query entered by the user.
    pub query: String,
    /// Installation filter (`all`, `installed`, `not_installed`).
    pub filter: String,
}

impl SearchExtensionsRequest {
    /// Parses syntactic filter string into [`InstallFilter`].
    ///
    /// # Errors
    /// Returns [`PresentationError`] with [`PresentationErrorCode::InvalidInput`] on unknown filter.
    pub fn parsed_filter(&self) -> Result<InstallFilter, PresentationError> {
        match self.filter.trim().to_ascii_lowercase().as_str() {
            "" | "all" => Ok(InstallFilter::All),
            "installed" => Ok(InstallFilter::Installed),
            "not_installed" | "not-installed" => Ok(InstallFilter::NotInstalled),
            other => Err(PresentationError {
                code: PresentationErrorCode::InvalidInput,
                message: format!("invalid extension filter: '{other}'"),
            }),
        }
    }
}

/// Request DTO for installing an extension.
#[derive(Debug, Clone, Deserialize)]
pub struct InstallExtensionRequest {
    /// Extension identifier to install.
    pub extension_id: String,
}

impl InstallExtensionRequest {
    /// Performs syntactic validation (non-empty trimmed ID).
    ///
    /// # Errors
    /// Returns [`PresentationError`] if `extension_id` is empty.
    pub fn normalized_id(&self) -> Result<&str, PresentationError> {
        let trimmed = self.extension_id.trim();
        if trimmed.is_empty() {
            return Err(PresentationError {
                code: PresentationErrorCode::InvalidInput,
                message: "extension_id cannot be empty".to_owned(),
            });
        }
        Ok(trimmed)
    }
}

/// Request DTO for uninstalling an extension.
#[derive(Debug, Clone, Deserialize)]
pub struct UninstallExtensionRequest {
    /// Extension identifier to remove.
    pub extension_id: String,
}

impl UninstallExtensionRequest {
    /// Performs syntactic validation (non-empty trimmed ID).
    ///
    /// # Errors
    /// Returns [`PresentationError`] if `extension_id` is empty.
    pub fn normalized_id(&self) -> Result<&str, PresentationError> {
        let trimmed = self.extension_id.trim();
        if trimmed.is_empty() {
            return Err(PresentationError {
                code: PresentationErrorCode::InvalidInput,
                message: "extension_id cannot be empty".to_owned(),
            });
        }
        Ok(trimmed)
    }
}

/// Response DTO / `ViewModel` representing a single extension card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtensionCardDto {
    /// Extension identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Short description.
    pub description: String,
    /// Extension category.
    pub kind: ExtensionKind,
    /// Whether it is currently installed locally.
    pub installed: bool,
    /// Whether it is compatible with the current host platform.
    pub supported: bool,
    /// Optional incompatibility reason for tooltips/badges.
    pub unsupported_reason: Option<String>,
}

impl ExtensionCardDto {
    /// Maps a domain [`ExtensionDescriptor`] into a presentation [`ExtensionCardDto`].
    #[must_use]
    pub fn from_descriptor<T: ExtensionDescriptor>(
        item: &T,
        installed_ids: &BTreeSet<String>,
        host: HostPlatform,
    ) -> Self {
        let compat = item.check_compatibility(host);
        let unsupported_reason = match &compat {
            crate::domain::PackageCompatibility::Supported => None,
            crate::domain::PackageCompatibility::Unsupported(reason) => Some(reason.clone()),
        };
        Self {
            id: item.id().to_owned(),
            name: item.display_name().to_owned(),
            description: item.description().to_owned(),
            kind: item.kind(),
            installed: installed_ids.contains(item.id()),
            supported: compat.is_supported(),
            unsupported_reason,
        }
    }
}

/// Response DTO summarizing a catalog query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogSummaryDto {
    /// Total entries in the catalog.
    pub total_count: usize,
    /// Number of locally installed entries.
    pub installed_count: usize,
    /// Filtered view models ready for presentation.
    pub items: Vec<ExtensionCardDto>,
}
