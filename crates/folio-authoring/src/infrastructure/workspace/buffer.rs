use std::path::{Path, PathBuf};

use folio_kernel::{DocumentFormat, DocumentId, DocumentSnapshot};
use ropey::Rope;

use super::WorkspaceError;

/// An editable in-memory document buffer backed by a [`Rope`].
#[derive(Debug, Clone)]
pub struct DocumentBuffer {
    id: DocumentId,
    path: PathBuf,
    format: DocumentFormat,
    rope: Rope,
    revision: u64,
    dirty: bool,
}

impl DocumentBuffer {
    /// Creates a clean buffer loaded from initial UTF-8 text.
    #[must_use]
    pub fn new(id: DocumentId, path: PathBuf, format: DocumentFormat, text: &str) -> Self {
        Self {
            id,
            path,
            format,
            rope: Rope::from_str(text),
            revision: 1,
            dirty: false,
        }
    }

    /// Returns the stable document identifier.
    #[must_use]
    pub const fn id(&self) -> &DocumentId {
        &self.id
    }

    /// Returns the document path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the detected document format.
    #[must_use]
    pub const fn format(&self) -> &DocumentFormat {
        &self.format
    }

    /// Returns the current monotonically increasing revision number.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns `true` if the buffer has unsaved modifications.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Returns the total length of the buffer in UTF-8 bytes.
    #[must_use]
    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    /// Returns `true` if the buffer contains zero bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rope.len_bytes() == 0
    }

    /// Returns the number of lines in the buffer.
    #[must_use]
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Returns the full buffer contents as an owned `String`.
    #[must_use]
    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Inserts UTF-8 text at the given byte offset.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::InvalidByteRange`] if `byte_offset` is out of bounds
    /// or falls inside a multi-byte UTF-8 character.
    pub fn insert(&mut self, byte_offset: usize, text: &str) -> Result<(), WorkspaceError> {
        self.replace_range(byte_offset, byte_offset, text)
    }

    /// Replaces the byte range `[start_byte..end_byte]` with `replacement`.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::InvalidByteRange`] if the range is inverted, out of bounds,
    /// or does not align with UTF-8 character boundaries.
    pub fn replace_range(
        &mut self,
        start_byte: usize,
        end_byte: usize,
        replacement: &str,
    ) -> Result<(), WorkspaceError> {
        let len = self.rope.len_bytes();
        if start_byte > end_byte || end_byte > len {
            return Err(WorkspaceError::InvalidByteRange {
                start: start_byte,
                end: end_byte,
                len,
            });
        }

        let start_char =
            exact_char_offset(&self.rope, start_byte).ok_or(WorkspaceError::InvalidByteRange {
                start: start_byte,
                end: end_byte,
                len,
            })?;
        let end_char =
            exact_char_offset(&self.rope, end_byte).ok_or(WorkspaceError::InvalidByteRange {
                start: start_byte,
                end: end_byte,
                len,
            })?;

        if start_byte == end_byte && replacement.is_empty() {
            return Ok(());
        }

        self.rope.remove(start_char..end_char);
        if !replacement.is_empty() {
            self.rope.insert(start_char, replacement);
        }
        self.revision += 1;
        self.dirty = true;
        Ok(())
    }

    /// Replaces the entire buffer text, bumping the revision and marking it dirty.
    pub fn set_text(&mut self, text: &str) {
        self.rope = Rope::from_str(text);
        self.revision += 1;
        self.dirty = true;
    }

    /// Marks the buffer as saved (no unsaved modifications).
    pub const fn mark_saved(&mut self) {
        self.dirty = false;
    }

    /// Produces an immutable [`DocumentSnapshot`] for engines and analyzers.
    #[must_use]
    pub fn snapshot(&self) -> DocumentSnapshot {
        DocumentSnapshot::new(
            self.id.clone(),
            self.path.clone(),
            self.format.clone(),
            self.revision,
            self.rope.to_string(),
        )
    }
}

/// Converts a byte offset to a char index only if it lands on a UTF-8 char boundary.
fn exact_char_offset(rope: &Rope, byte_offset: usize) -> Option<usize> {
    let char_idx = rope.try_byte_to_char(byte_offset).ok()?;
    (rope.try_char_to_byte(char_idx).ok()? == byte_offset).then_some(char_idx)
}
