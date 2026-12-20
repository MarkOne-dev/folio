//! Extensible Docs-as-Code project scaffolder and built-in template registry.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

/// Errors returned while validating or generating a new Folio project.
#[derive(Debug, Error)]
pub enum ScaffoldError {
    /// Project name is empty or contains invalid path characters.
    #[error("invalid project name: {0}")]
    InvalidName(String),
    /// Target directory already exists and is not empty.
    #[error("target directory already exists: {0}")]
    AlreadyExists(PathBuf),
    /// Filesystem failure while creating project directories or files.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Single file emitted by a [`ProjectTemplate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFile {
    /// Project-relative POSIX path (e.g. `chapters/01-intro.typ`).
    pub path: &'static str,
    /// Initial UTF-8 file contents.
    pub contents: String,
}

/// Dynamically generated file emitted by [`generate_project_files`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicTemplateFile {
    /// Project-relative POSIX path (e.g. `latex/main.tex` or `main.adoc`).
    pub path: String,
    /// Initial UTF-8 file contents.
    pub contents: String,
}

/// Structural layout mode chosen when creating a new Folio workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectArchitecture {
    /// Pure native engine layout (default).
    #[default]
    Native,
    /// Separated `markdown/` (light HTML/CSS allowed) + pure `<engine>/` sharing `assets/`.
    Dual,
    /// Markdown content paired with centralized engine styling (when supported).
    Hybrid,
}

/// Metadata and file generator for an extensible Docs-as-Code project template.
pub trait ProjectTemplate: Send + Sync {
    /// Stable unique identifier (e.g. `"typst"`, `"markdown"`, `"dual"`, `"hybrid"`).
    fn id(&self) -> &'static str;
    /// Short display title used inside template cards.
    fn title(&self) -> &'static str;
    /// Concise subtitle describing the template layout.
    fn subtitle(&self) -> &'static str;
    /// Compact ASCII tree displayed as a live preview before generation.
    fn preview_tree(&self) -> &'static str;
    /// Project-relative entry file opened automatically after creation.
    fn entry_file(&self) -> &'static str;
    /// External engine toolchain IDs required by this template (e.g. `["typst"]`, `["tectonic"]`).
    fn required_engines(&self) -> &'static [&'static str];
    /// Generates all files for the project given its display name.
    fn files(&self, project_name: &str) -> Vec<TemplateFile>;
}

/// Registry holding all available [`ProjectTemplate`] implementations.
#[derive(Default)]
pub struct TemplateRegistry {
    templates: Vec<Box<dyn ProjectTemplate>>,
}

impl TemplateRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            templates: Vec::new(),
        }
    }

    /// Creates a registry populated with Folio's built-in templates.
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut registry = Self::new();
        registry.register(TypstTemplate);
        registry.register(LatexTemplate);
        registry.register(MarkdownTemplate);
        registry.register(DualTemplate);
        registry.register(HybridTemplate);
        registry.register(QuartoTemplate);
        registry.register(MdbookTemplate);
        registry.register(ZolaTemplate);
        registry.register(HugoTemplate);
        registry
    }

    /// Registers an additional template implementation.
    pub fn register(&mut self, template: impl ProjectTemplate + 'static) {
        self.templates.push(Box::new(template));
    }

    /// Returns all registered templates in display order.
    #[must_use]
    pub fn all(&self) -> &[Box<dyn ProjectTemplate>] {
        &self.templates
    }

    /// Finds a template by its stable identifier.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&dyn ProjectTemplate> {
        self.templates
            .iter()
            .find(|t| t.id() == id)
            .map(AsRef::as_ref)
    }
}

/// Result returned after successfully scaffolding a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaffoldResult {
    /// Created project root directory.
    pub root: PathBuf,
    /// Project-relative path of the entry document.
    pub entry_file: PathBuf,
}

