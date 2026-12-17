use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

/// A semantic, dot-separated English localization key (for example `editor.save_failed`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageKey(Cow<'static, str>);

impl MessageKey {
    /// Creates a new key from a static string slice without allocating.
    #[must_use]
    pub const fn from_static(key: &'static str) -> Self {
        Self(Cow::Borrowed(key))
    }

    /// Creates a new key from a string-like value.
    #[must_use]
    pub fn new(key: impl Into<Cow<'static, str>>) -> Self {
        Self(key.into())
    }

    /// Returns the key as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MessageKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::borrow::Borrow<str> for MessageKey {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl From<&'static str> for MessageKey {
    fn from(value: &'static str) -> Self {
        Self::from_static(value)
    }
}

impl From<String> for MessageKey {
    fn from(value: String) -> Self {
        Self(Cow::Owned(value))
    }
}

/// A typed argument substituted into a localized message template.
#[derive(Debug, Clone, PartialEq)]
pub enum MessageArg {
    /// A plain text argument.
    Text(Cow<'static, str>),
    /// An integer argument (also usable for plural selection).
    Integer(i64),
    /// A floating-point argument.
    Float(f64),
}

impl fmt::Display for MessageArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(value) => f.write_str(value),
            Self::Integer(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value}"),
        }
    }
}

impl From<&'static str> for MessageArg {
    fn from(value: &'static str) -> Self {
        Self::Text(Cow::Borrowed(value))
    }
}

impl From<String> for MessageArg {
    fn from(value: String) -> Self {
        Self::Text(Cow::Owned(value))
    }
}

impl From<i64> for MessageArg {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<usize> for MessageArg {
    fn from(value: usize) -> Self {
        Self::Integer(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<f64> for MessageArg {
    fn from(value: f64) -> Self {
        Self::Float(value)
    }
}

/// Named arguments passed alongside a [`MessageKey`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MessageArgs {
    values: BTreeMap<Cow<'static, str>, MessageArg>,
}

impl MessageArgs {
    /// Creates an empty argument map.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }

    /// Inserts or replaces a named argument and returns `self` for chaining.
    #[must_use]
    pub fn with(
        mut self,
        name: impl Into<Cow<'static, str>>,
        value: impl Into<MessageArg>,
    ) -> Self {
        self.values.insert(name.into(), value.into());
        self
    }

    /// Looks up a named argument by key.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&MessageArg> {
        self.values.get(name)
    }

    /// Returns an iterator over all named arguments.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &MessageArg)> {
        self.values.iter().map(|(k, v)| (k.as_ref(), v))
    }

    /// Returns `true` if no arguments are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// A deferred, locale-independent message carrying a semantic key and named arguments.
///
/// Domain crates emit this type instead of formatting English or translated prose directly.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalizedMessage {
    key: MessageKey,
    args: MessageArgs,
    plural_count: Option<i64>,
}

impl LocalizedMessage {
    /// Creates a localized message without arguments.
    #[must_use]
    pub fn new(key: impl Into<MessageKey>) -> Self {
        Self {
            key: key.into(),
            args: MessageArgs::new(),
            plural_count: None,
        }
    }

    /// Attaches a named placeholder argument.
    #[must_use]
    pub fn with_arg(
        mut self,
        name: impl Into<Cow<'static, str>>,
        value: impl Into<MessageArg>,
    ) -> Self {
        self.args = self.args.with(name, value);
        self
    }

    /// Marks the count used to select plural forms during catalog resolution.
    #[must_use]
    pub const fn with_plural_count(mut self, count: i64) -> Self {
        self.plural_count = Some(count);
        self
    }

    /// Returns the semantic message key.
    #[must_use]
    pub const fn key(&self) -> &MessageKey {
        &self.key
    }

    /// Returns the named arguments attached to this message.
    #[must_use]
    pub const fn args(&self) -> &MessageArgs {
        &self.args
    }

    /// Returns the plural count, if set.
    #[must_use]
    pub const fn plural_count(&self) -> Option<i64> {
        self.plural_count
    }
}
