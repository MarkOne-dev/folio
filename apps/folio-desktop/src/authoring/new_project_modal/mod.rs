//! JetBrains-style "New Project" modal backed by `folio_authoring::workspace::TemplateRegistry`.

mod engine_selector;
mod tree_preview;

use std::path::Path;
use std::rc::Rc;

use folio_authoring::workspace::{
    DocumentLanguage, ProjectArchitecture, ProjectLayout, StylePreset, TemplateRegistry,
    generate_preset_project_files, generate_project_files,
};
use gpui_kit::prelude::FluentBuilder as _;
use folio_extensions::infrastructure::engine_registry::EngineInstallProgress;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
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
    /// Installs `engine_id` via the host OS package manager in the bottom terminal.
    pub install_system: EngineActionCb,
}

/// Callback type for selecting a project architecture in New Project.
pub type ProjectArchitectureCb = Box<dyn Fn(ProjectArchitecture, &mut Window, &mut App) + 'static>;
/// Callback type for selecting a style preset by ID.
pub type StylePresetCb = Box<dyn Fn(String, &mut Window, &mut App) + 'static>;
/// Callback type for selecting a document language.
pub type DocumentLanguageCb = Box<dyn Fn(DocumentLanguage, &mut Window, &mut App) + 'static>;
/// Callback type for selecting a project folder layout.
pub type ProjectLayoutCb = Box<dyn Fn(ProjectLayout, &mut Window, &mut App) + 'static>;

/// Event callbacks wired from `FolioShell` into the modal.
pub struct NewProjectActions<S, B, Cr, Cl, K, G> {
    /// Invoked when the user picks a template item by ID.
    pub select_template: S,
    /// Invoked when the user switches project architecture (`Native`, `Dual`, `Hybrid`).
    pub select_architecture: ProjectArchitectureCb,
    /// Invoked when the user picks a style preset (`APA 7`, `IEEE`, `Clean Report`, `Minimal`).
    pub select_preset: StylePresetCb,
    /// Invoked when the user picks a primary document language (`es`, `en`).
    pub select_language: DocumentLanguageCb,
    /// Invoked when the user picks a project layout (`Academic`, `Simple`).
    pub select_layout: ProjectLayoutCb,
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
    /// Available Style Packs discovered from `~/.folio/styles`.
    pub style_packs: &'a [StylePreset],
    /// Selected style preset ID.
    pub selected_preset_id: &'a str,
    /// Selected primary document language (`es`, `en`).
    pub language: DocumentLanguage,
    /// Selected folder layout (`Academic`, `Simple`).
    pub layout: ProjectLayout,
    /// Extra catalog/installed engines that have no dedicated built-in template.
    pub extra_engines: &'a [EngineProjectChoice],
    /// Whether `git init` will run after scaffolding.
    pub init_git: bool,
    /// Optional validation/creation error shown inline.
    pub error: Option<&'a str>,
    /// External engine toolchains required by the selected template.
    pub required_engines: &'a [RequiredEngineStatus<'a>],
}

