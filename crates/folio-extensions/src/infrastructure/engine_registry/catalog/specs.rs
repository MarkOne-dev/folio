use super::super::{
    EngineInputMode, EngineInvocationSpec, EngineOutputKind, EnginePlatformSupport,
    EngineRegistryPackage, EngineReleaseAsset, default_engine_source,
};

pub(super) struct BuiltinEngineSpec {
    pub(super) id: &'static str,
    pub(super) name: &'static str,
    pub(super) description: &'static str,
    pub(super) binary_name: &'static str,
    pub(super) repo: &'static str,
    pub(super) extensions: &'static [&'static str],
    input_mode: EngineInputMode,
    output_kind: EngineOutputKind,
    preview_args: &'static [&'static str],
    export_pdf_args: &'static [&'static str],
}

pub(super) const BUILTIN_ENGINES: &[BuiltinEngineSpec] = &[
    BuiltinEngineSpec {
        id: "typst",
        name: "Typst",
        description: "Modern markup-based typesetting compiler (typst/typst)",
        binary_name: "typst",
        repo: "typst/typst",
        extensions: &["typ"],
        input_mode: EngineInputMode::Stdin,
        output_kind: EngineOutputKind::SvgPages,
        preview_args: &[
            "compile",
            "--format",
            "svg",
            "-",
            "{out_dir}/page-{p}.svg",
            "--root",
            "{root}",
        ],
        export_pdf_args: &[
            "compile",
            "--format",
            "pdf",
            "-",
            "{out_file}",
            "--root",
            "{root}",
        ],
    },
    BuiltinEngineSpec {
        id: "pandoc",
        name: "Pandoc",
        description: "Universal markup and document format converter",
        binary_name: "pandoc",
        repo: "jgm/pandoc",
        extensions: &["md", "rst", "org"],
        input_mode: EngineInputMode::Stdin,
        output_kind: EngineOutputKind::Html,
        preview_args: &["-t", "html5", "-o", "{out_file}"],
        export_pdf_args: &["-o", "{out_file}"],
    },
];

impl BuiltinEngineSpec {
    pub(super) fn to_package(
        &self,
        releases: Vec<EngineReleaseAsset>,
        platforms: EnginePlatformSupport,
    ) -> EngineRegistryPackage {
        EngineRegistryPackage {
            id: self.id.to_owned(),
            name: self.name.to_owned(),
            description: self.description.to_owned(),
            binary_name: self.binary_name.to_owned(),
            repo: self.repo.to_owned(),
            source: default_engine_source(),
            platforms,
            extensions: self.extensions.iter().map(|s| (*s).to_owned()).collect(),
            invocation: EngineInvocationSpec {
                input_mode: self.input_mode,
                output_kind: self.output_kind,
                preview_args: self.preview_args.iter().map(|s| (*s).to_owned()).collect(),
                export_pdf_args: self
                    .export_pdf_args
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
            },
            releases,
        }
    }
}

pub(super) struct AquaDocSpec {
    pub(super) id: &'static str,
    pub(super) name: &'static str,
    pub(super) description: &'static str,
    pub(super) binary_name: &'static str,
    pub(super) repo: &'static str,
    pub(super) extensions: &'static [&'static str],
}

/// Additional Typst and Pandoc ecosystem tools curated from `aquaproj/aqua-registry`.
pub(super) const AQUA_DOC_SPECS: &[AquaDocSpec] = &[
    AquaDocSpec {
        id: "pandoc-crossref",
        name: "Pandoc Crossref",
        description: "Pandoc filter for cross-referencing figures, equations, and tables (lierdakil/pandoc-crossref)",
        binary_name: "pandoc-crossref",
        repo: "lierdakil/pandoc-crossref",
        extensions: &[],
    },
    AquaDocSpec {
        id: "typstyle",
        name: "Typstyle",
        description: "Beautiful and reliable code formatter for Typst documents (Enter-tainer/typstyle)",
        binary_name: "typstyle",
        repo: "Enter-tainer/typstyle",
        extensions: &[],
    },
];

pub(in super::super) fn binary_name_for_engine(engine_id: &str) -> Option<&'static str> {
    BUILTIN_ENGINES
        .iter()
        .find(|s| s.id == engine_id)
        .map(|s| s.binary_name)
        .or_else(|| {
            AQUA_DOC_SPECS
                .iter()
                .find(|s| s.id == engine_id)
                .map(|s| s.binary_name)
        })
}

pub(in super::super) fn builtin_binary_name(engine_id: &str) -> Option<&'static str> {
    BUILTIN_ENGINES
        .iter()
        .find(|s| s.id == engine_id)
        .map(|s| s.binary_name)
}

pub(super) const DEFAULT_PLATFORMS: EnginePlatformSupport = EnginePlatformSupport {
    linux: true,
    macos: true,
    windows: true,
};

/// Returns the builtin engine descriptors with empty release lists (for offline/initial state).
#[must_use]
pub fn default_engine_packages() -> Vec<EngineRegistryPackage> {
    let mut pkgs: Vec<EngineRegistryPackage> = BUILTIN_ENGINES
        .iter()
        .map(|spec| spec.to_package(Vec::new(), DEFAULT_PLATFORMS))
        .collect();
    for aqua in AQUA_DOC_SPECS {
        pkgs.push(EngineRegistryPackage {
            id: aqua.id.to_owned(),
            name: aqua.name.to_owned(),
            description: aqua.description.to_owned(),
            binary_name: aqua.binary_name.to_owned(),
            repo: aqua.repo.to_owned(),
            source: default_engine_source(),
            platforms: DEFAULT_PLATFORMS,
            extensions: aqua.extensions.iter().map(|s| (*s).to_owned()).collect(),
            invocation: EngineInvocationSpec::default(),
            releases: Vec::new(),
        });
    }
    pkgs
}

