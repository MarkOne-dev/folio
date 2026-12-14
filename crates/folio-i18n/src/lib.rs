//! Internationalization contracts and lightweight message formatting for Folio.
//!
//! Core and domain crates construct [`LocalizedMessage`] values using semantic
//! dot-separated English keys and named arguments. The presentation boundary
//! (desktop UI or CLI) resolves those messages through a [`MessageCatalog`].

mod catalog;
pub mod locales;
mod message;

pub use catalog::{InMemoryCatalog, LocaleId, MessageCatalog, MessageEntry, Translator};
pub use message::{LocalizedMessage, MessageArg, MessageArgs, MessageKey};
