//! Data-driven external CLI engine adapter implementing [`DocumentEngine`].
//!
//! Executes any configured external document compiler (`typst`, `tectonic`,
//! `pandoc`, or future catalog entries) from a declarative [`CliEngineDescriptor`].
//! Never writes temporary files inside the user's workspace.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use folio_kernel::{
    CompiledDocument, CoreError, Diagnostic, DiagnosticCode, DiagnosticSource, DocumentEngine,
    DocumentFormat, DocumentSnapshot, EngineCapabilities, EngineId, ExportFormat, PreviewPage,
    RenderedContent, Severity, SourceSpan, WorkspaceFileResolver,
};
use folio_settings::i18n::LocalizedMessage;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// How source text is passed to the external CLI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CliInputMode {
    /// Pipe source bytes via `stdin`.
    #[default]
    Stdin,
    /// Stage source in `/tmp` (or use existing clean disk path) and pass `{input}`.
    TempFile,
}

/// Output format produced by the preview command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CliOutputKind {
    /// Paginated `page-*.svg` files in `{out_dir}`.
    #[default]
    SvgPages,
    /// Single PDF file in `{out_dir}` / `{out_file}`.
    Pdf,
    /// Single HTML document in `{out_file}`.
    Html,
}

/// Declarative recipe describing how to invoke an external compiler CLI.
#[derive(Debug, Clone)]
pub struct CliEngineDescriptor {
    /// Engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub id: String,
    /// Document formats handled by this engine.
    pub formats: Vec<DocumentFormat>,
    /// File extensions handled by this engine (without leading dot).
    pub extensions: Vec<String>,
    /// Input mode (`Stdin` or `TempFile`).
    pub input_mode: CliInputMode,
    /// Output kind (`SvgPages`, `Pdf`, `Html`).
    pub output_kind: CliOutputKind,
    /// Preview command argument templates.
    pub preview_args: Vec<String>,
    /// PDF export command argument templates.
    pub export_pdf_args: Vec<String>,
}

/// Generic data-driven [`DocumentEngine`] backed by an external CLI binary.
#[derive(Debug, Clone)]
pub struct GenericCliEngine {
    id: EngineId,
    formats: Vec<DocumentFormat>,
    extensions: Vec<&'static str>,
    descriptor: CliEngineDescriptor,
    binary_path: Arc<RwLock<Option<PathBuf>>>,
    workspace_root: Arc<RwLock<Option<PathBuf>>>,
}

impl GenericCliEngine {
    /// Creates a new generic CLI engine backed by shared binary and workspace-root slots.
    #[must_use]
    pub fn from_shared(
        descriptor: CliEngineDescriptor,
        binary_path: Arc<RwLock<Option<PathBuf>>>,
        workspace_root: Arc<RwLock<Option<PathBuf>>>,
    ) -> Self {
        let id = EngineId::new(descriptor.id.clone());
        let formats = if descriptor.formats.is_empty() {
            vec![DocumentFormat::new(descriptor.id.clone())]
        } else {
            descriptor.formats.clone()
        };
        let extensions = descriptor
            .extensions
            .iter()
            .map(|s| Box::leak(s.clone().into_boxed_str()) as &'static str)
            .collect();
        Self {
            id,
            formats,
            extensions,
            descriptor,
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
            .ok_or_else(|| CoreError::EngineFailure {
                engine: self.id.as_str().to_owned(),
                reason: format!(
                    "Engine '{}' is not installed. Install it in Settings → Engines & LSP.",
                    self.id
                ),
            })
    }
}

impl DocumentEngine for GenericCliEngine {
    fn id(&self) -> &EngineId {
        &self.id
    }

    fn supported_formats(&self) -> &[DocumentFormat] {
        &self.formats
    }

    fn supported_extensions(&self) -> &[&str] {
        &self.extensions
    }

    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            live_preview: !self.descriptor.preview_args.is_empty(),
            export_pdf: !self.descriptor.export_pdf_args.is_empty(),
            export_svg: self.descriptor.output_kind == CliOutputKind::SvgPages,
            export_html: self.descriptor.output_kind == CliOutputKind::Html,
        }
    }

