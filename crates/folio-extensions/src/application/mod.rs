//! Application layer: Use cases & queries for `folio-extensions`.

pub mod registry_service;

pub use registry_service::{
    filter_extensions, install_extension, sync_catalog, uninstall_extension,
};
