//! End-to-end integration tests for `folio-runtime` with `TypstCliEngine` and `FolioAnalyzer`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use folio_authoring::runtime::{
    EngineRegistry, RuntimeCommand, RuntimeEvent, SnapshotResolver, spawn_runtime,
};
use folio_authoring::typst::TypstCliEngine;
use folio_intelligence::analyzer::default_analyzer;
use folio_kernel::{DocumentFormat, DocumentId, DocumentSnapshot};

#[tokio::test]
async fn runtime_should_report_missing_engine_without_fallback_when_binary_absent() {
    let engines = EngineRegistry::new().with_engine(TypstCliEngine::from_shared(
        Arc::new(RwLock::new(None)),
        Arc::new(RwLock::new(None)),
    ));
    let analyzer = Arc::new(default_analyzer());
    let (handle, mut events) = spawn_runtime(engines, analyzer, 16);

    let resolver = Arc::new(SnapshotResolver::new(BTreeMap::new()));
    let doc = DocumentSnapshot::new(
        DocumentId::new("main.typ"),
        PathBuf::from("main.typ"),
        DocumentFormat::TYPST,
        1,
        "= Folio Runtime\n\n#image(\"missing.png\")",
    );

    let sent = handle
        .send(RuntimeCommand::Compile {
            document: doc,
            resolver,
        })
        .await;
    assert!(sent.is_ok());

    let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .ok()
        .flatten();

    assert!(matches!(
        event,
        Some(RuntimeEvent::CompileFailed { .. })
    ));

    handle.shutdown();
}

#[tokio::test]
async fn runtime_should_report_unsupported_format_without_registered_engine() {
    let engines = EngineRegistry::new();
    let analyzer = Arc::new(default_analyzer());
    let (handle, mut events) = spawn_runtime(engines, analyzer, 8);

    let resolver = Arc::new(SnapshotResolver::new(BTreeMap::new()));
    let doc = DocumentSnapshot::new(
        DocumentId::new("notes.adoc"),
        PathBuf::from("notes.adoc"),
        DocumentFormat::ASCIIDOC,
        1,
        "= Notes",
    );

    let sent = handle
        .send(RuntimeCommand::Compile {
            document: doc,
            resolver,
        })
        .await;
    assert!(sent.is_ok());

    let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .ok()
        .flatten();

    assert!(matches!(
        event,
        Some(RuntimeEvent::UnsupportedFormat { revision: 1, .. })
    ));

    handle.shutdown();
}

#[tokio::test]
async fn runtime_should_emit_document_closed_event() {
    let engines = EngineRegistry::new();
    let analyzer = Arc::new(default_analyzer());
    let (handle, mut events) = spawn_runtime(engines, analyzer, 8);

    let doc_id = DocumentId::new("chapter.typ");
    let sent = handle
        .send(RuntimeCommand::CloseDocument {
            document_id: doc_id.clone(),
        })
        .await;
    assert!(sent.is_ok());

    let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .ok()
        .flatten();

    assert!(matches!(
        event,
        Some(RuntimeEvent::DocumentClosed { document_id }) if document_id == doc_id
    ));

    handle.shutdown();
}
