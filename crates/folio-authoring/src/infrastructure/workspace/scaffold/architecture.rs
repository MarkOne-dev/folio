//! Architecture-aware project file generation (Native, Dual, Hybrid) with generic engine fallback.

use super::{DynamicTemplateFile, TemplateRegistry};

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

pub(super) fn common_gitignore() -> String {
    "outputs/\n.DS_Store\nThumbs.db\n".to_owned()
}

pub(super) fn common_readme(name: &str, mode: &str) -> String {
    format!("# {name}\n\nDocs-as-Code project created with Folio ({mode}).\n")
}

pub(super) fn common_config() -> String {
    "[preview]\nopen_by_default = true\nauto_compile = true\nsync_scroll = true\n".to_owned()
}

pub(super) fn common_pdf_config(files: &[&str], style_template: &str) -> String {
    let files_toml = files
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "files = [{files_toml}]\npaper = \"a4\"\norientation = \"portrait\"\nmargin = \"normal\"\npage_break_between_files = true\nshow_page_numbers = true\ninclude_toc = false\nfont_size_tenths = 110\nstyle_template = \"{style_template}\"\n"
    )
}

pub(super) fn common_style_typ() -> String {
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
