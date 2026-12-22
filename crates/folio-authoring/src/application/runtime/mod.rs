//! Asynchronous orchestration layer connecting workspace, analyzer, and document engines.

mod orchestrator;
mod registry;

pub use crate::workspace;
pub use folio_intelligence::analyzer;
pub use folio_kernel;
pub use orchestrator::{
    FolioRuntimeHandle, RuntimeCommand, RuntimeError, RuntimeEvent, SnapshotResolver, spawn_runtime,
};
pub use registry::EngineRegistry;
