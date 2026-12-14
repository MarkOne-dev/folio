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
    /// Sidebar section heading for workspace files.
    pub const SHELL_EXPLORER_TITLE: MessageKey = MessageKey::from_static("shell.explorer.title");
    /// Sidebar empty state text when no workspace is open.
    pub const SHELL_EXPLORER_EMPTY: MessageKey = MessageKey::from_static("shell.explorer.empty");
    /// Main empty state headline when no folder is open.
    pub const SHELL_EMPTY_TITLE: MessageKey = MessageKey::from_static("shell.empty.title");
    /// Main empty state supporting description.
    pub const SHELL_EMPTY_DESCRIPTION: MessageKey =
        MessageKey::from_static("shell.empty.description");
    /// Primary action to open a workspace folder.
    pub const SHELL_ACTION_OPEN_FOLDER: MessageKey =
        MessageKey::from_static("shell.action.open_folder");
    /// Tooltip or label for toggling the explorer sidebar.
    pub const SHELL_ACTION_TOGGLE_SIDEBAR: MessageKey =
        MessageKey::from_static("shell.action.toggle_sidebar");
    /// Tooltip or label for switching between light and dark theme.
    pub const SHELL_ACTION_TOGGLE_THEME: MessageKey =
        MessageKey::from_static("shell.action.toggle_theme");
    /// Label indicating dark mode action.
    pub const SHELL_THEME_DARK: MessageKey = MessageKey::from_static("shell.theme.dark");
    /// Label indicating light mode action.
    pub const SHELL_THEME_LIGHT: MessageKey = MessageKey::from_static("shell.theme.light");
    /// Tooltip or label for switching the interface language.
    pub const SHELL_ACTION_SWITCH_LOCALE: MessageKey =
        MessageKey::from_static("shell.action.switch_locale");
    /// Status bar label when no repository branch is active.
    pub const SHELL_STATUS_NO_BRANCH: MessageKey =
        MessageKey::from_static("shell.status.no_branch");
    /// Status bar label when no document is active.
    pub const SHELL_STATUS_READY: MessageKey = MessageKey::from_static("shell.status.ready");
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
        .with_message(keys::SHELL_EXPLORER_TITLE, "Explorer")
        .with_message(keys::SHELL_EXPLORER_EMPTY, "No folder opened")
        .with_message(keys::SHELL_EMPTY_TITLE, "Open a documentation workspace")
        .with_message(
            keys::SHELL_EMPTY_DESCRIPTION,
            "Write, structure, validate, and version technical docs with code-level rigor.",
        )
        .with_message(keys::SHELL_ACTION_OPEN_FOLDER, "Open Folder…")
        .with_message(keys::SHELL_ACTION_TOGGLE_SIDEBAR, "Toggle sidebar")
        .with_message(keys::SHELL_ACTION_TOGGLE_THEME, "Switch theme")
        .with_message(keys::SHELL_THEME_DARK, "Dark")
        .with_message(keys::SHELL_THEME_LIGHT, "Light")
        .with_message(keys::SHELL_ACTION_SWITCH_LOCALE, "Language")
        .with_message(keys::SHELL_STATUS_NO_BRANCH, "No repository")
        .with_message(keys::SHELL_STATUS_READY, "Ready")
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
        .with_message(keys::SHELL_EXPLORER_TITLE, "Explorador")
        .with_message(keys::SHELL_EXPLORER_EMPTY, "Ninguna carpeta abierta")
        .with_message(keys::SHELL_EMPTY_TITLE, "Abre un espacio de documentación")
        .with_message(
            keys::SHELL_EMPTY_DESCRIPTION,
            "Redacta, estructura, valida y versiona documentación técnica con rigor de código.",
        )
        .with_message(keys::SHELL_ACTION_OPEN_FOLDER, "Abrir carpeta…")
        .with_message(
            keys::SHELL_ACTION_TOGGLE_SIDEBAR,
            "Mostrar u ocultar barra lateral",
        )
        .with_message(keys::SHELL_ACTION_TOGGLE_THEME, "Cambiar tema")
        .with_message(keys::SHELL_THEME_DARK, "Oscuro")
        .with_message(keys::SHELL_THEME_LIGHT, "Claro")
        .with_message(keys::SHELL_ACTION_SWITCH_LOCALE, "Idioma")
        .with_message(keys::SHELL_STATUS_NO_BRANCH, "Sin repositorio")
        .with_message(keys::SHELL_STATUS_READY, "Listo")
}
