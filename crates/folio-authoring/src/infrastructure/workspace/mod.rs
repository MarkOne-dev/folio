//! Workspace discovery, in-memory rope buffers, and filesystem watching for Folio.

mod buffer;
mod error;
mod scaffold;
mod store;
mod watcher;

pub use buffer::DocumentBuffer;
pub use error::WorkspaceError;
pub use folio_kernel;
pub use scaffold::{
    DocumentLanguage, DualTemplate, DynamicTemplateFile, HybridTemplate, MarkdownTemplate,
    ProjectArchitecture, ProjectLayout, ProjectTemplate, ScaffoldError, ScaffoldResult,
    StylePreset, TemplateFile, TemplateRegistry, TypstTemplate, discover_style_packs,
    folio_styles_dir, generate_preset_project_files, generate_project_files,
    scaffold_preset_project, scaffold_project, scaffold_project_with_architecture,
    validate_project_name,
};
pub use store::{DocumentEntry, Workspace, is_image_asset_path};
pub use watcher::{WorkspaceEvent, WorkspaceWatcher};
