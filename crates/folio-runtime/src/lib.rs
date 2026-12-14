//! Asynchronous orchestration layer connecting workspace, analyzer, and document engines.

mod registry;

pub use folio_analyzer;
pub use folio_core;
pub use folio_workspace;
pub use registry::EngineRegistry;
