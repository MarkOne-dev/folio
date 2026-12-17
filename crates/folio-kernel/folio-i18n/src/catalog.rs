use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use crate::{LocalizedMessage, MessageArgs, MessageKey};

/// A BCP 47-style locale identifier (for example `en`, `es`, or `en-US`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocaleId(Cow<'static, str>);

impl LocaleId {
    /// Creates a locale identifier from a static string slice.
    #[must_use]
    pub const fn from_static(tag: &'static str) -> Self {
        Self(Cow::Borrowed(tag))
    }

    /// Creates a locale identifier from a string-like value.
    #[must_use]
    pub fn new(tag: impl Into<Cow<'static, str>>) -> Self {
        Self(tag.into())
    }

    /// Returns the raw locale tag.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the base language subtag (for example `es` from `es-PE`).
    #[must_use]
    pub fn language(&self) -> &str {
        self.0.split(['-', '_']).next().unwrap_or(&self.0)
    }
}

impl fmt::Display for LocaleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A catalog entry holding either a single template or singular/plural forms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageEntry {
    /// A single message template.
    Single(Cow<'static, str>),
    /// Singular (`count == 1`) and plural templates.
    Plural {
        /// Template used when `count == 1`.
        one: Cow<'static, str>,
        /// Template used for all other counts.
        other: Cow<'static, str>,
    },
}

impl MessageEntry {
    /// Resolves the appropriate template for an optional plural count.
    #[must_use]
    pub fn select(&self, count: Option<i64>) -> &str {
        match self {
            Self::Single(template) => template,
            Self::Plural { one, other } => {
                if count == Some(1) {
                    one
                } else {
                    other
                }
            }
        }
    }
}

/// Abstraction over a locale-specific message catalog.
///
/// Implement this trait to plug in external formats (such as Fluent or TOML)
/// without changing domain or UI call sites.
pub trait MessageCatalog: Send + Sync {
    /// Returns the locale served by this catalog.
    fn locale(&self) -> &LocaleId;

    /// Looks up a raw template for the given semantic key and optional plural count.
    fn lookup(&self, key: &str, plural_count: Option<i64>) -> Option<&str>;
}

/// An in-memory [`MessageCatalog`] backed by a map of semantic keys to templates.
#[derive(Debug, Clone)]
pub struct InMemoryCatalog {
    locale: LocaleId,
    entries: BTreeMap<MessageKey, MessageEntry>,
}

impl InMemoryCatalog {
    /// Creates an empty catalog for the given locale.
    #[must_use]
    pub fn new(locale: LocaleId) -> Self {
        Self {
            locale,
            entries: BTreeMap::new(),
        }
    }

    /// Inserts a single-form message template.
    #[must_use]
    pub fn with_message(
        mut self,
        key: impl Into<MessageKey>,
        template: impl Into<Cow<'static, str>>,
    ) -> Self {
        self.entries
            .insert(key.into(), MessageEntry::Single(template.into()));
        self
    }

    /// Inserts a singular/plural message template pair.
    #[must_use]
    pub fn with_plural(
        mut self,
        key: impl Into<MessageKey>,
        one: impl Into<Cow<'static, str>>,
        other: impl Into<Cow<'static, str>>,
    ) -> Self {
        self.entries.insert(
            key.into(),
            MessageEntry::Plural {
                one: one.into(),
                other: other.into(),
            },
        );
        self
    }
}

impl MessageCatalog for InMemoryCatalog {
    fn locale(&self) -> &LocaleId {
        &self.locale
    }

    fn lookup(&self, key: &str, plural_count: Option<i64>) -> Option<&str> {
        self.entries
            .get(key)
            .map(|entry| entry.select(plural_count))
    }
}

/// Resolves [`LocalizedMessage`] values against an active catalog with fallback support.
pub struct Translator<'a> {
    active: &'a dyn MessageCatalog,
    fallback: Option<&'a dyn MessageCatalog>,
}

impl<'a> Translator<'a> {
    /// Creates a translator with an active catalog and optional fallback catalog.
    #[must_use]
    pub const fn new(
        active: &'a dyn MessageCatalog,
        fallback: Option<&'a dyn MessageCatalog>,
    ) -> Self {
        Self { active, fallback }
    }

    /// Returns the locale identifier of the active catalog.
    #[must_use]
    pub fn active_locale(&self) -> &LocaleId {
        self.active.locale()
    }

    /// Formats a [`LocalizedMessage`] using the active catalog, falling back to the
    /// fallback catalog and finally to the raw semantic key if no template exists.
    #[must_use]
    pub fn format(&self, message: &LocalizedMessage) -> String {
        let key = message.key().as_str();
        let count = message.plural_count();

        let template = self
            .active
            .lookup(key, count)
            .or_else(|| self.fallback.and_then(|fb| fb.lookup(key, count)));

        match template {
            Some(tpl) => interpolate(tpl, message.args()),
            None => key.to_owned(),
        }
    }
}

/// Replaces `{name}` placeholders with matching values from `args`.
///
/// Unknown placeholders are preserved verbatim so missing arguments stay visible.
fn interpolate(template: &str, args: &MessageArgs) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];

        if let Some(close) = after_open.find('}') {
            let placeholder = &after_open[..close];
            if let Some(value) = args.get(placeholder) {
                let _ = write!(&mut output, "{value}");
            } else {
                output.push('{');
                output.push_str(placeholder);
                output.push('}');
            }
            rest = &after_open[close + 1..];
        } else {
            output.push('{');
            rest = after_open;
        }
    }

    output.push_str(rest);
    output
}
