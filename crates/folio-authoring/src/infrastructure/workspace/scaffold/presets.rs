//! Data-driven Style Pack discovery (`~/.folio/styles/<id>/style.toml`), language,
//! and report layout definitions for Typst + Pandoc projects.

use std::fs;
use std::path::PathBuf;

use super::DynamicTemplateFile;

/// Metadata for a reusable Style Pack discovered from `~/.folio/styles/<id>/style.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StylePreset {
    /// Directory/manifest ID (e.g. `"apa-7"`, `"ieee"`, `"clean-report"`).
    pub id: String,
    /// Human-readable display name.
    pub label: String,
    /// Optional `style.typ` contents loaded from the Style Pack directory.
    pub style_typ_source: Option<String>,
    /// Optional paper size from `style.toml` (defaults to `"a4"`).
    pub paper: String,
    /// Optional margin preset from `style.toml` (defaults to `"normal"`).
    pub margin: String,
}

/// Discovers installed Style Packs from `~/.folio/styles/*/style.toml`.
///
/// When no external Style Packs exist yet, returns a single `"default"` entry so
/// project creation remains functional until packs are installed.
#[must_use]
pub fn discover_style_packs() -> Vec<StylePreset> {
    let mut packs = Vec::new();
    let styles_dir = folio_styles_dir();
    if let Ok(entries) = fs::read_dir(&styles_dir) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join("style.toml");
            let Ok(raw) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let id = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("custom")
                .to_owned();
            let mut label = id.clone();
            let mut paper = "a4".to_owned();
            let mut margin = "normal".to_owned();
            for line in raw.lines() {
                let trimmed = line.trim();
                if let Some(val) = parse_toml_str_field(trimmed, "name") {
                    label = val;
                } else if let Some(val) = parse_toml_str_field(trimmed, "paper") {
                    paper = val;
                } else if let Some(val) = parse_toml_str_field(trimmed, "margin") {
                    margin = val;
                }
            }
            let style_typ_source = fs::read_to_string(dir.join("style.typ")).ok();
            packs.push(StylePreset {
                id,
                label,
                style_typ_source,
                paper,
                margin,
            });
        }
    }
    packs.sort_by(|a, b| a.label.cmp(&b.label));
    if packs.is_empty() {
        packs.push(StylePreset {
            id: "default".to_owned(),
            label: "Default".to_owned(),
            style_typ_source: None,
            paper: "a4".to_owned(),
            margin: "normal".to_owned(),
        });
    }
    packs
}

/// Returns the user's Folio Style Packs directory (`~/.folio/styles`).
#[must_use]
pub fn folio_styles_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".folio")
        .join("styles")
}

fn parse_toml_str_field(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim_start();
    let rest = rest.strip_prefix('=')?.trim();
    rest.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map(str::to_owned)
}

/// Primary document language for headings, citations, and localized labels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DocumentLanguage {
    /// Spanish (`es`).
    #[default]
    Es,
    /// English (`en`).
    En,
}

impl DocumentLanguage {
    /// All supported languages in display order.
    pub const ALL: [Self; 2] = [Self::Es, Self::En];

    /// ISO 639-1 language code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }

    /// Short UI label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
        }
    }
}

/// Folder structure layout for Typst + Pandoc projects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ProjectLayout {
    /// Semantic academic/report structure (`front-matter/`, `chapters/`, `back-matter/`, `annexes/`).
    #[default]
    Academic,
    /// Minimal structure (`content/`).
    Simple,
}

impl ProjectLayout {
    /// All supported layouts in display order.
    pub const ALL: [Self; 2] = [Self::Academic, Self::Simple];

    /// Short UI label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Academic => "Academic",
            Self::Simple => "Simple",
        }
    }
}

