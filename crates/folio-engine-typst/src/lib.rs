//! Embedded Typst document engine implementing `folio-core`'s [`DocumentEngine`] contract.

mod bundle;
mod engine;
mod world;

pub use bundle::{
    BundleInputFile, BundleItem, CompiledPdfBundle, CompiledPdfDocument, MarginPreset,
    PageOrientation, PaperSize, PdfBundleConfig, compile_bundle_document, compile_bundle_items,
    compile_bundle_preview, compose_bundle_typst, export_bundle_items_pdf, export_bundle_pdf,
    markdown_to_typst,
};
pub use engine::{TYPST_ENGINE_ID, TypstEngine};
pub use folio_core;
pub use world::{FolioTypstWorld, available_font_families};
