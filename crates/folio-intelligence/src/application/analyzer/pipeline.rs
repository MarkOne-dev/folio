use std::cmp::Ordering;

use folio_kernel::{Analyzer, Diagnostic, DiagnosticRule, DocumentSnapshot, WorkspaceFileResolver};

/// Combines engine diagnostics with registered cross-document [`DiagnosticRule`]s.
pub struct FolioAnalyzer {
    rules: Vec<Box<dyn DiagnosticRule>>,
}

impl Default for FolioAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl FolioAnalyzer {
    /// Creates an empty analyzer with no rules registered.
    #[must_use]
    pub const fn new() -> Self {
        Self { rules: Vec::new() }
    }

    /// Registers a diagnostic rule and returns `self` for chaining.
    #[must_use]
    pub fn with_rule(mut self, rule: impl DiagnosticRule + 'static) -> Self {
        self.rules.push(Box::new(rule));
        self
    }

    /// Returns the number of registered rules.
    #[must_use]
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }
}

impl Analyzer for FolioAnalyzer {
    fn analyze(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
        engine_diagnostics: &[Diagnostic],
    ) -> Vec<Diagnostic> {
        let mut combined = engine_diagnostics.to_vec();

        for rule in &self.rules {
            if rule.applies_to(document.format()) {
                combined.extend(rule.check(document, resolver));
            }
        }

        combined.sort_by(compare_diagnostics);
        combined
    }
}

/// Orders diagnostics by highest severity first, then start offset, then code.
fn compare_diagnostics(a: &Diagnostic, b: &Diagnostic) -> Ordering {
    b.severity()
        .cmp(&a.severity())
        .then_with(|| a.span().start().cmp(&b.span().start()))
        .then_with(|| a.code().cmp(b.code()))
}
