//! JetBrains-style "New Project" modal backed by `folio_authoring::workspace::TemplateRegistry`.

use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use folio_authoring::workspace::{
    DynamicTemplateFile, ProjectArchitecture, TemplateRegistry, generate_project_files,
};
use gpui_kit::prelude::FluentBuilder as _;
use folio_extensions::infrastructure::engine_registry::{
    EngineInstallProgress, EngineInstallStage,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

/// Localized strings rendered inside the New Project modal.
pub struct NewProjectLabels {
    /// Modal header title.
    pub title: SharedString,
    /// Project name field label.
    pub name_label: SharedString,
    /// Destination directory field label.
    pub location_label: SharedString,
    /// Browse button label.
    pub browse_label: SharedString,
    /// Template list section label.
    pub template_label: SharedString,
    /// Tree preview section label.
    pub preview_label: SharedString,
    /// Git init switch label.
    pub init_git_label: SharedString,
    /// Primary create button label.
    pub create_label: SharedString,
    /// Cancel button label.
    pub cancel_label: SharedString,
}

/// Callback taking an engine ID.
pub type EngineActionCb = Box<dyn Fn(String, &mut Window, &mut App) + 'static>;
/// Callback taking `(engine_id, version)`.
pub type EngineVersionCb = Box<dyn Fn(String, String, &mut Window, &mut App) + 'static>;

/// Engine-related callbacks for the JetBrains-style SDK/Engine dropdown in New Project.
pub struct NewProjectEngineCallbacks {
    /// Toggles the SDK dropdown for an engine ID.
    pub toggle_dropdown: EngineActionCb,
    /// Selects a specific installed version for `(engine_id, version)`.
    pub select_version: EngineVersionCb,
    /// Downloads/installs the latest release for `engine_id`.
    pub install_latest: EngineActionCb,
    /// Downloads/installs a specific release `(engine_id, version)` from the catalog.
    pub install_version: EngineVersionCb,
    /// Opens a file picker to select a custom binary on disk for `engine_id`.
    pub browse_binary: EngineActionCb,
}

/// Callback type for selecting a project architecture in New Project.
pub type ProjectArchitectureCb = Box<dyn Fn(ProjectArchitecture, &mut Window, &mut App) + 'static>;

/// Event callbacks wired from `FolioShell` into the modal.
pub struct NewProjectActions<S, B, Cr, Cl, K, G> {
    /// Invoked when the user picks a template item by ID.
    pub select_template: S,
    /// Invoked when the user switches project architecture (`Native`, `Dual`, `Hybrid`).
    pub select_architecture: ProjectArchitectureCb,
    /// Invoked when the user clicks Browse to pick a destination folder.
    pub browse_location: B,
    /// Invoked when the user clicks Create Project.
    pub create: Cr,
    /// Invoked when the user closes/cancels the modal.
    pub close: Cl,
    /// Invoked on keyboard events (e.g. `Escape`).
    pub on_key_down: K,
    /// Invoked when toggling the `git init` switch.
    pub toggle_git: G,
    /// Engine/SDK dropdown callbacks.
    pub engine: NewProjectEngineCallbacks,
}

/// Status of a single external engine required by the selected template.
pub struct RequiredEngineStatus<'a> {
    /// Engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub engine_id: &'a str,
    /// Active resolved version/origin label, or `None` if no toolchain is available.
    pub active_version: Option<String>,
    /// All Folio-managed versions installed locally for this engine.
    pub installed_versions: Vec<String>,
    /// Downloadable catalog versions available for this engine.
    pub available_versions: Vec<String>,
    /// Whether this engine's SDK dropdown is currently open.
    pub dropdown_open: bool,
    /// Whether this engine is currently installing.
    pub installing: bool,
    /// Streaming download/extraction progress when installing.
    pub install_progress: Option<EngineInstallProgress>,
}

/// Additional engine option from the engine catalog without a dedicated built-in template.
pub struct EngineProjectChoice {
    /// Stable engine ID.
    pub id: String,
    /// Display name.
    pub title: String,
    /// Short subtitle.
    pub subtitle: String,
}

