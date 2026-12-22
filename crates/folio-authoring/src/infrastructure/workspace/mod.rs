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
    DualTemplate, DynamicTemplateFile, HybridTemplate, MarkdownTemplate, ProjectArchitecture,
    ProjectTemplate, ScaffoldError, ScaffoldResult, TemplateFile, TemplateRegistry,
    TypstTemplate, generate_project_files, scaffold_project, scaffold_project_with_architecture,
    validate_project_name,
};
pub use store::{DocumentEntry, Workspace, is_image_asset_path};
pub use watcher::{WorkspaceEvent, WorkspaceWatcher};