/// Validates a project folder name for cross-platform safety.
///
/// # Errors
///
/// Returns [`ScaffoldError::InvalidName`] when empty or containing path separators,
/// traversal segments, or control characters.
pub fn validate_project_name(name: &str) -> Result<String, ScaffoldError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ScaffoldError::InvalidName(
            "name cannot be empty".to_owned(),
        ));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(ScaffoldError::InvalidName("reserved name".to_owned()));
    }
    if trimmed.chars().any(|c| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) {
        return Err(ScaffoldError::InvalidName(
            "contains invalid filename characters".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Creates a new project directory under `parent_dir` from `template`.
///
/// # Errors
///
/// Returns [`ScaffoldError`] if the name is invalid, the destination already exists,
/// or filesystem operations fail.
pub fn scaffold_project(
    parent_dir: &Path,
    raw_name: &str,
    template: &dyn ProjectTemplate,
    init_git: bool,
) -> Result<ScaffoldResult, ScaffoldError> {
    let name = validate_project_name(raw_name)?;
    let root = parent_dir.join(&name);
    if root.exists() {
        return Err(ScaffoldError::AlreadyExists(root));
    }

    fs::create_dir_all(&root)?;
    for file in template.files(&name) {
        let dest = root.join(file.path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, file.contents)?;
    }

    if init_git {
        let _ = Command::new("git")
            .arg("init")
            .current_dir(&root)
            .env("LC_ALL", "C")
            .output();
    }

    Ok(ScaffoldResult {
        root,
        entry_file: PathBuf::from(template.entry_file()),
    })
}

fn default_extension_for_engine(engine_id: &str) -> &'static str {
    match engine_id {
        "typst" => "typ",
        "latex" | "tectonic" | "pdflatex" | "xelatex" | "lualatex" => "tex",
        "quarto" => "qmd",
        "asciidoc" | "asciidoctor" => "adoc",
        "sphinx" | "rst" => "rst",
        "sile" => "sil",
        _ => "md",
    }
}

fn generate_native_files(
    engine_id: &str,
    engine_name: &str,
    project_name: &str,
    registry: &TemplateRegistry,
) -> (Vec<DynamicTemplateFile>, String) {
    if let Some(tpl) = registry.find(engine_id) {
        let files = tpl
            .files(project_name)
            .into_iter()
            .map(|f| DynamicTemplateFile {
                path: f.path.to_owned(),
                contents: f.contents,
            })
            .collect();
        return (files, tpl.entry_file().to_owned());
    }
    let ext = default_extension_for_engine(engine_id);
    let entry = format!("main.{ext}");
    let files = vec![
        DynamicTemplateFile {
            path: ".gitignore".to_owned(),
            contents: common_gitignore(),
        },
        DynamicTemplateFile {
            path: "README.md".to_owned(),
            contents: common_readme(project_name, engine_name),
        },
        DynamicTemplateFile {
            path: ".folio/config.toml".to_owned(),
            contents: common_config(),
        },
        DynamicTemplateFile {
            path: entry.clone(),
            contents: format!("# {project_name}\n\nCreated with Folio ({engine_name}).\n"),
        },
        DynamicTemplateFile {
            path: "assets/images/.gitkeep".to_owned(),
            contents: String::new(),
        },
        DynamicTemplateFile {
            path: "outputs/.gitkeep".to_owned(),
            contents: String::new(),
        },
    ];
    (files, entry)
}

fn generate_dual_files(
    engine_id: &str,
    engine_name: &str,
    project_name: &str,
    registry: &TemplateRegistry,
) -> (Vec<DynamicTemplateFile>, String) {
    if engine_id == "typst"
        && let Some(tpl) = registry.find("dual")
    {
        let files = tpl
            .files(project_name)
            .into_iter()
            .map(|f| DynamicTemplateFile {
                path: f.path.to_owned(),
                contents: f.contents,
            })
            .collect();
        return (files, tpl.entry_file().to_owned());
    }
    let (native_files, native_entry) =
        generate_native_files(engine_id, engine_name, project_name, registry);
    let engine_dir = engine_id.trim();
    let mut out = vec![
        DynamicTemplateFile {
            path: ".gitignore".to_owned(),
            contents: common_gitignore(),
        },
        DynamicTemplateFile {
            path: "README.md".to_owned(),
            contents: common_readme(project_name, &format!("Dual: markdown/ + {engine_dir}/")),
        },
        DynamicTemplateFile {
            path: ".folio/config.toml".to_owned(),
            contents: common_config(),
        },
        DynamicTemplateFile {
            path: "markdown/index.md".to_owned(),
            contents: format!(
                "# {project_name}\n\nMarkdown edition (light HTML/CSS allowed for web/preview). Keep `{engine_dir}/` strictly pure.\n"
            ),
        },
        DynamicTemplateFile {
            path: "assets/images/.gitkeep".to_owned(),
            contents: String::new(),
        },
        DynamicTemplateFile {
            path: "outputs/.gitkeep".to_owned(),
            contents: String::new(),
        },
    ];
    for file in native_files {
        if matches!(
            file.path.as_str(),
            ".gitignore"
                | "README.md"
                | ".folio/config.toml"
                | "assets/images/.gitkeep"
                | "outputs/.gitkeep"
        ) {
            continue;
        }
        if file.path == ".folio/pdf.toml" {
            out.push(file);
            continue;
        }
        out.push(DynamicTemplateFile {
            path: format!("{engine_dir}/{}", file.path),
            contents: file.contents,
        });
    }
    (out, format!("{engine_dir}/{native_entry}"))
}

/// Generates project files for any engine ID (built-in or newly installed) combined with a [`ProjectArchitecture`].
#[must_use]
pub fn generate_project_files(
    engine_id: &str,
    engine_name: &str,
    architecture: ProjectArchitecture,
    project_name: &str,
    registry: &TemplateRegistry,
) -> (Vec<DynamicTemplateFile>, String) {
    match architecture {
        ProjectArchitecture::Native => {
            generate_native_files(engine_id, engine_name, project_name, registry)
        }
        ProjectArchitecture::Dual => {
            generate_dual_files(engine_id, engine_name, project_name, registry)
        }
        ProjectArchitecture::Hybrid => {
            if let Some(tpl) = registry.find("hybrid") {
                let files = tpl
                    .files(project_name)
                    .into_iter()
                    .map(|f| DynamicTemplateFile {
                        path: f.path.to_owned(),
                        contents: f.contents,
                    })
                    .collect();
                return (files, tpl.entry_file().to_owned());
            }
            generate_native_files(engine_id, engine_name, project_name, registry)
        }
    }
}

/// Creates a new project directory for any engine ID and [`ProjectArchitecture`].
///
/// # Errors
///
/// Returns [`ScaffoldError`] if the name is invalid, the destination already exists,
/// or filesystem operations fail.
pub fn scaffold_project_with_architecture(
    parent_dir: &Path,
    raw_name: &str,
    engine_id: &str,
    engine_name: &str,
    architecture: ProjectArchitecture,
    registry: &TemplateRegistry,
    init_git: bool,
) -> Result<ScaffoldResult, ScaffoldError> {
    let name = validate_project_name(raw_name)?;
    let root = parent_dir.join(&name);
    if root.exists() {
        return Err(ScaffoldError::AlreadyExists(root));
    }

    let (files, entry_file) =
        generate_project_files(engine_id, engine_name, architecture, &name, registry);
    fs::create_dir_all(&root)?;
    for file in files {
        let dest = root.join(&file.path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, file.contents)?;
    }

    if init_git {
        let _ = Command::new("git")
            .arg("init")
            .current_dir(&root)
            .env("LC_ALL", "C")
            .output();
    }

    Ok(ScaffoldResult {
        root,
        entry_file: PathBuf::from(entry_file),
    })
}

fn common_gitignore() -> String {
    "outputs/\n.DS_Store\nThumbs.db\n".to_owned()
}

fn common_readme(name: &str, mode: &str) -> String {
    format!("# {name}\n\nDocs-as-Code project created with Folio ({mode}).\n")
}

fn common_config() -> String {
    "[preview]\nopen_by_default = true\nauto_compile = true\nsync_scroll = true\n".to_owned()
}

fn common_pdf_config(files: &[&str], style_template: &str) -> String {
    let files_toml = files
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "files = [{files_toml}]\npaper = \"a4\"\norientation = \"portrait\"\nmargin = \"normal\"\npage_break_between_files = true\nshow_page_numbers = true\ninclude_toc = false\nfont_size_tenths = 110\nstyle_template = \"{style_template}\"\n"
    )
}

fn common_style_typ() -> String {
    concat!(
        "#let project(title: \"\", body) = {\n",
        "  set page(paper: \"a4\", margin: 2.2cm, numbering: \"1 / 1\")\n",
        "  set text(size: 11pt, fill: rgb(\"#18181B\"))\n",
        "  set par(leading: 0.65em, justify: false)\n",
        "  // folio:theme:start\n",
        "  // folio-theme: accent=#2563EB, heading=numbered, callout=left_bar\n",
        "  set heading(numbering: \"1.1\")\n",
        "  show heading: it => block(below: 0.7em)[#text(fill: rgb(\"#2563EB\"))[#it]]\n",
        "  // folio:theme:end\n",
        "  align(center)[#text(size: 20pt, weight: \"bold\")[#title]]\n",
        "  v(1em)\n",
        "  body\n",
        "}\n\n",
        "#let callout(title: none, body) = block(width: 100%, inset: (left: 10pt, y: 8pt, right: 8pt), stroke: (left: 2.5pt + rgb(\"#2563EB\")))[#if title != none [*#title*\\ ] #body]\n",
    )
    .to_owned()
}

/// Pure Typst (`.typ`) project template optimized for PDF and formal reports.
pub struct TypstTemplate;

impl ProjectTemplate for TypstTemplate {
    fn id(&self) -> &'static str {
        "typst"
    }
    fn title(&self) -> &'static str {
        "Typst"
    }
    fn subtitle(&self) -> &'static str {
        ".typ · PDF & reports"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   ├── config.toml\n│   └── pdf.toml\n├── assets/\n│   └── images/\n├── chapters/\n│   └── 01-intro.typ\n├── templates/\n│   └── style.typ\n├── outputs/\n├── main.typ\n└── README.md"
    }
    fn entry_file(&self) -> &'static str {
        "main.typ"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["typst"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: ".folio/pdf.toml",
                contents: common_pdf_config(&["chapters/01-intro.typ"], "templates/style.typ"),
            },
            TemplateFile {
                path: ".gitignore",
                contents: common_gitignore(),
            },
            TemplateFile {
                path: "README.md",
                contents: common_readme(project_name, "Typst"),
            },
            TemplateFile {
                path: "assets/images/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "outputs/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "templates/style.typ",
                contents: common_style_typ(),
            },
            TemplateFile {
                path: "chapters/01-intro.typ",
                contents: "= Introduction\n\nStart writing your technical documentation here.\n"
                    .to_owned(),
            },
            TemplateFile {
                path: "main.typ",
                contents: format!(
                    "#import \"templates/style.typ\": project\n\n#show: project.with(title: \"{project_name}\")\n\n#include \"chapters/01-intro.typ\"\n"
                ),
            },
        ]
    }
}

