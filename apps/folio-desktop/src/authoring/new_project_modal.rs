//! Compact Zed-style "New Project" modal backed by `folio_authoring::workspace::TemplateRegistry`.

use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use folio_authoring::workspace::{TemplateFile, TemplateRegistry};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::spinner::Spinner;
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
    /// Template cards section label.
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

/// Event callbacks wired from `FolioShell` into the modal.
pub struct NewProjectActions<S, B, Cr, Cl, K, G, Ie> {
    /// Invoked when the user picks a template card by ID.
    pub select_template: S,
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
    /// Invoked when clicking "Install <Engine>" inside the modal.
    pub install_engine: Ie,
}

/// Status of a single external engine required by the selected template.
pub struct RequiredEngineStatus<'a> {
    /// Engine identifier (`"typst"`, `"tectonic"`, `"pandoc"`).
    pub engine_id: &'a str,
    /// Installed version string, or `None` if missing.
    pub installed_version: Option<String>,
    /// Whether this engine is currently installing.
    pub installing: bool,
}

/// Snapshot of modal state needed for rendering.
pub struct NewProjectViewState<'a> {
    /// Project name text input entity.
    pub name_input: &'a Entity<InputState>,
    /// Current typed project name.
    pub name_value: &'a str,
    /// Destination parent directory.
    pub parent_dir: &'a Path,
    /// Active selected template ID.
    pub selected_template_id: &'a str,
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

fn render_template_tree(files: &[TemplateFile], cx: &App) -> impl IntoElement {
    let mut root = TreeNode::default();
    for file in files {
        root.insert(file.path);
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
        .max_h(px(176.0))
        .overflow_y_scroll()
        .p_2p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(list)
}

/// Renders the New Project dialog overlay with a `2x2` template grid and live tree preview.
// Declarative layout for modal header, inputs, 2x2 template grid, preview tree, and actions.
#[expect(clippy::too_many_lines)]
pub fn render_new_project_modal<S, B, Cr, Cl, K, G, Ie>(
    registry: &TemplateRegistry,
    state: &NewProjectViewState<'_>,
    labels: &NewProjectLabels,
    actions: NewProjectActions<S, B, Cr, Cl, K, G, Ie>,
    cx: &App,
) -> impl IntoElement
where
    S: Fn(String, &mut Window, &mut App) + 'static,
    B: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    Cr: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    Cl: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    G: Fn(&bool, &mut Window, &mut App) + 'static,
    Ie: Fn(String, &mut Window, &mut App) + 'static,
{
    let on_select = Rc::new(actions.select_template);
    let on_install_engine = Rc::new(actions.install_engine);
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

    let selected_files = registry
        .find(state.selected_template_id)
        .map_or_else(Vec::new, |t| t.files(state.name_value.trim()));

    let templates = registry.all();
    let mut row_top = div().w_full().h_flex().gap_2();
    let mut row_bottom = div().w_full().h_flex().gap_2();

    for (idx, tpl) in templates.iter().enumerate() {
        let tpl_id = tpl.id().to_owned();
        let active = tpl.id() == state.selected_template_id;
        let on_pick = Rc::clone(&on_select);
        let card = div()
            .id(ElementId::Name(format!("new-proj-tpl:{tpl_id}").into()))
            .flex_1()
            .min_w_0()
            .v_flex()
            .gap_0p5()
            .p_2p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if active {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .bg(if active {
                cx.theme().secondary
            } else {
                cx.theme().background
            })
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .on_click(move |_, window, cx| {
                on_pick(tpl_id.clone(), window, cx);
            })
            .child(
                div()
                    .text_sm()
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
            );
        if idx < 3 {
            row_top = row_top.child(card);
        } else {
            row_bottom = row_bottom.child(card);
        }
    }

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
                .w(px(540.0))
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
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.name_label.clone()),
                        )
                        .child(Input::new(state.name_input))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(SharedString::from(full_preview_path)),
                        ),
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
                                        .child(SharedString::from(
                                            state.parent_dir.display().to_string(),
                                        )),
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
                .child(
                    div()
                        .v_flex()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.template_label.clone()),
                        )
                        .child(row_top)
                        .child(row_bottom),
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
                                .child(labels.preview_label.clone()),
                        )
                        .child(render_template_tree(&selected_files, cx)),
                )
                .children((!state.required_engines.is_empty()).then(|| {
                    let mut col = div().w_full().v_flex().gap_1p5();
                    for eng in state.required_engines {
                        let is_ready = eng.installed_version.is_some();
                        let eng_id = eng.engine_id.to_owned();
                        let install_cb = Rc::clone(&on_install_engine);
                        col = col.child(
                            div()
                                .w_full()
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
                                .bg(cx.theme().secondary)
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .text_xs()
                                        .text_color(if is_ready {
                                            cx.theme().success
                                        } else {
                                            cx.theme().warning
                                        })
                                        .child(if let Some(ver) = &eng.installed_version {
                                            format!("● Engine ready: {} ({ver})", eng.engine_id)
                                        } else {
                                            format!("○ {} engine is not installed", eng.engine_id)
                                        }),
                                )
                                .children((!is_ready).then(|| {
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .children(eng.installing.then(|| {
                                            Spinner::new().xsmall().color(cx.theme().primary)
                                        }))
                                        .child(
                                            Button::new(ElementId::Name(
                                                format!("new-project-install-{}", eng.engine_id)
                                                    .into(),
                                            ))
                                            .primary()
                                            .xsmall()
                                            .label(if eng.installing {
                                                "Installing…".to_owned()
                                            } else {
                                                format!("Install {}", eng.engine_id)
                                            })
                                            .on_click(move |_, win, app| {
                                                install_cb(eng_id.clone(), win, app);
                                            }),
                                        )
                                })),
                        );
                    }
                    col
                }))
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
                }))
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .pt_1()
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