/// Generates project files for a Typst + Pandoc project configured with a Style Pack, language, and layout.
#[expect(clippy::too_many_lines)]
#[must_use]
pub fn generate_preset_project_files(
    project_name: &str,
    preset: &StylePreset,
    lang: DocumentLanguage,
    layout: ProjectLayout,
) -> (Vec<DynamicTemplateFile>, String) {
    let is_es = lang == DocumentLanguage::Es;
    let style_typ = preset.style_typ_source.clone().unwrap_or_else(|| {
        format!(
            "// Style Pack: {} ({})\n#set text(lang: \"{}\", size: 11pt)\n#set page(paper: \"{}\", margin: 2.2cm, numbering: \"1 / 1\")\n",
            preset.id,
            lang.code(),
            lang.code(),
            if preset.paper == "letter" { "us-letter" } else { "a4" }
        )
    });

    let mut files = vec![
        DynamicTemplateFile {
            path: ".folio/config.toml".to_owned(),
            contents: format!(
                "engine = \"typst\"\npandoc = true\npreset = \"{}\"\nlanguage = \"{}\"\n",
                preset.id,
                lang.code()
            ),
        },
        DynamicTemplateFile {
            path: ".folio/pdf.toml".to_owned(),
            contents: format!(
                "preset = \"{}\"\nlanguage = \"{}\"\npaper = \"{}\"\nmargin = \"{}\"\nstyle_template = \"templates/style.typ\"\ninclude_toc = true\nshow_page_numbers = true\n",
                preset.id,
                lang.code(),
                preset.paper,
                preset.margin
            ),
        },
        DynamicTemplateFile {
            path: ".gitignore".to_owned(),
            contents: "outputs/\ndist/\n.doc-cache/\n*.pdf\n*.docx\n".to_owned(),
        },
        DynamicTemplateFile {
            path: "README.md".to_owned(),
            contents: format!(
                "# {project_name}\n\n- **Preset:** {}\n- **Language:** {}\n- **Pipeline:** Markdown (`.md` + `{{=typst}}`) → Pandoc → Typst\n",
                preset.label,
                lang.label()
            ),
        },
        DynamicTemplateFile {
            path: "assets/images/.gitkeep".to_owned(),
            contents: String::new(),
        },
        DynamicTemplateFile {
            path: "dist/.gitkeep".to_owned(),
            contents: String::new(),
        },
        DynamicTemplateFile {
            path: "references.bib".to_owned(),
            contents: "% Add BibTeX entries here and cite them in Markdown with [@key].\n"
                .to_owned(),
        },
        DynamicTemplateFile {
            path: "templates/style.typ".to_owned(),
            contents: style_typ,
        },
    ];

    let entry_file = match layout {
        ProjectLayout::Academic => {
            files.push(DynamicTemplateFile {
                path: "front-matter/01-cover.md".to_owned(),
                contents: build_cover_md(project_name, preset, is_es),
            });
            files.push(DynamicTemplateFile {
                path: "chapters/10-introduction.md".to_owned(),
                contents: if is_es {
                    "# Introducción\n\nEscribe aquí tu contenido en Markdown limpio. Usa bloques `{=typst}` solo cuando necesites maquetación avanzada.\n".to_owned()
                } else {
                    "# Introduction\n\nWrite clean Markdown here. Use `{=typst}` blocks only when advanced layout is required.\n".to_owned()
                },
            });
            files.push(DynamicTemplateFile {
                path: "back-matter/90-conclusions.md".to_owned(),
                contents: if is_es {
                    "# Conclusiones\n\nResumen de hallazgos y trabajo futuro.\n".to_owned()
                } else {
                    "# Conclusions\n\nSummary of findings and future work.\n".to_owned()
                },
            });
            files.push(DynamicTemplateFile {
                path: "back-matter/99-references.md".to_owned(),
                contents: if is_es {
                    "# Referencias\n\n```{=typst}\n#bibliography(\"../references.bib\")\n```\n"
                        .to_owned()
                } else {
                    "# References\n\n```{=typst}\n#bibliography(\"../references.bib\")\n```\n"
                        .to_owned()
                },
            });
            files.push(DynamicTemplateFile {
                path: "annexes/.gitkeep".to_owned(),
                contents: String::new(),
            });
            "front-matter/01-cover.md".to_owned()
        }
        ProjectLayout::Simple => {
            files.push(DynamicTemplateFile {
                path: "content/index.md".to_owned(),
                contents: build_cover_md(project_name, preset, is_es),
            });
            files.push(DynamicTemplateFile {
                path: "content/01-intro.md".to_owned(),
                contents: if is_es {
                    "# Introducción\n\nEscribe Markdown y embebe `{=typst}` solo donde la maquetación lo requiera.\n".to_owned()
                } else {
                    "# Introduction\n\nWrite Markdown and embed `{=typst}` only where layout requires it.\n".to_owned()
                },
            });
            "content/index.md".to_owned()
        }
    };

    (files, entry_file)
}

fn build_cover_md(project_name: &str, preset: &StylePreset, is_es: bool) -> String {
    let subtitle = if is_es {
        format!("Documento creado con el estilo {}", preset.label)
    } else {
        format!("Document created with the {} style", preset.label)
    };
    format!(
        "# {project_name}\n\n{subtitle}\n\n```{{=typst}}\n#align(center)[#text(weight: \"bold\")[{project_name}]]\n```\n"
    )
}