/// Pure Markdown (`.md`) project template for web, GitHub, and technical docs.
pub struct MarkdownTemplate;

impl ProjectTemplate for MarkdownTemplate {
    fn id(&self) -> &'static str {
        "markdown"
    }
    fn title(&self) -> &'static str {
        "Markdown"
    }
    fn subtitle(&self) -> &'static str {
        ".md · Web & GitHub"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   └── config.toml\n├── assets/\n│   └── images/\n├── content/\n│   ├── index.md\n│   └── 01-intro.md\n├── outputs/\n└── README.md"
    }
    fn entry_file(&self) -> &'static str {
        "content/index.md"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &[]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: ".gitignore",
                contents: common_gitignore(),
            },
            TemplateFile {
                path: "README.md",
                contents: common_readme(project_name, "Markdown"),
            },
            TemplateFile {
                path: "assets/images/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "outputs/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "content/index.md",
                contents: format!(
                    "# {project_name}\n\nWelcome to your Markdown documentation.\n\n- [Introduction](01-intro.md)\n"
                ),
            },
            TemplateFile {
                path: "content/01-intro.md",
                contents: "# Introduction\n\nWrite clear, versioned documentation in Markdown.\n"
                    .to_owned(),
            },
        ]
    }
}

/// Dual project template with separate `markdown/` and `typst/` folders sharing `assets/`.
pub struct DualTemplate;

