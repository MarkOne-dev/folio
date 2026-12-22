//! Minimalist command palette identifiers and filtering helpers.

use folio_settings::i18n::MessageKey;
use folio_settings::i18n::locales::keys;

/// Actions exposed through Folio's command palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    OpenFolder,
    OpenRecentProjects,
    OpenInNewWindow,
    NewWindow,
    SaveDocument,
    ToggleSidebar,
    TogglePreview,
    ToggleDiagnostics,
    ToggleGitView,
    SwitchBranch,
    ExportPdf,
    OpenSettings,
    ToggleTheme,
    SwitchLocale,
    ManageWorkspaceTrust,
    ClearTrustedWorkspaces,
    CheckForUpdates,
}

impl PaletteCommand {
    /// All available commands in display order.
    pub const ALL: &'static [Self] = &[
        Self::OpenFolder,
        Self::OpenRecentProjects,
        Self::OpenInNewWindow,
        Self::NewWindow,
        Self::SaveDocument,
        Self::ToggleSidebar,
        Self::TogglePreview,
        Self::ToggleDiagnostics,
        Self::ToggleGitView,
        Self::SwitchBranch,
        Self::ExportPdf,
        Self::OpenSettings,
        Self::ToggleTheme,
        Self::SwitchLocale,
        Self::ManageWorkspaceTrust,
        Self::ClearTrustedWorkspaces,
        Self::CheckForUpdates,
    ];

    /// Stable identifier used to build `ElementId`s.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::OpenFolder => "cmd:open-folder",
            Self::OpenRecentProjects => "cmd:open-recent-projects",
            Self::OpenInNewWindow => "cmd:open-in-new-window",
            Self::NewWindow => "cmd:new-window",
            Self::SaveDocument => "cmd:save-document",
            Self::ToggleSidebar => "cmd:toggle-sidebar",
            Self::TogglePreview => "cmd:toggle-preview",
            Self::ToggleDiagnostics => "cmd:toggle-diagnostics",
            Self::ToggleGitView => "cmd:toggle-git-view",
            Self::SwitchBranch => "cmd:switch-branch",
            Self::ExportPdf => "cmd:export-pdf",
            Self::OpenSettings => "cmd:open-settings",
            Self::ToggleTheme => "cmd:toggle-theme",
            Self::SwitchLocale => "cmd:switch-locale",
            Self::ManageWorkspaceTrust => "cmd:manage-workspace-trust",
            Self::ClearTrustedWorkspaces => "cmd:clear-trusted-workspaces",
            Self::CheckForUpdates => "cmd:check-for-updates",
        }
    }

    /// Semantic localization key for this command's display label.
    #[must_use]
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::OpenFolder => keys::SHELL_ACTION_OPEN_FOLDER,
            Self::SaveDocument => keys::EDITOR_ACTION_SAVE,
            Self::ToggleSidebar => keys::SHELL_ACTION_TOGGLE_SIDEBAR,
            Self::TogglePreview => keys::PREVIEW_ACTION_TOGGLE,
            Self::ToggleDiagnostics => keys::DIAGNOSTICS_ACTION_TOGGLE,
            Self::ToggleGitView => keys::GIT_ACTION_TOGGLE_VIEW,
            Self::SwitchBranch => keys::GIT_BRANCH_SWITCH,
            Self::ExportPdf => keys::PDF_ACTION_OPEN,
            Self::OpenSettings => keys::SETTINGS_TITLE,
            Self::ToggleTheme => keys::SHELL_ACTION_TOGGLE_THEME,
            Self::SwitchLocale => keys::SHELL_ACTION_SWITCH_LOCALE,
            Self::OpenRecentProjects
            | Self::OpenInNewWindow
            | Self::NewWindow
            | Self::ManageWorkspaceTrust
            | Self::ClearTrustedWorkspaces
            | Self::CheckForUpdates => keys::APP_NAME,
        }
    }

    /// Optional static English label when no dedicated localization key is defined.
    #[must_use]
    pub const fn static_label(self) -> Option<&'static str> {
        match self {
            Self::OpenRecentProjects => Some("Open Recent Projects…"),
            Self::NewWindow => Some("New Window"),
            Self::OpenInNewWindow => Some("Open in New Window…"),
            Self::ManageWorkspaceTrust => Some("Workspace: Manage Trust / Restricted Mode"),
            Self::ClearTrustedWorkspaces => Some("Workspace: Clear Trusted Workspaces"),
            Self::CheckForUpdates => Some("Check for Updates…"),
            _ => None,
        }
    }
}
