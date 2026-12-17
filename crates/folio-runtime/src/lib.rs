//! Asynchronous orchestration layer connecting workspace, analyzer, and document engines.

mod orchestrator;
mod registry;

pub use folio_core;
pub use folio_intelligence::analyzer;
pub use folio_workspace;
pub use orchestrator::{
    FolioRuntimeHandle, RuntimeCommand, RuntimeError, RuntimeEvent, SnapshotResolver, spawn_runtime,
};
pub use registry::EngineRegistry;