impl ProjectTemplate for DualTemplate {
    fn id(&self) -> &'static str {
        "dual"
    }
    fn title(&self) -> &'static str {
        "Dual (MD + Typst)"
    }
    fn subtitle(&self) -> &'static str {
        "markdown/ + typst/"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   ├── config.toml\n│   └── pdf.toml\n├── assets/\n│   └── images/\n├── markdown/\n│   ├── index.md\n│   └── 01-intro.md\n├── typst/\n│   ├── chapters/\n│   │   └── 01-intro.typ\n│   ├── templates/\n│   │   └── style.typ\n│   └── main.typ\n├── outputs/\n└── README.md"
    }
    fn entry_file(&self) -> &'static str {
        "markdown/index.md"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["typst"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: ".folio/pdf.toml",
                contents: common_pdf_config(
                    &["typst/chapters/01-intro.typ"],
                    "typst/templates/style.typ",
                ),
            },
            TemplateFile {
                path: ".gitignore",
                contents: common_gitignore(),
            },
            TemplateFile {
                path: "README.md",
                contents: common_readme(project_name, "Dual: markdown/ + typst/"),
            },
            TemplateFile {
                path: "assets/images/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "outputs/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "markdown/index.md",
                contents: format!(
                    "# {project_name}\n\nPure Markdown documentation.\n\n- [Introduction](01-intro.md)\n"
                ),
            },
            TemplateFile {
                path: "markdown/01-intro.md",
                contents: "# Introduction\n\nPure Markdown content without mixed blocks.\n"
                    .to_owned(),
            },
            TemplateFile {
                path: "typst/templates/style.typ",
                contents: common_style_typ(),
            },
            TemplateFile {
                path: "typst/chapters/01-intro.typ",
                contents: "= Introduction\n\nPure Typst content without mixed Markdown.\n"
                    .to_owned(),
            },
            TemplateFile {
                path: "typst/main.typ",
                contents: format!(
                    "#import \"templates/style.typ\": project\n\n#show: project.with(title: \"{project_name}\")\n\n#include \"chapters/01-intro.typ\"\n"
                ),
            },
        ]
    }
}

