//! Typed TOML configuration for Folio with global and project-level overrides.

use std::collections::BTreeMap;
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


mod sections;

pub use sections::*;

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
    /// Integrated terminal settings.
    pub terminal: TerminalConfig,
    /// AI Agent panel settings.
    pub agent: AgentConfig,
    /// Document engine toolchains keyed by engine ID (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub engines: BTreeMap<String, EngineToolchainConfig>,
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

/// Persisted per-project PDF bundle manifest stored in `.folio/pdf.toml`.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfProjectConfig {
    /// Ordered workspace-relative file paths included in the PDF build.
    pub files: Vec<String>,
    /// Paper size (`a4`, `letter`, `legal`).
    pub paper: String,
    /// Orientation (`portrait`, `landscape`).
    pub orientation: String,
    /// Margin preset (`normal`, `narrow`, `wide`).
    pub margin: String,
    /// Insert page breaks between consecutive files.
    pub page_break_between_files: bool,
    /// Render footer page numbers.
    pub show_page_numbers: bool,
    /// Insert automatic table of contents.
    pub include_toc: bool,
    /// Optional Typst font family override (`None` = Typst default).
    pub font_family: Option<String>,
    /// Base font size in tenths of a point (e.g., `105` = `10.5pt`).
    pub font_size_tenths: u16,
    /// Optional workspace-relative path to the active style template (e.g., `templates/style.typ`).
    pub style_template: Option<String>,
    /// Paragraph line leading in hundredths of `em` (e.g., `65` = `0.65em`).
    pub leading_hundredths: u16,
    /// Justify paragraph text.
    pub justify: bool,
    /// Hex accent color (e.g., `#2563EB`).
    pub accent_color: String,
    /// Hex body text color (e.g., `#18181B`).
    pub text_color: String,
    /// Heading visual preset (`clean`, `numbered`, `underlined`, `editorial`).
    pub heading_style: String,
    /// Callout/box visual preset (`left_bar`, `soft_tint`, `bordered`, `classic_rule`).
    pub callout_style: String,
    /// Render a subtle running header on content pages.
    pub show_header: bool,
}

impl Default for PdfProjectConfig {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            paper: "a4".to_owned(),
            orientation: "portrait".to_owned(),
            margin: "normal".to_owned(),
            page_break_between_files: true,
            show_page_numbers: true,
            include_toc: false,
            font_family: None,
            font_size_tenths: 105,
            style_template: None,
            leading_hundredths: 65,
            justify: false,
            accent_color: "#2563EB".to_owned(),
            text_color: "#18181B".to_owned(),
            heading_style: "numbered".to_owned(),
            callout_style: "left_bar".to_owned(),
            show_header: false,
        }
    }
}

impl PdfProjectConfig {
    /// Returns the workspace-local `.folio/pdf.toml` path.
    #[must_use]
    pub fn project_path(workspace_root: &Path) -> PathBuf {
        workspace_root.join(".folio").join("pdf.toml")
    }

    /// Loads `.folio/pdf.toml` if present, returning defaults otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if the file exists and cannot be read or parsed.
    pub fn load_for_workspace(workspace_root: &Path) -> Result<Self, ConfigError> {
        let path = Self::project_path(workspace_root);
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        Ok(toml::from_str(&raw)?)
    }

    /// Saves `.folio/pdf.toml` inside `workspace_root`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if serialization or writing fails.
    pub fn save_for_workspace(&self, workspace_root: &Path) -> Result<(), ConfigError> {
        let path = Self::project_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let encoded = toml::to_string_pretty(self)?;
        fs::write(path, encoded)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_recent_workspace_deduplicates_moves_to_front_and_caps() {
        let mut general = GeneralConfig::default();
        for idx in 0..15 {
            general.record_recent_workspace(Path::new(&format!("/tmp/ws-{idx}")));
        }
        assert_eq!(general.recent_workspaces.len(), GeneralConfig::MAX_RECENT_WORKSPACES);
        assert_eq!(general.recent_workspaces[0], PathBuf::from("/tmp/ws-14"));

        general.record_recent_workspace(Path::new("/tmp/ws-10"));
        assert_eq!(general.recent_workspaces.len(), GeneralConfig::MAX_RECENT_WORKSPACES);
        assert_eq!(general.recent_workspaces[0], PathBuf::from("/tmp/ws-10"));
        assert_eq!(
            general
                .recent_workspaces
                .iter()
                .filter(|p| *p == Path::new("/tmp/ws-10"))
                .count(),
            1
        );
    }
}
