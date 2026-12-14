//! Built-in baseline locale catalogs and well-known semantic keys.

use crate::{InMemoryCatalog, LocaleId};

/// Built-in semantic localization keys shared across Folio crates.
pub mod keys {
    use crate::MessageKey;

    /// Application display name.
    pub const APP_NAME: MessageKey = MessageKey::from_static("app.name");
    /// Diagnostic count summary (pluralized with `count`).
    pub const DIAGNOSTICS_SUMMARY: MessageKey = MessageKey::from_static("diagnostics.summary");
    /// Broken internal link diagnostic message (`target`).
    pub const VALIDATOR_BROKEN_LINK: MessageKey =
        MessageKey::from_static("validator.broken_link.message");
    /// Missing asset diagnostic message (`path`).
    pub const VALIDATOR_MISSING_ASSET: MessageKey =
        MessageKey::from_static("validator.missing_asset.message");
    /// Engine compilation failure message (`engine`, `reason`).
    pub const ENGINE_COMPILE_FAILED: MessageKey =
        MessageKey::from_static("engine.compile_failed.message");
}

/// Returns the default English (`en`) baseline catalog.
#[must_use]
pub fn english() -> InMemoryCatalog {
    InMemoryCatalog::new(LocaleId::from_static("en"))
        .with_message(keys::APP_NAME, "Folio")
        .with_plural(
            keys::DIAGNOSTICS_SUMMARY,
            "{count} issue found",
            "{count} issues found",
        )
        .with_message(
            keys::VALIDATOR_BROKEN_LINK,
            "Broken internal link to '{target}'",
        )
        .with_message(
            keys::VALIDATOR_MISSING_ASSET,
            "Referenced asset '{path}' was not found",
        )
        .with_message(
            keys::ENGINE_COMPILE_FAILED,
            "{engine} compilation failed: {reason}",
        )
}

/// Returns the baseline Spanish (`es`) catalog.
#[must_use]
pub fn spanish() -> InMemoryCatalog {
    InMemoryCatalog::new(LocaleId::from_static("es"))
        .with_message(keys::APP_NAME, "Folio")
        .with_plural(
            keys::DIAGNOSTICS_SUMMARY,
            "Se encontró {count} problema",
            "Se encontraron {count} problemas",
        )
        .with_message(
            keys::VALIDATOR_BROKEN_LINK,
            "Enlace interno roto hacia '{target}'",
        )
        .with_message(
            keys::VALIDATOR_MISSING_ASSET,
            "No se encontró el recurso referenciado '{path}'",
        )
        .with_message(
            keys::ENGINE_COMPILE_FAILED,
            "Error al compilar con {engine}: {reason}",
        )
}