/// Optional Pandoc/Quarto hybrid template using Markdown with raw `{=typst}` blocks.
pub struct HybridTemplate;

impl ProjectTemplate for HybridTemplate {
    fn id(&self) -> &'static str {
        "hybrid"
    }
    fn title(&self) -> &'static str {
        "Hybrid (Pandoc)"
    }
    fn subtitle(&self) -> &'static str {
        ".md with {=typst}"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   ├── config.toml\n│   └── pdf.toml\n├── assets/\n│   └── images/\n├── content/\n│   ├── index.md\n│   └── 01-intro.md\n├── templates/\n│   └── style.typ\n├── outputs/\n└── README.md"
    }
    fn entry_file(&self) -> &'static str {
        "content/index.md"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["pandoc", "typst"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: ".folio/pdf.toml",
                contents: common_pdf_config(&[], "templates/style.typ"),
            },
            TemplateFile {
                path: ".gitignore",
                contents: common_gitignore(),
            },
            TemplateFile {
                path: "README.md",
                contents: common_readme(project_name, "Hybrid Markdown + {=typst}"),
            },
            TemplateFile {
                path: "assets/images/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "outputs/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "templates/style.typ",
                contents: "#set page(paper: \"a4\", margin: 2.2cm, numbering: \"1 / 1\")\n#set text(size: 11pt)\n".to_owned(),
            },
            TemplateFile {
                path: "content/index.md",
                contents: format!(
                    "# {project_name}\n\nHybrid Markdown with optional raw Typst blocks.\n\n```{{=typst}}\n#align(center)[#text(weight: \"bold\")[{project_name}]]\n```\n"
                ),
            },
            TemplateFile {
                path: "content/01-intro.md",
                contents: "# Introduction\n\nWrite Markdown and embed `{=typst}` only where layout requires it.\n".to_owned(),
            },
        ]
    }
}

