//! Built-in `ProjectTemplate` implementations for Folio's core engines.

use super::architecture::{
    common_config, common_gitignore, common_pdf_config, common_readme, common_style_typ,
};
use super::{ProjectTemplate, TemplateFile};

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

pub(super) struct LatexTemplate;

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

pub(super) struct QuartoTemplate;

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

pub(super) struct MdbookTemplate;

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

pub(super) struct ZolaTemplate;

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

pub(super) struct HugoTemplate;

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
