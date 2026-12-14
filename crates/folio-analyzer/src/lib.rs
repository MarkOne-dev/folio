//! Unified diagnostics pipeline and cross-document Docs-as-Code rules for Folio.

mod pipeline;
pub mod rules;
mod store;

pub use folio_core;
pub use pipeline::FolioAnalyzer;
pub use rules::{BrokenLinkRule, CODE_BROKEN_LINK, CODE_MISSING_ASSET, MissingAssetRule};
pub use store::DiagnosticStore;

/// Creates a [`FolioAnalyzer`] preconfigured with the standard built-in rules.
#[must_use]
pub fn default_analyzer() -> FolioAnalyzer {
    FolioAnalyzer::new()
        .with_rule(BrokenLinkRule)
        .with_rule(MissingAssetRule)
}
