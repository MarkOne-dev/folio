//! Authoring bounded context UI components, state, and views.

pub(crate) mod file_tree;
pub(crate) mod markdown_plugins;
pub(crate) mod new_project_modal;
pub(crate) mod pane_tree;
pub(crate) mod pdf_studio;
pub(crate) mod preview;
pub(crate) mod project_search;
pub(crate) mod state;
pub(crate) mod views;

pub(crate) use state::{DragTabPreview, DraggedTab, PaneEditor};
