//! Bounded Context: **Settings & Localization** (`folio-settings`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Settings repository port and domain contracts (zero I/O).
//! - [`application`]: Load, save, and reset settings use cases.
//! - [`infrastructure`]: TOML config persistence ([`config`]) and i18n catalogs ([`i18n`]).
//! - [`presentation`]: Request DTOs, syntactic validation, error mapping, and [`SettingsController`].

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;

pub use infrastructure::{config, i18n};