struct LatexTemplate;

impl ProjectTemplate for LatexTemplate {
    fn id(&self) -> &'static str {
        "latex"
    }
    fn title(&self) -> &'static str {
        "LaTeX (Tectonic)"
    }
    fn subtitle(&self) -> &'static str {
        ".tex · Academic & PDF"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   └── config.toml\n├── assets/\n│   └── images/\n├── chapters/\n│   └── 01-intro.tex\n├── outputs/\n├── main.tex\n└── README.md"
    }
    fn entry_file(&self) -> &'static str {
        "main.tex"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["tectonic"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: "README.md",
                contents: common_readme(project_name, "LaTeX (Tectonic)"),
            },
            TemplateFile {
                path: "assets/images/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "outputs/.gitkeep",
                contents: String::new(),
            },
            TemplateFile {
                path: "main.tex",
                contents: format!(
                    "\\documentclass[11pt,a4paper]{{article}}\n\\usepackage[utf8]{{inputenc}}\n\\title{{{project_name}}}\n\\date{{\\today}}\n\n\\begin{{document}}\n\\maketitle\n\\input{{chapters/01-intro}}\n\\end{{document}}\n"
                ),
            },
            TemplateFile {
                path: "chapters/01-intro.tex",
                contents: "\\section{Introduction}\nWrite your LaTeX chapter here.\n".to_owned(),
            },
        ]
    }
}

struct QuartoTemplate;

impl ProjectTemplate for QuartoTemplate {
    fn id(&self) -> &'static str {
        "quarto"
    }
    fn title(&self) -> &'static str {
        "Quarto"
    }
    fn subtitle(&self) -> &'static str {
        ".qmd · Scientific publishing"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   └── config.toml\n├── _quarto.yml\n└── index.qmd"
    }
    fn entry_file(&self) -> &'static str {
        "index.qmd"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["quarto"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: "_quarto.yml",
                contents: format!("project:\n  title: \"{project_name}\"\n"),
            },
            TemplateFile {
                path: "index.qmd",
                contents: format!(
                    "---\ntitle: \"{project_name}\"\n---\n\n# Introduction\n\nWrite your Quarto document here.\n"
                ),
            },
        ]
    }
}

struct MdbookTemplate;

impl ProjectTemplate for MdbookTemplate {
    fn id(&self) -> &'static str {
        "mdbook"
    }
    fn title(&self) -> &'static str {
        "mdBook"
    }
    fn subtitle(&self) -> &'static str {
        "book.toml · Online books"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   └── config.toml\n├── src/\n│   ├── SUMMARY.md\n│   └── chapter_1.md\n└── book.toml"
    }
    fn entry_file(&self) -> &'static str {
        "src/chapter_1.md"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["mdbook"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: "book.toml",
                contents: format!("[book]\ntitle = \"{project_name}\"\n"),
            },
            TemplateFile {
                path: "src/SUMMARY.md",
                contents: "# Summary\n\n- [Chapter 1](./chapter_1.md)\n".to_owned(),
            },
            TemplateFile {
                path: "src/chapter_1.md",
                contents: format!("# {project_name}\n\nStart writing your mdBook chapter here.\n"),
            },
        ]
    }
}

struct ZolaTemplate;