/// Snapshot of modal state needed for rendering.
pub struct NewProjectViewState<'a> {
    /// Project name text input entity.
    pub name_input: &'a Entity<InputState>,
    /// Current typed project name.
    pub name_value: &'a str,
    /// Destination parent directory.
    pub parent_dir: &'a Path,
    /// Active selected template/engine ID.
    pub selected_template_id: &'a str,
    /// Selected project architecture (`Native`, `Dual`, `Hybrid`).
    pub architecture: ProjectArchitecture,
    /// Extra catalog/installed engines that have no dedicated built-in template.
    pub extra_engines: &'a [EngineProjectChoice],
    /// Whether `git init` will run after scaffolding.
    pub init_git: bool,
    /// Optional validation/creation error shown inline.
    pub error: Option<&'a str>,
    /// External engine toolchains required by the selected template.
    pub required_engines: &'a [RequiredEngineStatus<'a>],
}

#[derive(Default)]
struct TreeNode {
    dirs: BTreeMap<String, TreeNode>,
    files: Vec<String>,
}

impl TreeNode {
    fn insert(&mut self, path: &str) {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let Some((last, parents)) = parts.split_last() else {
            return;
        };
        let mut cursor = self;
        for dir in parents {
            cursor = cursor.dirs.entry((*dir).to_owned()).or_default();
        }
        if *last != ".gitkeep" && !cursor.files.iter().any(|f| f == last) {
            cursor.files.push((*last).to_owned());
        }
    }

    fn flatten_into(&self, depth: usize, out: &mut Vec<(usize, bool, String)>) {
        for (name, child) in &self.dirs {
            out.push((depth, true, name.clone()));
            child.flatten_into(depth + 1, out);
        }
        let mut sorted_files = self.files.clone();
        sorted_files.sort();
        for name in sorted_files {
            out.push((depth, false, name));
        }
    }
}

