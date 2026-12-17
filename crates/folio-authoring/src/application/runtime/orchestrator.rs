use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use folio_intelligence::analyzer::DiagnosticStore;
use folio_kernel::{
    Analyzer, CompiledDocument, CoreError, Diagnostic, DocumentId, DocumentSnapshot,
    WorkspaceFileResolver,
};
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::EngineRegistry;

/// Errors returned when communicating with a running [`FolioRuntime`].
#[derive(Debug, Error)]
pub enum RuntimeError {
    /// The background runtime loop has already shut down.
    #[error("runtime channel is closed")]
    ChannelClosed,
}

/// Snapshot-backed file resolver safe to move into `spawn_blocking` tasks.
#[derive(Debug, Clone, Default)]
pub struct SnapshotResolver {
    files: Arc<BTreeMap<PathBuf, Vec<u8>>>,
}

impl SnapshotResolver {
    /// Creates a resolver from an immutable map of workspace-relative paths to bytes.
    #[must_use]
    pub fn new(files: BTreeMap<PathBuf, Vec<u8>>) -> Self {
        Self {
            files: Arc::new(files),
        }
    }
}

impl WorkspaceFileResolver for SnapshotResolver {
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

/// Commands accepted by the [`FolioRuntime`] background actor.
pub enum RuntimeCommand {
    /// Compile and analyze a document snapshot using the matching registered engine.
    Compile {
        /// Immutable snapshot of the document to compile.
        document: DocumentSnapshot,
        /// Immutable file resolver snapshot for dependencies/assets.
        resolver: Arc<dyn WorkspaceFileResolver>,
    },
    /// Remove cached diagnostics for a closed or deleted document.
    CloseDocument {
        /// Identifier of the document being closed.
        document_id: DocumentId,
    },
}

/// Events emitted by [`FolioRuntime`] back to the UI or CLI consumer.
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    /// Compilation and analysis completed for a document revision.
    DocumentCompiled {
        /// Identifier of the compiled document.
        document_id: DocumentId,
        /// Revision that produced these outputs.
        revision: u64,
        /// Rendered preview output (pages, outline, engine diagnostics).
        compiled: CompiledDocument,
        /// Merged and sorted diagnostics from engine + analyzer rules.
        diagnostics: Vec<Diagnostic>,
    },
    /// No registered engine supports the requested document format.
    UnsupportedFormat {
        /// Identifier of the document.
        document_id: DocumentId,
        /// Revision that could not be compiled.
        revision: u64,
    },
    /// Compilation failed with a fatal error.
    CompileFailed {
        /// Identifier of the document.
        document_id: DocumentId,
        /// Revision that failed.
        revision: u64,
        /// Structured error detail.
        error: String,
    },
    /// Diagnostics were cleared for a closed document.
    DocumentClosed {
        /// Identifier of the closed document.
        document_id: DocumentId,
    },
}

/// Handle used by UI or CLI callers to communicate with the background runtime actor.
#[derive(Clone)]
pub struct FolioRuntimeHandle {
    commands: mpsc::Sender<RuntimeCommand>,
    cancel: CancellationToken,
}

impl FolioRuntimeHandle {
    /// Submits a command to the background runtime actor.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::ChannelClosed`] if the actor has stopped.
    pub async fn send(&self, command: RuntimeCommand) -> Result<(), RuntimeError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| RuntimeError::ChannelClosed)
    }

    /// Submits a command without awaiting, returning an error if the channel is full or closed.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::ChannelClosed`] if the background runtime has stopped or is full.
    pub fn try_send(&self, command: RuntimeCommand) -> Result<(), RuntimeError> {
        self.commands
            .try_send(command)
            .map_err(|_| RuntimeError::ChannelClosed)
    }

    /// Requests graceful shutdown of the background runtime actor.
    pub fn shutdown(&self) {
        self.cancel.cancel();
    }
}

/// Result produced inside `spawn_blocking` before being merged by the actor loop.
struct JobOutcome {
    document_id: DocumentId,
    revision: u64,
    result: Result<(CompiledDocument, Vec<Diagnostic>), CoreError>,
}

