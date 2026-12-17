use std::collections::BTreeMap;

use folio_kernel::{Diagnostic, DocumentId, Severity};

#[derive(Debug, Clone)]
struct CachedDiagnostics {
    revision: u64,
    items: Vec<Diagnostic>,
}

/// Stores the latest diagnostics per document and skips stale revision updates.
#[derive(Debug, Default)]
pub struct DiagnosticStore {
    by_document: BTreeMap<DocumentId, CachedDiagnostics>,
}

impl DiagnosticStore {
    /// Creates an empty diagnostic store.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            by_document: BTreeMap::new(),
        }
    }

    /// Stores diagnostics for `document_id` if `revision` is greater than or equal to
    /// any previously stored revision for that document.
    ///
    /// Returns `true` if the entry was updated, or `false` if the result was stale.
    pub fn update(
        &mut self,
        document_id: DocumentId,
        revision: u64,
        items: Vec<Diagnostic>,
    ) -> bool {
        if let Some(existing) = self.by_document.get(&document_id)
            && revision < existing.revision
        {
            return false;
        }

        self.by_document
            .insert(document_id, CachedDiagnostics { revision, items });
        true
    }

    /// Returns the stored diagnostics for a document, if any.
    #[must_use]
    pub fn get(&self, document_id: &DocumentId) -> Option<&[Diagnostic]> {
        self.by_document
            .get(document_id)
            .map(|entry| entry.items.as_slice())
    }

    /// Returns the revision associated with the cached diagnostics for a document.
    #[must_use]
    pub fn revision(&self, document_id: &DocumentId) -> Option<u64> {
        self.by_document
            .get(document_id)
            .map(|entry| entry.revision)
    }

    /// Removes all diagnostics for a document (for example when deleted or closed).
    pub fn remove(&mut self, document_id: &DocumentId) -> Option<Vec<Diagnostic>> {
        self.by_document
            .remove(document_id)
            .map(|entry| entry.items)
    }

    /// Counts diagnostics across all documents matching at least `min_severity`.
    #[must_use]
    pub fn count_at_least(&self, min_severity: Severity) -> usize {
        self.by_document
            .values()
            .flat_map(|entry| entry.items.iter())
            .filter(|diag| diag.severity() >= min_severity)
            .count()
    }
}
