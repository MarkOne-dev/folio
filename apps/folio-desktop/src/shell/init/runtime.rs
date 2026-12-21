//! Background Tokio runtime, engine registry wiring, and preview scroll-sync bootstrap.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use folio_authoring::engines::generic_cli::{
    CliEngineDescriptor, CliInputMode, CliOutputKind, GenericCliEngine,
};
use folio_authoring::runtime::{EngineRegistry, FolioRuntimeHandle, spawn_runtime};
use folio_extensions::infrastructure::engine_registry::{
    EngineInputMode, EngineOutputKind, EngineRegistryPackage, ResolvedEngineToolchain,
};
use folio_intelligence::analyzer::default_analyzer;
use folio_kernel::DocumentFormat;
use gpui_kit::{Context, Window};

use crate::shell::FolioShell;

pub(super) struct AuthoringRuntimeBootstrap {
    pub tokio_runtime: Arc<tokio::runtime::Runtime>,
    pub runtime_handle: FolioRuntimeHandle,
    pub active_engine_binaries: HashMap<String, Arc<RwLock<Option<PathBuf>>>>,
    pub active_workspace_root: Arc<RwLock<Option<PathBuf>>>,
}

pub(super) fn init_authoring_runtime(
    engine_catalog: &[EngineRegistryPackage],
    resolved_cache: &HashMap<String, Option<ResolvedEngineToolchain>>,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> AuthoringRuntimeBootstrap {
    let tokio_runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap_or_else(|err| panic!("failed to start tokio runtime: {err}")),
    );

    let mut active_engine_binaries = HashMap::with_capacity(engine_catalog.len());
    let active_workspace_root = Arc::new(RwLock::new(None));
    let mut engines = EngineRegistry::new();

    for pkg in engine_catalog {
        let initial_bin = resolved_cache
            .get(&pkg.id)
            .and_then(|res| res.as_ref().map(|r| r.binary_path.clone()));
        let bin_slot = Arc::new(RwLock::new(initial_bin));
        active_engine_binaries.insert(pkg.id.clone(), Arc::clone(&bin_slot));

        let formats = match pkg.id.as_str() {
            "typst" => vec![DocumentFormat::TYPST],
            "tectonic" => vec![DocumentFormat::LATEX],
            other => vec![DocumentFormat::new(other.to_owned())],
        };
        let descriptor = CliEngineDescriptor {
            id: pkg.id.clone(),
            formats,
            extensions: pkg.extensions.clone(),
            input_mode: match pkg.invocation.input_mode {
                EngineInputMode::Stdin => CliInputMode::Stdin,
                EngineInputMode::TempFile => CliInputMode::TempFile,
            },
            output_kind: match pkg.invocation.output_kind {
                EngineOutputKind::SvgPages => CliOutputKind::SvgPages,
                EngineOutputKind::Pdf => CliOutputKind::Pdf,
                EngineOutputKind::Html => CliOutputKind::Html,
            },
            preview_args: pkg.invocation.preview_args.clone(),
            export_pdf_args: pkg.invocation.export_pdf_args.clone(),
        };
        engines = engines.with_engine(GenericCliEngine::from_shared(
            descriptor,
            bin_slot,
            Arc::clone(&active_workspace_root),
        ));
    }

    let analyzer = Arc::new(default_analyzer());
    let (runtime_handle, mut event_rx) = {
        let _guard = tokio_runtime.enter();
        spawn_runtime(engines, analyzer, 32)
    };

    cx.spawn_in(window, async move |this, cx| {
        loop {
            let (next_event, returned_rx) = cx
                .background_executor()
                .spawn(async move {
                    let event = event_rx.blocking_recv();
                    (event, event_rx)
                })
                .await;
            event_rx = returned_rx;

            let Some(event) = next_event else {
                break;
            };
            if this
                .update_in(cx, |shell, _, cx| {
                    shell.apply_runtime_event(event, cx);
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();

    AuthoringRuntimeBootstrap {
        tokio_runtime,
        runtime_handle,
        active_engine_binaries,
        active_workspace_root,
    }
}

pub(super) fn spawn_preview_scroll_sync_loop(cx: &mut Context<FolioShell>) {
    cx.spawn(async move |this, cx| {
        loop {
            let preview_active = this
                .read_with(cx, |shell, _| {
                    shell.preview_open
                        && shell.config.preview.sync_scroll
                        && !shell.settings_open
                        && !shell.pdf_studio.open
                        && !shell.new_project_open
                        && !shell.onboarding_open
                })
                .unwrap_or(false);
            let interval_ms = if preview_active { 60 } else { 250 };
            cx.background_executor()
                .timer(std::time::Duration::from_millis(interval_ms))
                .await;
            if preview_active {
                let alive = this.update(cx, |shell, cx| {
                    shell.sync_preview_scroll(cx);
                });
                if alive.is_err() {
                    break;
                }
            } else if this.upgrade().is_none() {
                break;
            }
        }
    })
    .detach();
}
