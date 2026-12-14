//! Embedded Typst document engine implementing `folio-core`'s [`DocumentEngine`] contract.

mod engine;
mod world;

pub use engine::{TYPST_ENGINE_ID, TypstEngine};
pub use folio_core;
pub use world::FolioTypstWorld;
