//! Presentation layer for `folio-extensions` (framework-agnostic DTOs, validation, error mapping, and controller).

pub mod controller;
pub mod dto;

pub use controller::ExtensionsController;
pub use dto::{
    CatalogSummaryDto, ExtensionCardDto, InstallExtensionRequest, PresentationError,
    PresentationErrorCode, SearchExtensionsRequest, UninstallExtensionRequest,
};
