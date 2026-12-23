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
        "Typst + Pandoc"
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