impl ProjectTemplate for ZolaTemplate {
    fn id(&self) -> &'static str {
        "zola"
    }
    fn title(&self) -> &'static str {
        "Zola"
    }
    fn subtitle(&self) -> &'static str {
        "config.toml · Static docs site"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   └── config.toml\n├── content/\n│   └── _index.md\n└── config.toml"
    }
    fn entry_file(&self) -> &'static str {
        "content/_index.md"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["zola"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: "config.toml",
                contents: format!("title = \"{project_name}\"\nbase_url = \"http://127.0.0.1:1111\"\n"),
            },
            TemplateFile {
                path: "content/_index.md",
                contents: format!("+++\ntitle = \"{project_name}\"\n+++\n\nWelcome to {project_name}.\n"),
            },
        ]
    }
}

struct HugoTemplate;

impl ProjectTemplate for HugoTemplate {
    fn id(&self) -> &'static str {
        "hugo"
    }
    fn title(&self) -> &'static str {
        "Hugo"
    }
    fn subtitle(&self) -> &'static str {
        "hugo.toml · Docs & sites"
    }
    fn preview_tree(&self) -> &'static str {
        "├── .folio/\n│   └── config.toml\n├── content/\n│   └── _index.md\n└── hugo.toml"
    }
    fn entry_file(&self) -> &'static str {
        "content/_index.md"
    }
    fn required_engines(&self) -> &'static [&'static str] {
        &["hugo"]
    }
    fn files(&self, project_name: &str) -> Vec<TemplateFile> {
        vec![
            TemplateFile {
                path: ".folio/config.toml",
                contents: common_config(),
            },
            TemplateFile {
                path: "hugo.toml",
                contents: format!("baseURL = \"http://example.org/\"\ntitle = \"{project_name}\"\n"),
            },
            TemplateFile {
                path: "content/_index.md",
                contents: format!("---\ntitle: \"{project_name}\"\n---\n\nWelcome to {project_name}.\n"),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_project_name_should_reject_invalid_names() {
        assert!(validate_project_name("").is_err());
        assert!(validate_project_name("..").is_err());
        assert!(validate_project_name("a/b").is_err());
        assert!(validate_project_name("a\\b").is_err());
        assert_eq!(
            validate_project_name("  my-docs  ").ok().as_deref(),
            Some("my-docs")
        );
    }

    #[test]
    fn scaffold_project_should_create_all_four_templates_and_refuse_overwrite()
    -> Result<(), Box<dyn std::error::Error>> {
        let registry = TemplateRegistry::with_defaults();
        assert_eq!(registry.all().len(), 9);

        let base = std::env::temp_dir().join(format!("folio-scaffold-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base)?;

        for tpl in registry.all() {
            let result = scaffold_project(&base, tpl.id(), tpl.as_ref(), false)?;
            assert!(result.root.join(&result.entry_file).is_file());
            assert!(result.root.join(".folio/config.toml").is_file());
            if matches!(tpl.id(), "typst" | "dual" | "hybrid") {
                assert!(result.root.join(".folio/pdf.toml").is_file());
            }
            assert!(matches!(
                scaffold_project(&base, tpl.id(), tpl.as_ref(), false),
                Err(ScaffoldError::AlreadyExists(_))
            ));
        }

        let _ = fs::remove_dir_all(&base);
        Ok(())
    }

    #[test]
    fn generates_dual_and_generic_fallback_for_any_engine() {
        let registry = TemplateRegistry::with_defaults();
        let (dual_latex, entry) = generate_project_files(
            "latex",
            "LaTeX",
            ProjectArchitecture::Dual,
            "thesis",
            &registry,
        );
        assert_eq!(entry, "latex/main.tex");
        assert!(dual_latex.iter().any(|f| f.path == "markdown/index.md"));
        assert!(dual_latex.iter().any(|f| f.path == "latex/main.tex"));

        let (generic_adoc, adoc_entry) = generate_project_files(
            "asciidoctor",
            "AsciiDoctor",
            ProjectArchitecture::Native,
            "handbook",
            &registry,
        );
        assert_eq!(adoc_entry, "main.adoc");
        assert!(generic_adoc.iter().any(|f| f.path == ".folio/config.toml"));
        assert!(generic_adoc.iter().any(|f| f.path == "main.adoc"));
    }
}
