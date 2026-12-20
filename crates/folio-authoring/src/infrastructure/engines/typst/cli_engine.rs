//! External CLI-backed Typst engine implementing [`DocumentEngine`].
//!
//! Invokes a user-installed or Folio-managed `typst` binary without any
//! embedded compiler fallback.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use folio_kernel::{
    CompiledDocument, CoreError, Diagnostic, DiagnosticCode, DiagnosticSource, DocumentEngine,
    DocumentFormat, DocumentSnapshot, EngineCapabilities, EngineId, ExportFormat,
    PreviewPage, RenderedContent, Severity, SourceSpan, WorkspaceFileResolver,
};
use folio_settings::i18n::LocalizedMessage;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

const CODE_TYPST_CLI_ERROR: DiagnosticCode = DiagnosticCode::from_static("typst.cli.error");

/// External CLI Typst engine invoking an installed `typst` binary.
#[derive(Debug, Clone)]
pub struct TypstCliEngine {
    binary_path: Arc<RwLock<Option<PathBuf>>>,
    workspace_root: Arc<RwLock<Option<PathBuf>>>,
}

impl TypstCliEngine {
    /// Creates a CLI engine backed by `binary_path`.
    #[must_use]
    pub fn new(binary_path: PathBuf) -> Self {
        Self {
            binary_path: Arc::new(RwLock::new(Some(binary_path))),
            workspace_root: Arc::new(RwLock::new(None)),
        }
    }

    /// Creates a CLI engine backed by shared dynamic binary and workspace-root slots.
    #[must_use]
    pub const fn from_shared(
        binary_path: Arc<RwLock<Option<PathBuf>>>,
        workspace_root: Arc<RwLock<Option<PathBuf>>>,
    ) -> Self {
        Self {
            binary_path,
            workspace_root,
        }
    }

    fn resolve_binary(&self) -> Result<PathBuf, CoreError> {
        self.binary_path
            .read()
            .ok()
            .and_then(|g| g.clone())
            .filter(|p| p.is_file())
            .ok_or_else(|| missing_engine_error("typst"))
    }
}

impl DocumentEngine for TypstCliEngine {
    fn id(&self) -> &EngineId {
        static ID: EngineId = EngineId::from_static("typst");
        &ID
    }

    fn supported_formats(&self) -> &[DocumentFormat] {
        static FORMATS: [DocumentFormat; 1] = [DocumentFormat::TYPST];
        &FORMATS
    }

    fn supported_extensions(&self) -> &[&str] {
        &["typ"]
    }

    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            live_preview: true,
            export_pdf: true,
            export_svg: true,
            export_html: false,
        }
    }

    fn compile(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
    ) -> Result<CompiledDocument, CoreError> {
        if !self.supports(document.format()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }

        let binary_path = self.resolve_binary()?;
        let ws_root = self.workspace_root.read().ok().and_then(|g| g.clone());
        let work = TempCompileDir::new()?;
        let out_pattern = work.path.join("page-{p}.svg");
        let output = run_typst_compile(
            &binary_path,
            "svg",
            document,
            ws_root.as_deref(),
            &out_pattern,
        )?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let diag = Diagnostic::new(
                document.id().clone(),
                SourceSpan::new(0, 0),
                Severity::Error,
                DiagnosticSource::Engine,
                CODE_TYPST_CLI_ERROR,
                LocalizedMessage::new(if stderr.is_empty() {
                    "Typst CLI compilation failed".to_owned()
                } else {
                    stderr
                }),
            );
            return Ok(CompiledDocument::new(
                document.id().clone(),
                document.revision(),
                Vec::new(),
                vec![diag],
                Vec::new(),
            ));
        }

        let mut svg_files: Vec<(usize, PathBuf)> = fs::read_dir(&work.path)
            .map_err(|err| CoreError::EngineFailure {
                engine: "typst".to_owned(),
                reason: format!("Failed to read compiled SVG directory: {err}"),
            })?
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name()?.to_str()?;
                let num = name
                    .strip_prefix("page-")?
                    .strip_suffix(".svg")?
                    .parse::<usize>()
                    .ok()?;
                Some((num, path))
            })
            .collect();
        svg_files.sort_by_key(|(num, _)| *num);

        let mut pages = Vec::with_capacity(svg_files.len());
        for (page_num, path) in svg_files {
            let svg = fs::read_to_string(&path).map_err(|err| CoreError::EngineFailure {
                engine: "typst".to_owned(),
                reason: format!("Failed to read SVG page: {err}"),
            })?;
            let (width_pt, height_pt) = parse_svg_pt_dimensions(&svg).unwrap_or((595.28, 841.89));
            pages.push(PreviewPage::new(
                page_num,
                width_pt,
                height_pt,
                RenderedContent::Svg(svg),
            ));
        }

        Ok(CompiledDocument::new(
            document.id().clone(),
            document.revision(),
            Vec::new(),
            Vec::new(),
            pages,
        ))
    }

    fn export(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
        format: ExportFormat,
    ) -> Result<Vec<u8>, CoreError> {
        if !self.supports(document.format()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }

        let binary_path = self.resolve_binary()?;
        let ws_root = self.workspace_root.read().ok().and_then(|g| g.clone());
        let work = TempCompileDir::new()?;
        let (fmt_arg, out_name) = match format {
            ExportFormat::Pdf => ("pdf", "output.pdf"),
            ExportFormat::Svg => ("svg", "output.svg"),
            ExportFormat::Html => {
                return Err(CoreError::EngineFailure {
                    engine: "typst".to_owned(),
                    reason: "HTML export is not supported by Typst CLI".to_owned(),
                });
            }
        };
        let out_path = work.path.join(out_name);
        let output = run_typst_compile(
            &binary_path,
            fmt_arg,
            document,
            ws_root.as_deref(),
            &out_path,
        )?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(CoreError::EngineFailure {
                engine: "typst".to_owned(),
                reason: if stderr.is_empty() {
                    format!("typst exited with {}", output.status)
                } else {
                    stderr
                },
            });
        }

        fs::read(&out_path).map_err(|err| CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("Failed to read exported output: {err}"),
        })
    }
}

