//! Workspace discovery, in-memory rope buffers, and filesystem watching for Folio.

mod buffer;
mod error;
mod scaffold;
mod watcher;
mod workspace;

pub use buffer::DocumentBuffer;
pub use error::WorkspaceError;
pub use folio_core;
pub use scaffold::{
    DualTemplate, HybridTemplate, MarkdownTemplate, ProjectTemplate, ScaffoldError, ScaffoldResult,
    TemplateFile, TemplateRegistry, TypstTemplate, scaffold_project, validate_project_name,
};
pub use watcher::{WorkspaceEvent, WorkspaceWatcher};
pub use workspace::{DocumentEntry, Workspace, is_image_asset_path};
