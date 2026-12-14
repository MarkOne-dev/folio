//! Engine-agnostic domain models, diagnostics, and contracts for Folio.
//!
//! Concrete document engines (such as Typst, Markdown, or AsciiDoc), the
//! unified analyzer, the desktop UI, and future CLI tools all communicate
//! through the types and traits defined in this crate.

pub use folio_i18n;
