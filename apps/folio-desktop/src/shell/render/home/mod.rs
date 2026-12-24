mod compose;
mod sections;
mod sidebar;

use std::path::Path;

use super::*;
use crate::shell::HomeSection;
use crate::shell::chrome::render_custom_window_controls;
use folio_agent::infrastructure::threads::ThreadKind;
use folio_authoring::workspace::{DocumentLanguage, ProjectLayout, StylePreset};
use folio_vcs::{GitCliProvider, VcsProvider as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::gpui::{ClickEvent, MouseButton, WindowControlArea};

pub(super) struct HomeAgentOption {
    pub kind: ThreadKind,
    pub label: String,
    pub badge: &'static str,
}

impl FolioShell {
    pub(crate) fn submit_home_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt_text = self.agent_prompt_input.read(cx).value().trim().to_owned();
        if prompt_text.is_empty() && self.agent_panel.attached_files.is_empty() {
            return;
        }
        if self.workspace.is_some() {
            self.agent_panel.open = true;
            self.send_agent_prompt(window, cx);
            return;
        }
        if let Some(selected_root) = self.home_selected_project.clone() {
            self.load_workspace(&selected_root, window, cx);
            self.agent_panel.open = true;
            self.send_agent_prompt(window, cx);
            return;
        }

        let slug = slugify_prompt_project(&prompt_text);
        let base_dir = self.new_project_parent_dir.clone();
        let project_name = unique_project_dir_name(&base_dir, &slug);
        let preset = self.available_style_packs.first().cloned().unwrap_or_else(|| StylePreset {
            id: "default".to_owned(),
            label: "Default".to_owned(),
            style_typ_source: None,
            paper: "a4".to_owned(),
            margin: "normal".to_owned(),
        });

        match folio_authoring::workspace::scaffold_preset_project(
            &base_dir,
            &project_name,
            &preset,
            self.default_document_language(),
            ProjectLayout::Academic,
            true,
        ) {
            Ok(result) => {
                self.load_workspace(&result.root, window, cx);
                self.open_document_path(&result.entry_file, window, cx);
                self.agent_panel.open = true;
                self.send_agent_prompt(window, cx);
            }
            Err(err) => {
                self.status_error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    pub(crate) fn select_home_project(
        &mut self,
        project: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.home_project_branches = project
            .as_deref()
            .and_then(|root| GitCliProvider::new().list_branches(root).ok())
            .unwrap_or_default();
        self.home_selected_project = project;
        self.home_project_picker_open = false;
        self.home_branch_picker_open = false;
        cx.notify();
    }

    pub(crate) fn checkout_home_project_branch(
        &mut self,
        branch_name: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(root) = self.home_selected_project.as_deref()
            && GitCliProvider::new().checkout_branch(root, branch_name).is_ok()
        {
            self.home_project_branches = GitCliProvider::new()
                .list_branches(root)
                .unwrap_or_default();
        }
        self.home_branch_picker_open = false;
        cx.notify();
    }

    pub(crate) fn default_document_language(&self) -> DocumentLanguage {
        if self.locale == UiLocale::Spanish {
            DocumentLanguage::Es
        } else {
            DocumentLanguage::En
        }
    }

    pub(crate) fn open_home_style_pack(
        &mut self,
        preset_id: &str,
        language: DocumentLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        "hybrid".clone_into(&mut self.new_project_template_id);
        preset_id.clone_into(&mut self.new_project_preset_id);
        self.new_project_language = language;
        self.open_new_project_modal(&ClickEvent::default(), window, cx);
    }

    pub(super) fn collect_available_agent_options(&self) -> Vec<HomeAgentOption> {
        let mut options = vec![HomeAgentOption {
            kind: ThreadKind::FolioAgent,
            label: "Folio AI".to_owned(),
            badge: "Built-in",
        }];
        for agent in &self.agent_panel.acp_registry {
            if folio_extensions::infrastructure::acp_registry::resolve_installed_acp_command(
                agent,
            )
            .is_some()
            {
                options.push(HomeAgentOption {
                    kind: ThreadKind::AcpAgent {
                        id: agent.id.clone(),
                        name: agent.name.clone(),
                    },
                    label: agent.name.clone(),
                    badge: "ACP",
                });
            }
        }
        for cli in &self.agent_panel.external_agents {
            if cli.installed {
                options.push(HomeAgentOption {
                    kind: ThreadKind::ExternalAgent {
                        command: cli.command.clone(),
                        name: cli.name.clone(),
                    },
                    label: cli.name.clone(),
                    badge: "CLI",
                });
            }
        }
        options
    }

    pub(crate) fn open_home_project_in_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.is_none()
            && let Some(root) = self.home_selected_project.clone()
        {
            self.load_workspace(&root, window, cx);
        }
        if self.workspace.is_some() {
            self.editor_workspace_mode = true;
            cx.notify();
        }
    }

    pub(crate) fn render_home_view(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.home_section == HomeSection::Compose {
            self.sync_agent_scroller(cx);
        }
        let sidebar = self.render_home_sidebar(cx);
        let window_controls_bar = self.render_home_window_bar(window, cx);

        let is_compose = self.home_section == HomeSection::Compose;
        let body = match self.home_section {
            HomeSection::Compose => self.render_home_compose(cx).into_any_element(),
            HomeSection::Projects => self.render_home_projects(cx).into_any_element(),
            HomeSection::Styles => self.render_home_styles(cx).into_any_element(),
            HomeSection::Agents => self.render_home_agents(cx).into_any_element(),
        };

        div()
            .size_full()
            .h_flex()
            .bg(cx.theme().sidebar)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let closed = this.home_agent_picker_open
                        || this.home_project_picker_open
                        || this.home_branch_picker_open
                        || this.agent_panel.model_picker_open
                        || this.agent_panel.mode_picker_open
                        || this.agent_panel.mention_query.is_some()
                        || this.agent_panel.slash_query.is_some();
                    if closed {
                        this.home_agent_picker_open = false;
                        this.home_project_picker_open = false;
                        this.home_branch_picker_open = false;
                        this.agent_panel.model_picker_open = false;
                        this.agent_panel.mode_picker_open = false;
                        this.agent_panel.mention_query = None;
                        this.agent_panel.slash_query = None;
                        cx.notify();
                    }
                }),
            )
            .child(sidebar)
            .child(
                div().flex_1().h_full().p_2().child(
                    div()
                        .relative()
                        .size_full()
                        .v_flex()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .shadow_sm()
                        .child(window_controls_bar)
                        .child(if is_compose {
                            div()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .px_8()
                                .pb_5()
                                .pt_2()
                                .v_flex()
                                .items_center()
                                .child(body)
                                .into_any_element()
                        } else {
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .flex()
                                .items_center()
                                .justify_center()
                                .px_8()
                                .py_6()
                                .child(body)
                                .into_any_element()
                        })
                        .children(self.render_home_whats_new_overlay(cx)),
                ),
            )
    }

    fn render_home_window_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let has_project = self.workspace.is_some() || self.home_selected_project.is_some();
        div()
            .w_full()
            .h(px(38.0))
            .px_3()
            .h_flex()
            .items_center()
            .justify_between()
            .window_control_area(WindowControlArea::Drag)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .when(self.home_section != HomeSection::Compose, |el| {
                        el.child(
                            Button::new("home-back-compose")
                                .ghost()
                                .xsmall()
                                .icon(IconName::ChevronRight)
                                .label("Inicio")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.home_section = HomeSection::Compose;
                                    cx.notify();
                                })),
                        )
                    })
                    .when(has_project, |el| {
                        el.child(
                            Button::new("home-open-editor")
                                .outline()
                                .xsmall()
                                .icon(IconName::PanelLeft)
                                .label("Editor")
                                .on_click(cx.listener(|this, _, win, cx| {
                                    this.open_home_project_in_editor(win, cx);
                                })),
                        )
                    }),
            )
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(render_custom_window_controls(window, false, cx))
            })
    }
}

fn slugify_prompt_project(prompt: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in prompt.chars().take(48) {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 28 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        format!(
            "folio-doc-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        )
    } else {
        trimmed
    }
}

fn unique_project_dir_name(base_dir: &Path, slug: &str) -> String {
    if !base_dir.join(slug).exists() {
        return slug.to_owned();
    }
    for idx in 2..=99 {
        let candidate = format!("{slug}-{idx}");
        if !base_dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!(
        "{slug}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    )
}
