//! Embedded Typst document engine implementing `folio-core`'s [`DocumentEngine`] contract.

mod bundle;
mod cli_engine;
mod engine;
mod style;
mod world;

pub use bundle::{
    BundleInputFile, BundleItem, CalloutStyle, CompiledPdfBundle, CompiledPdfDocument,
    HeadingStyle, MarginPreset, PageOrientation, PaperSize, PdfBundleConfig,
    compile_bundle_document, compile_bundle_items, compile_bundle_preview, compose_bundle_typst,
    export_bundle_items_pdf, export_bundle_pdf, markdown_to_typst,
};
pub use cli_engine::{TypstCliEngine, missing_engine_error};
pub use engine::{TYPST_ENGINE_ID, TypstEngine};
pub use folio_kernel;
pub use style::{
    ParsedEntryTyp, StyleCapabilities, discover_entry_typ, discover_style_template,
    enable_folio_theme_in_style_typ, inspect_style_typ, parse_entry_typ, parse_style_typ,
    update_entry_typ, update_style_typ,
};
pub use world::{FolioTypstWorld, available_font_families};
