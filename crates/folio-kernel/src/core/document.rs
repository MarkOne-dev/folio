use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Stable identifier for a document inside a workspace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocumentId(Arc<str>);

impl DocumentId {
    /// Creates a document identifier from a string-like value.
    #[must_use]
    pub fn new(value: impl Into<Arc<str>>) -> Self {
        Self(value.into())
    }

    /// Creates a document identifier from a workspace-relative path.
    #[must_use]
    pub fn from_path(path: &Path) -> Self {
        Self(Arc::from(path.to_string_lossy()))
    }

    /// Returns the identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Open, extensible identifier for a documentation source format.
///
/// Built-in formats are exposed as associated constants ([`Self::TYPST`],
/// [`Self::MARKDOWN`], [`Self::ASCIIDOC`]), and external engines or plugins
/// can define custom formats via [`Self::from_static`] or [`Self::new`]
/// without modifying `folio-core`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocumentFormat(Cow<'static, str>);

impl DocumentFormat {
    /// Typst source document (`.typ`).
    pub const TYPST: Self = Self::from_static("typst");
    /// LaTeX source document (`.tex`, `.ltx`).
    pub const LATEX: Self = Self::from_static("latex");
    /// Markdown or MDX document (`.md`, `.markdown`, `.mdx`).
    pub const MARKDOWN: Self = Self::from_static("markdown");
    /// `AsciiDoc` document (`.adoc`, `.asciidoc`).
    pub const ASCIIDOC: Self = Self::from_static("asciidoc");
    /// Unrecognized or unsupported format.
    pub const UNKNOWN: Self = Self::from_static("unknown");

    /// Creates a format identifier from a static lowercase string slice.
    #[must_use]
    pub const fn from_static(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }

    /// Creates a format identifier from a string-like value.
    #[must_use]
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self(name.into())
    }

    /// Infers a built-in document format from a file path extension.
    ///
    /// Returns [`Self::UNKNOWN`] when the extension does not match a built-in format.
    #[must_use]
    pub fn from_path(path: &Path) -> Self {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return Self::UNKNOWN;
        };

        if ext.eq_ignore_ascii_case("typ") {
            Self::TYPST
        } else if ext.eq_ignore_ascii_case("tex") || ext.eq_ignore_ascii_case("ltx") {
            Self::LATEX
        } else if ext.eq_ignore_ascii_case("md")
            || ext.eq_ignore_ascii_case("markdown")
            || ext.eq_ignore_ascii_case("mdx")
        {
            Self::MARKDOWN
        } else if ext.eq_ignore_ascii_case("adoc") || ext.eq_ignore_ascii_case("asciidoc") {
            Self::ASCIIDOC
        } else {
            Self::UNKNOWN
        }
    }

    /// Returns `true` when this format equals [`Self::UNKNOWN`].
    #[must_use]
    pub fn is_unknown(&self) -> bool {
        self.as_str() == Self::UNKNOWN.as_str()
    }

    /// Returns the format identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocumentFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Zero-based byte span inside a document's UTF-8 text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    start: usize,
    end: usize,
}

impl SourceSpan {
    /// Creates a new byte span. If `end < start`, `end` is clamped to `start`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        let clamped_end = if end < start { start } else { end };
        Self {
            start,
            end: clamped_end,
        }
    }

    /// Returns the inclusive start byte offset.
    #[must_use]
    pub const fn start(self) -> usize {
        self.start
    }

    /// Returns the exclusive end byte offset.
    #[must_use]
    pub const fn end(self) -> usize {
        self.end
    }

    /// Returns the length of the span in bytes.
    #[must_use]
    pub const fn len(self) -> usize {
        self.end - self.start
    }

    /// Returns `true` if the span covers zero bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Converts the start byte offset into a 1-based line and column position.
    #[must_use]
    pub fn start_position(self, source: &str) -> SourcePosition {
        SourcePosition::from_byte_offset(source, self.start)
    }
}

/// A 1-based line and column position inside a UTF-8 source document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourcePosition {
    line: usize,
    column: usize,
}

impl SourcePosition {
    /// Creates a new 1-based position.
    #[must_use]
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }

    /// Computes a 1-based line and column position from a byte offset.
    ///
    /// Offsets beyond the end of `source` are clamped to the end of the text.
    #[must_use]
    pub fn from_byte_offset(source: &str, offset: usize) -> Self {
        let clamped = offset.min(source.len());
        let mut line = 1_usize;
        let mut column = 1_usize;

        for (idx, ch) in source.char_indices() {
            if idx >= clamped {
                break;
            }
            if ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }

        Self { line, column }
    }

    /// Returns the 1-based line number.
    #[must_use]
    pub const fn line(self) -> usize {
        self.line
    }

    /// Returns the 1-based column number (in Unicode scalar values).
    #[must_use]
    pub const fn column(self) -> usize {
        self.column
    }
}

/// An entry in a document's structural outline (headings, sections, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    level: u8,
    title: String,
    span: SourceSpan,
    children: Vec<Self>,
}

impl OutlineItem {
    /// Creates a new outline item.
    #[must_use]
    pub fn new(level: u8, title: impl Into<String>, span: SourceSpan) -> Self {
        Self {
            level,
            title: title.into(),
            span,
            children: Vec::new(),
        }
    }

    /// Appends a child item to this outline entry.
    #[must_use]
    pub fn with_child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    /// Returns the heading depth level (typically starting at 1).
    #[must_use]
    pub const fn level(&self) -> u8 {
        self.level
    }

    /// Returns the heading text.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Returns the source span corresponding to this entry.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        self.span
    }

    /// Returns nested child outline items.
    #[must_use]
    pub fn children(&self) -> &[Self] {
        &self.children
    }
}

/// An immutable, cheaply cloneable snapshot of a document passed to engines and analyzers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSnapshot {
    id: DocumentId,
    path: PathBuf,
    format: DocumentFormat,
    revision: u64,
    text: Arc<str>,
}

impl DocumentSnapshot {
    /// Creates a new document snapshot.
    #[must_use]
    pub fn new(
        id: DocumentId,
        path: PathBuf,
        format: DocumentFormat,
        revision: u64,
        text: impl Into<Arc<str>>,
    ) -> Self {
        Self {
            id,
            path,
            format,
            revision,
            text: text.into(),
        }
    }

    /// Returns the stable document identifier.
    #[must_use]
    pub const fn id(&self) -> &DocumentId {
        &self.id
    }

    /// Returns the document's filesystem path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the detected document format.
    #[must_use]
    pub const fn format(&self) -> &DocumentFormat {
        &self.format
    }

    /// Returns the monotonically increasing revision number.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the full UTF-8 document text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns a shared handle to the underlying text buffer.
    #[must_use]
    pub fn text_arc(&self) -> Arc<str> {
        Arc::clone(&self.text)
    }
}