/// Spawns the asynchronous runtime actor on the current Tokio runtime.
///
/// Returns a cloneable [`FolioRuntimeHandle`] for sending commands and an event
/// receiver that the UI thread (for example GPUI) can drain without blocking rendering.
#[must_use]
pub fn spawn_runtime(
    engines: EngineRegistry,
    analyzer: Arc<dyn Analyzer>,
    channel_capacity: usize,
) -> (FolioRuntimeHandle, mpsc::Receiver<RuntimeEvent>) {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<RuntimeCommand>(channel_capacity);
    let (event_tx, event_rx) = mpsc::channel::<RuntimeEvent>(channel_capacity);
    let (outcome_tx, mut outcome_rx) = mpsc::channel::<JobOutcome>(channel_capacity);
    let cancel = CancellationToken::new();
    let loop_cancel = cancel.clone();

    tokio::spawn(async move {
        let mut store = DiagnosticStore::new();

        loop {
            tokio::select! {
                () = loop_cancel.cancelled() => break,
                maybe_cmd = cmd_rx.recv() => {
                    let Some(cmd) = maybe_cmd else {
                        break;
                    };
                    handle_command(
                        cmd,
                        &engines,
                        &analyzer,
                        &mut store,
                        &outcome_tx,
                        &event_tx,
                    )
                    .await;
                }
                maybe_outcome = outcome_rx.recv() => {
                    if let Some(outcome) = maybe_outcome {
                        handle_outcome(outcome, &mut store, &event_tx).await;
                    }
                }
            }
        }
    });

    (
        FolioRuntimeHandle {
            commands: cmd_tx,
            cancel,
        },
        event_rx,
    )
}

async fn handle_command(
    command: RuntimeCommand,
    engines: &EngineRegistry,
    analyzer: &Arc<dyn Analyzer>,
    store: &mut DiagnosticStore,
    outcome_tx: &mpsc::Sender<JobOutcome>,
    event_tx: &mpsc::Sender<RuntimeEvent>,
) {
    match command {
        RuntimeCommand::Compile { document, resolver } => {
            let doc_id = document.id().clone();
            let revision = document.revision();

            let Some(engine) = engines.find_for_format(document.format()) else {
                let _ = event_tx
                    .send(RuntimeEvent::UnsupportedFormat {
                        document_id: doc_id,
                        revision,
                    })
                    .await;
                return;
            };

            let analyzer = Arc::clone(analyzer);
            let outcome_tx = outcome_tx.clone();

            tokio::task::spawn_blocking(move || {
                let result = engine
                    .compile(&document, resolver.as_ref())
                    .map(|compiled| {
                        let diagnostics =
                            analyzer.analyze(&document, resolver.as_ref(), compiled.diagnostics());
                        (compiled, diagnostics)
                    });
                let _ = outcome_tx.blocking_send(JobOutcome {
                    document_id: doc_id,
                    revision,
                    result,
                });
            });
        }
        RuntimeCommand::CloseDocument { document_id } => {
            store.remove(&document_id);
            let _ = event_tx
                .send(RuntimeEvent::DocumentClosed { document_id })
                .await;
        }
    }
}

async fn handle_outcome(
    outcome: JobOutcome,
    store: &mut DiagnosticStore,
    event_tx: &mpsc::Sender<RuntimeEvent>,
) {
    match outcome.result {
        Ok((compiled, diagnostics)) => {
            // Drop stale results produced by slower earlier compilations.
            if !store.update(
                outcome.document_id.clone(),
                outcome.revision,
                diagnostics.clone(),
            ) {
                return;
            }
            let _ = event_tx
                .send(RuntimeEvent::DocumentCompiled {
                    document_id: outcome.document_id,
                    revision: outcome.revision,
                    compiled,
                    diagnostics,
                })
                .await;
        }
        Err(err) => {
            let _ = event_tx
                .send(RuntimeEvent::CompileFailed {
                    document_id: outcome.document_id,
                    revision: outcome.revision,
                    error: err.to_string(),
                })
                .await;
        }
    }
}