struct TempCompileDir {
    path: PathBuf,
}

impl TempCompileDir {
    fn new() -> Result<Self, CoreError> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("folio-typst-cli-{}-{seq}", std::process::id()));
        fs::create_dir_all(&path).map_err(|err| CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("Failed to create temporary compile directory: {err}"),
        })?;
        Ok(Self { path })
    }
}

impl Drop for TempCompileDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct TempShadowFile {
    path: PathBuf,
}

impl TempShadowFile {
    fn create(dir: &Path, content: &str) -> Option<Self> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".folio-preview-{}-{seq}.typ", std::process::id()));
        fs::write(&path, content).ok()?;
        Some(Self { path })
    }
}

impl Drop for TempShadowFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn run_typst_compile(
    binary_path: &Path,
    format: &str,
    document: &DocumentSnapshot,
    ws_root: Option<&Path>,
    out_path: &Path,
) -> Result<std::process::Output, CoreError> {
    let doc_path = document.path();
    let use_disk_file = ws_root.is_some_and(|root| {
        doc_path.starts_with(root)
            && doc_path.is_file()
            && fs::read_to_string(doc_path).ok().as_deref() == Some(document.text())
    });

    let mut cmd = Command::new(binary_path);
    cmd.arg("compile").arg("--format").arg(format);
    if let Some(root) = ws_root {
        cmd.arg("--root").arg(root);
    }

    if use_disk_file {
        cmd.arg(doc_path).arg(out_path);
        return cmd.output().map_err(|err| CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("Failed to execute '{}': {err}", binary_path.display()),
        });
    }

    // When compiling unsaved or style-wrapped content inside the workspace, write a
    // temporary shadow file in the document's directory so relative paths (e.g. `../../assets/...`)
    // resolve from the file's real folder rather than `<stdin>` at the project root.
    let shadow = ws_root
        .filter(|root| doc_path.starts_with(root))
        .and_then(|_| doc_path.parent())
        .and_then(|dir| TempShadowFile::create(dir, document.text()));
    if let Some(ref shadow_file) = shadow {
        cmd.arg(&shadow_file.path).arg(out_path);
        return cmd.output().map_err(|err| CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("Failed to execute '{}': {err}", binary_path.display()),
        });
    }

    cmd.arg("-").arg(out_path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|err| CoreError::EngineFailure {
        engine: "typst".to_owned(),
        reason: format!("Failed to execute '{}': {err}", binary_path.display()),
    })?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(document.text().as_bytes())
            .map_err(|err| CoreError::EngineFailure {
                engine: "typst".to_owned(),
                reason: format!("Failed to write Typst source to stdin: {err}"),
            })?;
    }

    child
        .wait_with_output()
        .map_err(|err| CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: format!("Failed waiting for '{}': {err}", binary_path.display()),
        })
}

fn parse_svg_pt_dimensions(svg: &str) -> Option<(f64, f64)> {
    let header = svg.get(..svg.len().min(512))?;
    let width = extract_pt_attr(header, "width=\"")?;
    let height = extract_pt_attr(header, "height=\"")?;
    Some((width, height))
}

fn extract_pt_attr(header: &str, prefix: &str) -> Option<f64> {
    let start = header.find(prefix)? + prefix.len();
    let rest = &header[start..];
    let end = rest.find('"')?;
    let raw = rest[..end].trim().strip_suffix("pt")?;
    raw.parse::<f64>().ok()
}

/// Convenience helper for diagnostic IDs when an engine is missing.
#[must_use]
pub fn missing_engine_error(engine_id: &str) -> CoreError {
    CoreError::EngineFailure {
        engine: engine_id.to_owned(),
        reason: format!(
            "Engine '{engine_id}' is not installed. Install it in Settings → Engines or from the prompt."
        ),
    }
}
