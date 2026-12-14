//! Typed TOML configuration for Folio with global and project-level overrides.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned while loading or persisting Folio configuration files.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Could not determine the platform configuration directory.
    #[error("unable to locate platform config directory")]
    MissingConfigDir,

    /// TOML serialization failed.
    #[error("failed to serialize config: {0}")]
    Serialize(#[from] toml::ser::Error),

    /// TOML deserialization failed.
    #[error("failed to parse config: {0}")]
    Parse(#[from] toml::de::Error),

    /// Underlying filesystem error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Supported interface theme modes persisted in user settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Light appearance.
    Light,
    /// Dark appearance.
    #[default]
    Dark,
}

/// Supported interface language codes persisted in user settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalePreference {
    /// English (`en`).
    #[default]
    En,
    /// Spanish (`es`).
    Es,
}

/// General appearance and localization settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// Active UI language.
    pub locale: LocalePreference,
    /// Active UI theme.
    pub theme: ThemePreference,
}

/// Editor behavior and typography settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    /// Wrap long lines inside the viewport.
    pub soft_wrap: bool,
    /// Editor font size in logical pixels.
    pub font_size_px: u16,
    /// Show line number gutter.
    pub show_line_numbers: bool,
    /// Automatically save modified files when switching tabs.
    pub auto_save: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            soft_wrap: true,
            font_size_px: 14,
            show_line_numbers: true,
            auto_save: false,
        }
    }
}

/// Live preview panel settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewConfig {
    /// Open the split preview pane automatically.
    pub open_by_default: bool,
    /// Recompile documents automatically while editing.
    pub auto_compile: bool,
    /// Debounce interval before triggering background compilation (milliseconds).
    pub debounce_ms: u32,
}

impl Default for PreviewConfig {
    fn default() -> Self {
        Self {
            open_by_default: true,
            auto_compile: true,
            debounce_ms: 150,
        }
    }
}

/// Analyzer rule settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyzerConfig {
    /// Enable the `folio.broken_link` validation rule.
    pub broken_link_rule: bool,
    /// Enable the `folio.missing_asset` validation rule.
    pub missing_asset_rule: bool,
}

impl Default for AnalyzerConfig {
    fn default() -> Self {
        Self {
            broken_link_rule: true,
            missing_asset_rule: true,
        }
    }
}

/// Version control integration settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GitConfig {
    /// Display inline Git status letters inside the file tree.
    pub show_tree_badges: bool,
    /// Refresh repository status automatically after saving a file.
    pub auto_refresh_on_save: bool,
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            show_tree_badges: true,
            auto_refresh_on_save: true,
        }
    }
}

/// Complete typed Folio configuration document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolioConfig {
    /// General appearance and language preferences.
    pub general: GeneralConfig,
    /// Source editor settings.
    pub editor: EditorConfig,
    /// Live preview settings.
    pub preview: PreviewConfig,
    /// Cross-document analyzer settings.
    pub analyzer: AnalyzerConfig,
    /// Git integration settings.
    pub git: GitConfig,
}

impl FolioConfig {
    /// Returns the platform-standard global configuration file path.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::MissingConfigDir`] if the OS exposes no config directory.
    pub fn default_path() -> Result<PathBuf, ConfigError> {
        let base = dirs::config_dir().ok_or(ConfigError::MissingConfigDir)?;
        Ok(base.join("folio").join("settings.toml"))
    }

    /// Loads configuration from `path`, returning defaults if the file does not exist yet.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if reading or parsing fails.
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let config = toml::from_str(&raw)?;
        Ok(config)
    }

    /// Loads the global user configuration from [`Self::default_path`].
    ///
    /// Returns defaults silently if the file does not exist yet.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if the path cannot be resolved or parsing fails.
    pub fn load_global() -> Result<Self, ConfigError> {
        Self::load_from(&Self::default_path()?)
    }

    /// Persists this configuration to `path`, creating parent directories as needed.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if serialization or writing fails.
    pub fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let encoded = toml::to_string_pretty(self)?;
        fs::write(path, encoded)?;
        Ok(())
    }

    /// Persists this configuration to [`Self::default_path`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if resolving, serializing, or writing fails.
    pub fn save_global(&self) -> Result<(), ConfigError> {
        self.save_to(&Self::default_path()?)
    }

    /// Loads optional `.folio/config.toml` overrides from `workspace_root` on top of `self`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if the workspace override exists and cannot be parsed.
    pub fn with_workspace_override(&self, workspace_root: &Path) -> Result<Self, ConfigError> {
        let override_path = workspace_root.join(".folio").join("config.toml");
        if !override_path.exists() {
            return Ok(self.clone());
        }
        Self::load_from(&override_path)
    }
}