    fn compile(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
    ) -> Result<CompiledDocument, CoreError> {
        if !self.supports(document.format()) && !self.supports_path(document.path()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }

        let binary_path = self.resolve_binary()?;
        let ws_root = self.workspace_root.read().ok().and_then(|g| g.clone());
        let work = TempCompileDir::new(self.id.as_str())?;
        let out_file = match self.descriptor.output_kind {
            CliOutputKind::SvgPages => work.path.join("output.svg"),
            CliOutputKind::Pdf => work.path.join("input.pdf"),
            CliOutputKind::Html => work.path.join("output.html"),
        };

        let output = execute_cli(
            &binary_path,
            self.id.as_str(),
            self.descriptor.input_mode,
            &self.descriptor.preview_args,
            document,
            ws_root.as_deref(),
            &work.path,
            &out_file,
        )?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let diag = Diagnostic::new(
                document.id().clone(),
                SourceSpan::new(0, 0),
                Severity::Error,
                DiagnosticSource::Engine,
                DiagnosticCode::from_static("cli.error"),
                LocalizedMessage::new(if stderr.is_empty() {
                    format!("{} compilation failed", self.id)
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

        let pages = match self.descriptor.output_kind {
            CliOutputKind::SvgPages => collect_svg_pages(&work.path, self.id.as_str())?,
            CliOutputKind::Pdf => convert_pdf_to_svg_pages(&work.path, self.id.as_str())?,
            CliOutputKind::Html => Vec::new(),
        };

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
        if !self.supports(document.format()) && !self.supports_path(document.path()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }
        if format != ExportFormat::Pdf {
            return Err(CoreError::EngineFailure {
                engine: self.id.as_str().to_owned(),
                reason: format!("Export format {format:?} is not supported by '{}'", self.id),
            });
        }

        let binary_path = self.resolve_binary()?;
        let ws_root = self.workspace_root.read().ok().and_then(|g| g.clone());
        let work = TempCompileDir::new(self.id.as_str())?;
        let out_file = work.path.join("input.pdf");

        let output = execute_cli(
            &binary_path,
            self.id.as_str(),
            self.descriptor.input_mode,
            &self.descriptor.export_pdf_args,
            document,
            ws_root.as_deref(),
            &work.path,
            &out_file,
        )?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(CoreError::EngineFailure {
                engine: self.id.as_str().to_owned(),
                reason: if stderr.is_empty() {
                    format!("{} exited with {}", self.id, output.status)
                } else {
                    stderr
                },
            });
        }

        let pdf_path = find_first_pdf(&work.path).unwrap_or(out_file);
        fs::read(&pdf_path).map_err(|err| CoreError::EngineFailure {
            engine: self.id.as_str().to_owned(),
            reason: format!("Failed to read exported PDF: {err}"),
        })
    }
}

struct TempCompileDir {
    path: PathBuf,
}

impl TempCompileDir {
    fn new(engine_id: &str) -> Result<Self, CoreError> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "folio-engine-{engine_id}-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).map_err(|err| CoreError::EngineFailure {
            engine: engine_id.to_owned(),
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

#[expect(clippy::too_many_arguments)]
fn execute_cli(
    binary_path: &Path,
    engine_id: &str,
    input_mode: CliInputMode,
    arg_templates: &[String],
    document: &DocumentSnapshot,
    ws_root: Option<&Path>,
    out_dir: &Path,
    out_file: &Path,
) -> Result<std::process::Output, CoreError> {
    let doc_path = document.path();
    let resolved_doc = super::resolve_doc_path_in_workspace(doc_path, ws_root);
    let use_disk_file = resolved_doc.as_ref().is_some_and(|disk_path| {
        disk_path.is_file()
            && fs::read_to_string(disk_path).ok().as_deref() == Some(document.text())
    });

    let shadow = if use_disk_file {
        None
    } else {
        super::TempShadowFile::create_for_document(doc_path, ws_root, "txt", document.text())
    };
    let staged_temp = if shadow.is_none() && input_mode == CliInputMode::TempFile && !use_disk_file {
        let ext = doc_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("txt");
        let p = out_dir.join(format!("input.{ext}"));
        fs::write(&p, document.text()).map_err(|err| CoreError::EngineFailure {
            engine: engine_id.to_owned(),
            reason: format!("Failed to stage input source: {err}"),
        })?;
        Some(p)
    } else {
        None
    };

    let input_arg = if use_disk_file && let Some(ref disk_path) = resolved_doc {
        disk_path.clone()
    } else if let Some(ref s) = shadow {
        s.path.clone()
    } else if let Some(ref p) = staged_temp {
        p.clone()
    } else {
        PathBuf::from("-")
    };

    let mut args = Vec::with_capacity(arg_templates.len());
    let mut skip_next = false;
    for (idx, tmpl) in arg_templates.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if tmpl == "--root"
            && arg_templates.get(idx + 1).map(String::as_str) == Some("{root}")
            && ws_root.is_none()
        {
            skip_next = true;
            continue;
        }
        let replaced = tmpl
            .replace("{input}", &input_arg.to_string_lossy())
            .replace("{out_dir}", &out_dir.to_string_lossy())
            .replace("{out_file}", &out_file.to_string_lossy())
            .replace(
                "{root}",
                &ws_root.map_or_else(String::new, |r| r.to_string_lossy().into_owned()),
            );
        args.push(replaced);
    }

    let mut cmd = Command::new(binary_path);
    cmd.args(&args);
    if let Some(root) = ws_root {
        cmd.current_dir(root);
    }

    let needs_stdin = input_mode == CliInputMode::Stdin && !use_disk_file && shadow.is_none();
    if !needs_stdin {
        return cmd.output().map_err(|err| CoreError::EngineFailure {
            engine: engine_id.to_owned(),
            reason: format!("Failed to execute '{}': {err}", binary_path.display()),
        });
    }

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|err| CoreError::EngineFailure {
        engine: engine_id.to_owned(),
        reason: format!("Failed to execute '{}': {err}", binary_path.display()),
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(document.text().as_bytes())
            .map_err(|err| CoreError::EngineFailure {
                engine: engine_id.to_owned(),
                reason: format!("Failed to write source to stdin: {err}"),
            })?;
    }
    child
        .wait_with_output()
        .map_err(|err| CoreError::EngineFailure {
            engine: engine_id.to_owned(),
            reason: format!("Failed waiting for '{}': {err}", binary_path.display()),
        })
}

fn collect_svg_pages(dir: &Path, engine_id: &str) -> Result<Vec<PreviewPage>, CoreError> {
    let mut svg_files: Vec<(usize, PathBuf)> = fs::read_dir(dir)
        .map_err(|err| CoreError::EngineFailure {
            engine: engine_id.to_owned(),
            reason: format!("Failed to read compiled SVG directory: {err}"),
        })?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            let num_str = name
                .strip_prefix("page-")
                .or_else(|| name.strip_prefix("page"))?
                .trim_start_matches('-')
                .strip_suffix(".svg")?;
            let num = num_str.parse::<usize>().ok()?;
            Some((num, path))
        })
        .collect();
    svg_files.sort_by_key(|(num, _)| *num);

    let mut pages = Vec::with_capacity(svg_files.len());
    for (page_num, path) in svg_files {
        let svg = fs::read_to_string(&path).map_err(|err| CoreError::EngineFailure {
            engine: engine_id.to_owned(),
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
    Ok(pages)
}

fn convert_pdf_to_svg_pages(dir: &Path, engine_id: &str) -> Result<Vec<PreviewPage>, CoreError> {
    let Some(pdf_path) = find_first_pdf(dir) else {
        return Ok(Vec::new());
    };
    let svg_prefix = dir.join("page");
    let status = Command::new("pdftocairo")
        .args(["-svg"])
        .arg(&pdf_path)
        .arg(&svg_prefix)
        .status();

    match status {
        Ok(s) if s.success() => collect_svg_pages(dir, engine_id),
        _ => Err(CoreError::EngineFailure {
            engine: engine_id.to_owned(),
            reason: format!(
                "'{engine_id}' produced PDF ({}), install `pdftocairo` (poppler) for inline SVG page preview.",
                pdf_path.display()
            ),
        }),
    }
}

fn find_first_pdf(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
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
