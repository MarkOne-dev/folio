//! Extensible Docs-as-Code project scaffolder and built-in template registry.

mod architecture;
mod presets;
mod templates;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

pub use architecture::{ProjectArchitecture, generate_project_files};
pub use presets::{
    DocumentLanguage, ProjectLayout, StylePreset, discover_style_packs, folio_styles_dir,
    generate_preset_project_files,
};
pub use templates::{DualTemplate, HybridTemplate, MarkdownTemplate, TypstTemplate};

/// Errors returned while validating or generating a new Folio project.
#[derive(Debug, Error)]
pub enum ScaffoldError {
    /// Project name is empty or contains invalid path characters.
    #[error("invalid project name: {0}")]
    InvalidName(String),
    /// Target directory already exists and is not empty.
    #[error("target directory already exists: {0}")]
    AlreadyExists(PathBuf),
    /// Filesystem failure while creating project directories or files.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Single file emitted by a [`ProjectTemplate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFile {
    /// Project-relative POSIX path (e.g. `chapters/01-intro.typ`).
    pub path: &'static str,
    /// Initial UTF-8 file contents.
    pub contents: String,
}

/// Dynamically generated file emitted by [`generate_project_files`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicTemplateFile {
    /// Project-relative POSIX path (e.g. `latex/main.tex` or `main.adoc`).
    pub path: String,
    /// Initial UTF-8 file contents.
    pub contents: String,
}

/// Metadata and file generator for an extensible Docs-as-Code project template.
pub trait ProjectTemplate: Send + Sync {
    /// Stable unique identifier (e.g. `"typst"`, `"markdown"`, `"dual"`, `"hybrid"`).
    fn id(&self) -> &'static str;
    /// Short display title used inside template cards.
    fn title(&self) -> &'static str;
    /// Concise subtitle describing the template layout.
    fn subtitle(&self) -> &'static str;
    /// Compact ASCII tree displayed as a live preview before generation.
    fn preview_tree(&self) -> &'static str;
    /// Project-relative entry file opened automatically after creation.
    fn entry_file(&self) -> &'static str;
    /// External engine toolchain IDs required by this template (e.g. `["typst"]`, `["tectonic"]`).
    fn required_engines(&self) -> &'static [&'static str];
    /// Generates all files for the project given its display name.
    fn files(&self, project_name: &str) -> Vec<TemplateFile>;
}

/// Registry holding all available [`ProjectTemplate`] implementations.
#[derive(Default)]
pub struct TemplateRegistry {
    templates: Vec<Box<dyn ProjectTemplate>>,
}

impl TemplateRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            templates: Vec::new(),
        }
    }

    /// Creates a registry populated with Folio's built-in templates (Typst + Pandoc focus).
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut registry = Self::new();
        registry.register(HybridTemplate);
        registry.register(TypstTemplate);
        registry
    }

    /// Registers an additional template implementation.
    pub fn register(&mut self, template: impl ProjectTemplate + 'static) {
        self.templates.push(Box::new(template));
    }

    /// Returns all registered templates in display order.
    #[must_use]
    pub fn all(&self) -> &[Box<dyn ProjectTemplate>] {
        &self.templates
    }

    /// Finds a template by its stable identifier.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&dyn ProjectTemplate> {
        self.templates
            .iter()
            .find(|t| t.id() == id)
            .map(AsRef::as_ref)
    }
}

/// Result returned after successfully scaffolding a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaffoldResult {
    /// Created project root directory.
    pub root: PathBuf,
    /// Project-relative path of the entry document.
    pub entry_file: PathBuf,
}

/// Validates a project folder name for cross-platform safety.
///
/// # Errors
///
/// Returns [`ScaffoldError::InvalidName`] when empty or containing path separators,
/// traversal segments, or control characters.
pub fn validate_project_name(name: &str) -> Result<String, ScaffoldError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ScaffoldError::InvalidName(
            "name cannot be empty".to_owned(),
        ));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(ScaffoldError::InvalidName("reserved name".to_owned()));
    }
    if trimmed.chars().any(|c| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) {
        return Err(ScaffoldError::InvalidName(
            "contains invalid filename characters".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Creates a new project directory under `parent_dir` from `template`.
///
/// # Errors
///
/// Returns [`ScaffoldError`] if the name is invalid, the destination already exists,
/// or filesystem operations fail.
pub fn scaffold_project(
    parent_dir: &Path,
    raw_name: &str,
    template: &dyn ProjectTemplate,
    init_git: bool,
) -> Result<ScaffoldResult, ScaffoldError> {
    let name = validate_project_name(raw_name)?;
    let root = parent_dir.join(&name);
    if root.exists() {
        return Err(ScaffoldError::AlreadyExists(root));
    }

    fs::create_dir_all(&root)?;
    for file in template.files(&name) {
        let dest = root.join(file.path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, file.contents)?;
    }

    if init_git {
        let _ = Command::new("git")
            .arg("init")
            .current_dir(&root)
            .env("LC_ALL", "C")
            .output();
    }

    Ok(ScaffoldResult {
        root,
        entry_file: PathBuf::from(template.entry_file()),
    })
}

/// Creates a new project directory for any engine ID and [`ProjectArchitecture`].
///
/// # Errors
///
/// Returns [`ScaffoldError`] if the name is invalid, the destination already exists,
/// or filesystem operations fail.
pub fn scaffold_project_with_architecture(
    parent_dir: &Path,
    raw_name: &str,
    engine_id: &str,
    engine_name: &str,
    architecture: ProjectArchitecture,
    registry: &TemplateRegistry,
    init_git: bool,
) -> Result<ScaffoldResult, ScaffoldError> {
    let name = validate_project_name(raw_name)?;
    let root = parent_dir.join(&name);
    if root.exists() {
        return Err(ScaffoldError::AlreadyExists(root));
    }

    let (files, entry_file) =
        generate_project_files(engine_id, engine_name, architecture, &name, registry);
    fs::create_dir_all(&root)?;
    for file in files {
        let dest = root.join(&file.path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, file.contents)?;
    }

    if init_git {
        let _ = Command::new("git")
            .arg("init")
            .current_dir(&root)
            .env("LC_ALL", "C")
            .output();
    }

    Ok(ScaffoldResult {
        root,
        entry_file: PathBuf::from(entry_file),
    })
}

/// Creates a new Typst + Pandoc project configured with a [`StylePreset`], [`DocumentLanguage`],
/// and [`ProjectLayout`].
///
/// # Errors
///
/// Returns [`ScaffoldError`] if the name is invalid, target exists, or writing fails.
pub fn scaffold_preset_project(
    parent_dir: &Path,
    raw_name: &str,
    preset: &StylePreset,
    language: DocumentLanguage,
    layout: ProjectLayout,
    init_git: bool,
) -> Result<ScaffoldResult, ScaffoldError> {
    let name = validate_project_name(raw_name)?;
    let root = parent_dir.join(&name);
    if root.exists() {
        return Err(ScaffoldError::AlreadyExists(root));
    }

    let (files, entry_file) = generate_preset_project_files(&name, preset, language, layout);
    fs::create_dir_all(&root)?;
    for file in files {
        let dest = root.join(&file.path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, file.contents)?;
    }

    if init_git {
        let _ = Command::new("git")
            .arg("init")
            .current_dir(&root)
            .env("LC_ALL", "C")
            .output();
    }

    Ok(ScaffoldResult {
        root,
        entry_file: PathBuf::from(entry_file),
    })
}
