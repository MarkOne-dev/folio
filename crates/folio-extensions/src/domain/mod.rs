//! Domain layer for the Extensions & Registries Bounded Context (zero I/O).

pub mod extension;
pub mod ports;

pub use extension::{
    ExtensionDescriptor, ExtensionId, ExtensionKind, InstallFilter, InstallState,
    PackageCompatibility,
};
pub use ports::{ExtensionCatalogPort, ExtensionInstallerPort};
