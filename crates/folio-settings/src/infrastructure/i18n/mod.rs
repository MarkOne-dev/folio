//! Internationalization contracts and lightweight message formatting for Folio.
//!
//! Core and domain crates construct [`LocalizedMessage`] values using semantic
//! dot-separated English keys and named arguments. The presentation boundary
//! (desktop UI or CLI) resolves those messages through a [`MessageCatalog`].

mod catalog;
pub mod locales;

pub use catalog::{InMemoryCatalog, LocaleId, MessageCatalog, MessageEntry, Translator};
pub use folio_kernel::i18n::{LocalizedMessage, MessageArg, MessageArgs, MessageKey};