use tree_preview::{render_template_tree, template_icon};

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
    let on_install_system = Rc::new(actions.engine.install_system);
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
    let supports_architecture = false;
    let effective_arch = if supports_architecture {
        state.architecture
    } else {
        ProjectArchitecture::Native
    };
    let active_preset = state
        .style_packs
        .iter()
        .find(|p| p.id == state.selected_preset_id)
        .or_else(|| state.style_packs.first())
        .cloned()
        .unwrap_or_else(|| StylePreset {
            id: "default".to_owned(),
            label: "Default".to_owned(),
            style_typ_source: None,
            paper: "a4".to_owned(),
            margin: "normal".to_owned(),
        });
    let is_typst_pandoc = state.selected_template_id == "hybrid";
    let (selected_files, _) = if is_typst_pandoc {
        let preview_name = if state.name_value.trim().is_empty() {
            "my-report"
        } else {
            state.name_value.trim()
        };
        generate_preset_project_files(preview_name, &active_preset, state.language, state.layout)
    } else {
        generate_project_files(
            state.selected_template_id,
            &selected_engine_name,
            effective_arch,
            state.name_value.trim(),
            registry,
        )
    };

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
                .child("Engine / Format"),
        );

    for tpl in templates
        .iter()
        .filter(|tpl| !matches!(tpl.id(), "dual" | "hybrid"))
    {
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
        .children(engine_selector::render_required_engines_section(
            state.required_engines,
            &on_toggle_dropdown,
            &on_select_version,
            &on_install_engine,
            &on_install_version,
            &on_browse_engine,
            &on_install_system,
            cx,
        ))
        .when(is_typst_pandoc, |el| {
            let selected_pack_idx = state
                .style_packs
                .iter()
                .position(|p| p.id == active_preset.id)
                .unwrap_or(0);
            let pack_ids: Vec<String> = state.style_packs.iter().map(|p| p.id.clone()).collect();
            let cb_preset = Rc::new(actions.select_preset);
            let mut preset_tabs = TabBar::new("new-proj-preset-tabs")
                .pill()
                .selected_index(selected_pack_idx)
                .on_click(move |idx: &usize, win, app| {
                    if let Some(id) = pack_ids.get(*idx) {
                        cb_preset(id.clone(), win, app);
                    }
                });
            for preset in state.style_packs {
                preset_tabs = preset_tabs.child(Tab::new().label(preset.label.clone()));
            }

            let lang_idx = DocumentLanguage::ALL
                .iter()
                .position(|l| *l == state.language)
                .unwrap_or(0);
            let cb_lang = Rc::new(actions.select_language);
            let mut lang_tabs = TabBar::new("new-proj-lang-tabs")
                .pill()
                .selected_index(lang_idx)
                .on_click(move |idx: &usize, win, app| {
                    if let Some(&lang) = DocumentLanguage::ALL.get(*idx) {
                        cb_lang(lang, win, app);
                    }
                });
            for lang in DocumentLanguage::ALL {
                lang_tabs = lang_tabs.child(Tab::new().label(lang.label()));
            }

            let layout_idx = ProjectLayout::ALL
                .iter()
                .position(|l| *l == state.layout)
                .unwrap_or(0);
            let cb_layout = Rc::new(actions.select_layout);
            let mut layout_tabs = TabBar::new("new-proj-layout-tabs")
                .pill()
                .selected_index(layout_idx)
                .on_click(move |idx: &usize, win, app| {
                    if let Some(&layout) = ProjectLayout::ALL.get(*idx) {
                        cb_layout(layout, win, app);
                    }
                });
            for layout in ProjectLayout::ALL {
                layout_tabs = layout_tabs.child(Tab::new().label(layout.label()));
            }

            el.child(
                div()
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Style Preset"),
                            )
                            .child(preset_tabs),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Language"),
                                    )
                                    .child(lang_tabs),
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
                                            .child("Structure"),
                                    )
                                    .child(layout_tabs),
                            ),
                    ),
            )
        })
        .when(supports_architecture, |el| {
            let selected_arch_idx = match state.architecture {
                ProjectArchitecture::Native => 0,
                ProjectArchitecture::Dual => 1,
                ProjectArchitecture::Hybrid => 2,
            };
            let cb = Rc::clone(&on_select_arch);
            let arch_tabs = TabBar::new("new-proj-arch-tabs")
                .pill()
                .selected_index(selected_arch_idx)
                .on_click(move |idx: &usize, win, app| {
                    let arch = match *idx {
                        0 => ProjectArchitecture::Native,
                        1 => ProjectArchitecture::Dual,
                        _ => ProjectArchitecture::Hybrid,
                    };
                    cb(arch, win, app);
                })
                .child(Tab::new().label("Native"))
                .child(Tab::new().label("Dual (MD + Engine)"))
                .child(Tab::new().label("Hybrid"));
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
                    .child(arch_tabs),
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
