//! Integration tests for `TypstCliEngine` (external CLI engine, no embedded fallback).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use folio_authoring::typst::TypstCliEngine;
use folio_kernel::{
    CoreError, DocumentEngine, DocumentFormat, DocumentId, DocumentSnapshot, ExportFormat,
    WorkspaceFileResolver,
};

struct InMemoryFiles {
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl InMemoryFiles {
    fn new(entries: &[(&str, &str)]) -> Self {
        Self {
            files: entries
                .iter()
                .map(|(k, v)| (PathBuf::from(k), v.as_bytes().to_vec()))
                .collect(),
        }
    }
}

impl WorkspaceFileResolver for InMemoryFiles {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, CoreError> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| CoreError::DocumentNotFound(DocumentId::from_path(path)))
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }
}

#[test]
fn cli_engine_should_reject_non_typst_documents() {
    let engine = TypstCliEngine::new(PathBuf::from("/nonexistent/typst"));
    let resolver = InMemoryFiles::new(&[]);
    let doc = DocumentSnapshot::new(
        DocumentId::new("readme.md"),
        PathBuf::from("readme.md"),
        DocumentFormat::MARKDOWN,
        1,
        "# Markdown",
    );

    let result = engine.compile(&doc, &resolver);
    assert!(matches!(
        result,
        Err(CoreError::UnsupportedFormat(fmt)) if fmt == DocumentFormat::MARKDOWN
    ));
}

#[test]
fn cli_engine_should_error_without_fallback_when_binary_is_missing() {
    let bin = Arc::new(RwLock::new(None));
    let root = Arc::new(RwLock::new(None));
    let engine = TypstCliEngine::from_shared(bin, root);
    let resolver = InMemoryFiles::new(&[]);
    let doc = DocumentSnapshot::new(
        DocumentId::new("main.typ"),
        PathBuf::from("main.typ"),
        DocumentFormat::TYPST,
        1,
        "= Hello Folio",
    );

    let compile_res = engine.compile(&doc, &resolver);
    assert!(matches!(
        compile_res,
        Err(CoreError::EngineFailure { ref engine, .. }) if engine == "typst"
    ));

    let export_res = engine.export(&doc, &resolver, ExportFormat::Pdf);
    assert!(matches!(
        export_res,
        Err(CoreError::EngineFailure { ref engine, .. }) if engine == "typst"
    ));
}