fn render_template_tree(files: &[DynamicTemplateFile], cx: &App) -> impl IntoElement {
    let mut root = TreeNode::default();
    for file in files {
        root.insert(&file.path);
    }
    let mut rows = Vec::new();
    root.flatten_into(0, &mut rows);

    let mut list = div().v_flex().w_full().gap_0p5();
    for (depth, is_dir, name) in rows {
        #[expect(clippy::cast_precision_loss)]
        let indent = px((depth as f32) * 14.0);
        let icon = if is_dir {
            LucideIcon::Folder
        } else {
            LucideIcon::FileText
        };
        let icon_color = if is_dir {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        };
        list = list.child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .gap_1p5()
                .pl(indent)
                .py_0p5()
                .child(Icon::new(icon).xsmall().text_color(icon_color))
                .child(
                    div()
                        .text_xs()
                        .font_weight(if is_dir {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_dir {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .truncate()
                        .child(SharedString::from(name)),
                ),
        );
    }

    div()
        .id("new-project-tree-preview")
        .w_full()
        .max_h(px(136.0))
        .overflow_y_scroll()
        .p_2p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(list)
}

fn modal_progress_metrics(prog: Option<EngineInstallProgress>) -> (f32, bool) {
    let Some(p) = prog else {
        return (0.0, true);
    };
    match (p.stage, p.total_bytes) {
        (EngineInstallStage::Downloading, Some(total)) if total > 0 => {
            #[expect(clippy::cast_precision_loss)]
            let pct = ((p.downloaded_bytes as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
            (pct, false)
        }
        _ => (0.0, true),
    }
}

fn template_icon(id: &str) -> LucideIcon {
    match id {
        "typst" => LucideIcon::BookOpen,
        "latex" => LucideIcon::FileCode,
        "dual" => LucideIcon::Layers,
        "hybrid" => LucideIcon::Sparkles,
        _ => LucideIcon::FileText,
    }
}

/// Renders the JetBrains-style New Project dialog with a left generator list and right SDK/engine details.
#[expect(clippy::too_many_lines)]
pub fn render_new_project_modal<S, B, Cr, Cl, K, G>(
    registry: &TemplateRegistry,
    state: &NewProjectViewState<'_>,
    labels: &NewProjectLabels,
    actions: NewProjectActions<S, B, Cr, Cl, K, G>,
    cx: &App,
) -> impl IntoElement
where
    S: Fn(String, &mut Window, &mut App) + 'static,
    B: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    Cr: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    Cl: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    G: Fn(&bool, &mut Window, &mut App) + 'static,
{
    let on_select = Rc::new(actions.select_template);
    let on_select_arch = Rc::new(actions.select_architecture);
    let on_toggle_dropdown = Rc::new(actions.engine.toggle_dropdown);
    let on_select_version = Rc::new(actions.engine.select_version);
    let on_install_engine = Rc::new(actions.engine.install_latest);
    let on_install_version = Rc::new(actions.engine.install_version);
    let on_browse_engine = Rc::new(actions.engine.browse_binary);
    let on_close_bg = Rc::new(actions.close);
    let on_close_x = Rc::clone(&on_close_bg);
    let on_close_btn = Rc::clone(&on_close_bg);

    let full_preview_path = if state.name_value.trim().is_empty() {
        state.parent_dir.display().to_string()
    } else {
        state
            .parent_dir
            .join(state.name_value.trim())
            .display()
            .to_string()
    };

    let selected_engine_name = registry
        .find(state.selected_template_id)
        .map(|t| t.title().to_owned())
        .or_else(|| {
            state
                .extra_engines
                .iter()
                .find(|e| e.id == state.selected_template_id)
                .map(|e| e.title.clone())
        })
        .unwrap_or_else(|| state.selected_template_id.to_owned());
    let supports_architecture = !matches!(
        state.selected_template_id,
        "dual" | "hybrid" | "markdown"
    );
    let effective_arch = if supports_architecture {
        state.architecture
    } else {
        ProjectArchitecture::Native
    };
    let (selected_files, _) = generate_project_files(
        state.selected_template_id,
        &selected_engine_name,
        effective_arch,
        state.name_value.trim(),
        registry,
    );

    let templates = registry.all();
    let mut left_list = div()
        .w(px(195.0))
        .flex_shrink_0()
        .v_flex()
        .gap_1()
        .pr_3()
        .border_r_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .pb_1()
                .child(labels.template_label.clone()),
        );

    for tpl in templates {
        let tpl_id = tpl.id().to_owned();
        let active = tpl.id() == state.selected_template_id;
        let on_pick = Rc::clone(&on_select);
        let row = div()
            .id(ElementId::Name(format!("new-proj-tpl:{tpl_id}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2p5()
            .py_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if active {
                cx.theme().primary
            } else {
                cx.theme().popover
            })
            .bg(if active {
                cx.theme().secondary
            } else {
                cx.theme().popover
            })
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(move |_, window, cx| {
                on_pick(tpl_id.clone(), window, cx);
            })
            .child(
                Icon::new(template_icon(tpl.id()))
                    .xsmall()
                    .text_color(if active {
                        cx.theme().primary
                    } else {
                        cx.theme().muted_foreground
                    }),
            )
            .child(
                div()
                    .v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(SharedString::from(tpl.title())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(SharedString::from(tpl.subtitle())),
                    ),
            );
        left_list = left_list.child(row);
    }

    for extra in state.extra_engines {
        let eng_id = extra.id.clone();
        let active = extra.id == state.selected_template_id;
        let on_pick = Rc::clone(&on_select);
        let row = div()
            .id(ElementId::Name(format!("new-proj-tpl:{eng_id}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2p5()
            .py_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if active {
                cx.theme().primary
            } else {
                cx.theme().popover
            })
            .bg(if active {
                cx.theme().secondary
            } else {
                cx.theme().popover
            })
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(move |_, window, cx| {
                on_pick(eng_id.clone(), window, cx);
            })
            .child(
                Icon::new(LucideIcon::Cpu)
                    .xsmall()
                    .text_color(if active {
                        cx.theme().primary
                    } else {
                        cx.theme().muted_foreground
                    }),
            )
            .child(
                div()
                    .v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(SharedString::from(extra.title.clone())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(SharedString::from(extra.subtitle.clone())),
                    ),
            );
        left_list = left_list.child(row);
    }

    let right_pane = div()
        .flex_1()
        .min_w_0()
        .v_flex()
        .gap_2p5()
        .child(
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(labels.name_label.clone()),
                )
                .child(Input::new(state.name_input).small()),
        )
        .child(
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(labels.location_label.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_2p5()
                                .py_1p5()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().background)
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(SharedString::from(full_preview_path)),
                        )
                        .child(
                            Button::new("new-project-browse")
                                .outline()
                                .small()
                                .label(labels.browse_label.clone())
                                .on_click(actions.browse_location),
                        ),
                ),
        )
        .children((!state.required_engines.is_empty()).then(|| {
            let mut col = div().w_full().v_flex().gap_1p5();
            for eng in state.required_engines {
                let is_ready = eng.active_version.is_some();
                let eng_id_toggle = eng.engine_id.to_owned();
                let eng_id_install = eng.engine_id.to_owned();
                let eng_id_dl = eng.engine_id.to_owned();
                let eng_id_browse = eng.engine_id.to_owned();
                let toggle_cb = Rc::clone(&on_toggle_dropdown);
                let install_cb = Rc::clone(&on_install_engine);
                let dl_cb = Rc::clone(&on_install_engine);
                let browse_cb = Rc::clone(&on_browse_engine);

                let selector_row = div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("new-proj-eng-dd-{}", eng.engine_id).into(),
                            ))
                            .flex_1()
                            .min_w_0()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(if is_ready {
                                cx.theme().border
                            } else {
                                cx.theme().warning
                            })
                            .bg(cx.theme().background)
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().secondary))
                            .on_click(move |_, win, app| {
                                toggle_cb(eng_id_toggle.clone(), win, app);
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .truncate()
                                    .text_color(if is_ready {
                                        cx.theme().foreground
                                    } else {
                                        cx.theme().warning
                                    })
                                    .child(if let Some(ver) = &eng.active_version {
                                        format!("{} · {ver}", eng.engine_id)
                                    } else {
                                        format!("{} · No SDK installed", eng.engine_id)
                                    }),
                            )
                            .child(
                                Icon::new(if eng.dropdown_open {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                })
                                .xsmall()
                                .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .children((!is_ready || eng.installing).then(|| {
                        let (pct, indeterminate) = modal_progress_metrics(eng.install_progress);
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(eng.installing.then(|| {
                                ProgressCircle::new(ElementId::Name(
                                    format!("new-proj-eng-circle-{}", eng.engine_id).into(),
                                ))
                                .xsmall()
                                .loading(indeterminate)
                                .value(pct)
                                .color(cx.theme().primary)
                            }))
                            .child(
                                Button::new(ElementId::Name(
                                    format!("new-project-install-{}", eng.engine_id).into(),
                                ))
                                .primary()
                                .xsmall()
                                .label(if eng.installing {
                                    "Installing…".to_owned()
                                } else {
                                    format!("Download {}", eng.engine_id)
                                })
                                .on_click(move |_, win, app| {
                                    install_cb(eng_id_install.clone(), win, app);
                                }),
                            )
                    }));

                let dropdown_menu = eng.dropdown_open.then(|| {
                    let mut menu = div()
                        .w_full()
                        .v_flex()
                        .gap_0p5()
                        .p_1()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background);

                    for ver in &eng.installed_versions {
                        let e_id = eng.engine_id.to_owned();
                        let v_owned = ver.clone();
                        let sel_cb = Rc::clone(&on_select_version);
                        let is_sel = eng
                            .active_version
                            .as_deref()
                            .is_some_and(|a| a.starts_with(ver.as_str()));
                        menu = menu.child(
                            div()
                                .id(ElementId::Name(
                                    format!("new-proj-eng-ver-{}-{ver}", eng.engine_id).into(),
                                ))
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(move |_, win, app| {
                                    sel_cb(e_id.clone(), v_owned.clone(), win, app);
                                })
                                .child(ver.clone())
                                .children(is_sel.then(|| {
                                    Icon::new(IconName::Check)
                                        .xsmall()
                                        .text_color(cx.theme().primary)
                                })),
                        );
                    }

                    let downloadable: Vec<&String> = eng
                        .available_versions
                        .iter()
                        .filter(|v| !eng.installed_versions.contains(*v))
                        .collect();
                    if downloadable.is_empty() {
                        menu = menu.child(
                            div()
                                .id(ElementId::Name(
                                    format!("new-proj-eng-dl-{}", eng.engine_id).into(),
                                ))
                                .w_full()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .text_xs()
                                .text_color(cx.theme().primary)
                                .cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(move |_, win, app| {
                                    dl_cb(eng_id_dl.clone(), win, app);
                                })
                                .child(Icon::new(LucideIcon::Download).xsmall())
                                .child(format!("Download latest {}…", eng.engine_id)),
                        );
                    } else {
                        for ver in downloadable {
                            let e_id = eng.engine_id.to_owned();
                            let v_owned = ver.clone();
                            let iv_cb = Rc::clone(&on_install_version);
                            menu = menu.child(
                                div()
                                    .id(ElementId::Name(
                                        format!("new-proj-eng-dl-{}-{ver}", eng.engine_id).into(),
                                    ))
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2()
                                    .py_1()
                                    .rounded(cx.theme().radius)
                                    .text_xs()
                                    .text_color(cx.theme().primary)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(cx.theme().secondary))
                                    .on_click(move |_, win, app| {
                                        iv_cb(e_id.clone(), v_owned.clone(), win, app);
                                    })
                                    .child(Icon::new(LucideIcon::Download).xsmall())
                                    .child(format!("Download {} {ver}", eng.engine_id)),
                            );
                        }
                    }
                    menu = menu.child(
                            div()
                                .id(ElementId::Name(
                                    format!("new-proj-eng-disk-{}", eng.engine_id).into(),
                                ))
                                .w_full()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .cursor_pointer()
                                .hover(|s| s.bg(cx.theme().secondary))
                                .on_click(move |_, win, app| {
                                    browse_cb(eng_id_browse.clone(), win, app);
                                })
                                .child(Icon::new(LucideIcon::FolderOpen).xsmall())
                                .child("Add from disk…"),
                        );

                    menu
                });

                col = col.child(
                    div()
                        .w_full()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Engine / SDK ({})", eng.engine_id)),
                        )
                        .child(selector_row)
                        .children(eng.installing.then(|| {
                            let (pct, indeterminate) =
                                modal_progress_metrics(eng.install_progress);
                            Progress::new(ElementId::Name(
                                format!("new-proj-eng-bar-{}", eng.engine_id).into(),
                            ))
                            .xsmall()
                            .loading(indeterminate)
                            .value(pct)
                            .color(cx.theme().primary)
                        }))
                        .children(dropdown_menu),
                );
            }
            col
        }))
        .when(supports_architecture, |el| {
            let modes = [
                (ProjectArchitecture::Native, "new-proj-arch-native", "Native"),
                (ProjectArchitecture::Dual, "new-proj-arch-dual", "Dual (MD + Engine)"),
                (ProjectArchitecture::Hybrid, "new-proj-arch-hybrid", "Hybrid"),
            ];
            let mut row = div().w_full().h_flex().items_center().gap_1p5();
            for (arch, btn_id, label) in modes {
                let is_active = state.architecture == arch;
                let cb = Rc::clone(&on_select_arch);
                let btn = Button::new(btn_id).xsmall().label(label);
                let btn = if is_active { btn.primary() } else { btn.outline() };
                row = row.child(btn.on_click(move |_, win, app| {
                    cb(arch, win, app);
                }));
            }
            el.child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().muted_foreground)
                            .child("Architecture"),
                    )
                    .child(row),
            )
        })
        .child(
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(labels.preview_label.clone()),
                )
                .child(render_template_tree(&selected_files, cx)),
        )
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .child(labels.init_git_label.clone()),
                )
                .child(
                    Switch::new("new-project-init-git")
                        .checked(state.init_git)
                        .on_click(actions.toggle_git),
                ),
        )
        .children(state.error.map(|msg| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(SharedString::from(msg.to_owned()))
        }));

    div()
        .id("new-project-backdrop")
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(cx.theme().background.opacity(0.65))
        .on_key_down(actions.on_key_down)
        .on_click(move |ev, window, cx| on_close_bg(ev, window, cx))
        .child(
            div()
                .id("new-project-surface")
                .w(px(680.0))
                .v_flex()
                .gap_3()
                .p_5()
                .bg(cx.theme().popover)
                .border_1()
                .border_color(cx.theme().border)
                .rounded(cx.theme().radius_lg)
                .shadow_lg()
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(labels.title.clone()),
                        )
                        .child(
                            Button::new("new-project-close")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .on_click(move |ev, window, cx| on_close_x(ev, window, cx)),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_start()
                        .gap_4()
                        .child(left_list)
                        .child(right_pane),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .pt_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            Button::new("new-project-cancel")
                                .ghost()
                                .small()
                                .label(labels.cancel_label.clone())
                                .on_click(move |ev, window, cx| on_close_btn(ev, window, cx)),
                        )
                        .child(
                            Button::new("new-project-create")
                                .primary()
                                .small()
                                .label(labels.create_label.clone())
                                .on_click(actions.create),
                        ),
                ),
        )
}
