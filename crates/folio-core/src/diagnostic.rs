use std::borrow::Cow;
use std::fmt;

use folio_settings::i18n::LocalizedMessage;

use crate::{DocumentId, SourceSpan};

/// Severity level for a diagnostic reported by an engine or analyzer rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Non-blocking subtle suggestion.
    Hint,
    /// Informational message.
    Info,
    /// Potential issue that does not stop compilation.
    Warning,
    /// Fatal syntax, semantic, or validation error.
    Error,
}

/// Origin of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticSource {
    /// Produced directly by a document engine (for example Typst).
    Engine,
    /// Produced by Folio's cross-document analyzer rules.
    Analyzer,
    /// Produced by an external Language Server Protocol implementation.
    ExternalLsp,
}

/// Stable identifier for a diagnostic rule or compiler error class.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiagnosticCode(Cow<'static, str>);

impl DiagnosticCode {
    /// Creates a diagnostic code from a static string slice.
    #[must_use]
    pub const fn from_static(code: &'static str) -> Self {
        Self(Cow::Borrowed(code))
    }

    /// Creates a diagnostic code from a string-like value.
    #[must_use]
    pub fn new(code: impl Into<Cow<'static, str>>) -> Self {
        Self(code.into())
    }

    /// Returns the code as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A normalized, engine-agnostic diagnostic attached to a document span.
///
/// User-visible text is stored as a [`LocalizedMessage`] so presentation layers
/// can render it in the active locale without hardcoding strings in the backend.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    document_id: DocumentId,
    span: SourceSpan,
    severity: Severity,
    source: DiagnosticSource,
    code: DiagnosticCode,
    message: LocalizedMessage,
    hint: Option<LocalizedMessage>,
}

impl Diagnostic {
    /// Creates a new diagnostic.
    #[must_use]
    pub const fn new(
        document_id: DocumentId,
        span: SourceSpan,
        severity: Severity,
        source: DiagnosticSource,
        code: DiagnosticCode,
        message: LocalizedMessage,
    ) -> Self {
        Self {
            document_id,
            span,
            severity,
            source,
            code,
            message,
            hint: None,
        }
    }

    /// Attaches an optional localized hint to help the user resolve the issue.
    #[must_use]
    pub fn with_hint(mut self, hint: LocalizedMessage) -> Self {
        self.hint = Some(hint);
        self
    }

    /// Returns the document this diagnostic belongs to.
    #[must_use]
    pub const fn document_id(&self) -> &DocumentId {
        &self.document_id
    }

    /// Returns the byte span in the document.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        self.span
    }

    /// Returns the severity level.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// Returns the source subsystem that emitted this diagnostic.
    #[must_use]
    pub const fn source(&self) -> DiagnosticSource {
        self.source
    }

    /// Returns the stable rule or error code.
    #[must_use]
    pub const fn code(&self) -> &DiagnosticCode {
        &self.code
    }

    /// Returns the deferred localized message for display.
    #[must_use]
    pub const fn message(&self) -> &LocalizedMessage {
        &self.message
    }

    /// Returns the optional localized hint.
    #[must_use]
    pub const fn hint(&self) -> Option<&LocalizedMessage> {
        self.hint.as_ref()
    }
}
