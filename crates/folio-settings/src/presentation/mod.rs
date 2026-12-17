//! Presentation layer for `folio-settings`: DTOs, syntactic validation, and [`SettingsController`].

use crate::infrastructure::config::FolioConfig;
use folio_kernel::DomainError;
use serde::{Deserialize, Serialize};

use crate::application::{load_settings, reset_settings, save_settings};
use crate::domain::SettingsRepositoryPort;

/// Standardized presentation error for settings operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsErrorDto {
    /// Machine-readable error kind.
    pub kind: &'static str,
    /// Human-readable error message.
    pub message: String,
}

impl From<DomainError> for SettingsErrorDto {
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

/// Request DTO for updating a font size preference.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct FontSizeRequest {
    /// Requested pixel size.
    pub px: u16,
}

impl FontSizeRequest {
    /// Validates that `px` is within `10..=24`.
    ///
    /// # Errors
    /// Returns [`SettingsErrorDto`] if out of range.
    pub fn validate(self) -> Result<u16, SettingsErrorDto> {
        if !(10..=24).contains(&self.px) {
            return Err(SettingsErrorDto {
                kind: "invalid_input",
                message: format!("font size {} must be between 10 and 24", self.px),
            });
        }
        Ok(self.px)
    }
}

/// Presentation controller for Settings & Localization.
pub struct SettingsController;

impl SettingsController {
    /// Loads settings via [`load_settings`].
    ///
    /// # Errors
    /// Returns [`SettingsErrorDto`] on failure.
    pub fn load<R: SettingsRepositoryPort>(repo: &R) -> Result<FolioConfig, SettingsErrorDto> {
        load_settings(repo).map_err(SettingsErrorDto::from)
    }

    /// Saves settings via [`save_settings`].
    ///
    /// # Errors
    /// Returns [`SettingsErrorDto`] on failure.
    pub fn save<R: SettingsRepositoryPort>(
        repo: &R,
        config: &FolioConfig,
    ) -> Result<(), SettingsErrorDto> {
        save_settings(repo, config).map_err(SettingsErrorDto::from)
    }

    /// Resets settings to defaults via [`reset_settings`].
    ///
    /// # Errors
    /// Returns [`SettingsErrorDto`] on failure.
    pub fn reset<R: SettingsRepositoryPort>(repo: &R) -> Result<FolioConfig, SettingsErrorDto> {
        reset_settings(repo).map_err(SettingsErrorDto::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_size_request_rejects_out_of_range() {
        assert!(FontSizeRequest { px: 4 }.validate().is_err());
        assert_eq!(FontSizeRequest { px: 14 }.validate(), Ok(14));
    }
}
