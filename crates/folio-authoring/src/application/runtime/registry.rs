use std::path::Path;
use std::sync::Arc;

use folio_kernel::{DocumentEngine, DocumentFormat};

/// Thread-safe registry of document engines dispatched by [`DocumentFormat`] or path extension.
#[derive(Default, Clone)]
pub struct EngineRegistry {
    engines: Vec<Arc<dyn DocumentEngine>>,
}

impl EngineRegistry {
    /// Creates an empty engine registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            engines: Vec::new(),
        }
    }

    /// Registers a document engine and returns `self` for chaining.
    #[must_use]
    pub fn with_engine(mut self, engine: impl DocumentEngine + 'static) -> Self {
        self.engines.push(Arc::new(engine));
        self
    }

    /// Returns the first registered engine capable of handling `format`.
    #[must_use]
    pub fn find_for_format(&self, format: &DocumentFormat) -> Option<Arc<dyn DocumentEngine>> {
        self.engines
            .iter()
            .find(|engine| engine.supports(format))
            .cloned()
    }

    /// Returns the first registered engine recognizing the extension of `path`.
    #[must_use]
    pub fn find_for_path(&self, path: &Path) -> Option<Arc<dyn DocumentEngine>> {
        self.engines
            .iter()
            .find(|engine| engine.supports_path(path))
            .cloned()
    }

    /// Returns the number of registered engines.
    #[must_use]
    pub fn len(&self) -> usize {
        self.engines.len()
    }

    /// Returns `true` if no engines are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.engines.is_empty()
    }
}
