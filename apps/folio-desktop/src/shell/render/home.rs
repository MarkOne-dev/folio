use super::*;
use std::path::Path;
use crate::shell::HomeSection;
use crate::shell::chrome::render_custom_window_controls;
use folio_authoring::workspace::{DocumentLanguage, ProjectLayout, StylePreset};
use folio_settings::i18n::locales::keys;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::badge::Badge;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::list::ListItem;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::gpui::{ClickEvent, Focusable as _, PathPromptOptions, WindowControlArea};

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
        let language = if self.locale == UiLocale::Spanish {
            DocumentLanguage::Es
        } else {
            DocumentLanguage::En
        };

        match folio_authoring::workspace::scaffold_preset_project(
            &base_dir,
            &project_name,
            &preset,
            language,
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

    pub(crate) fn attach_home_file_dialog(cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Attach files")),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |shell, cx| {
                    for path in paths {
                        if path.is_file() && !shell.agent_panel.attached_files.contains(&path) {
                            shell.agent_panel.attached_files.push(path);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_home_view(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let nav_projects = self.t(&LocalizedMessage::new(keys::HOME_NAV_PROJECTS));
        let nav_styles = self.t(&LocalizedMessage::new(keys::HOME_NAV_STYLES));
        let nav_agents = self.t(&LocalizedMessage::new(keys::HOME_NAV_AGENTS));
        let nav_whats_new = self.t(&LocalizedMessage::new(keys::HOME_NAV_WHATS_NEW));
        let nav_settings = self.t(&LocalizedMessage::new(keys::HOME_NAV_SETTINGS));

        let sidebar = div()
            .w(px(236.0))
            .h_full()
            .flex_shrink_0()
            .bg(cx.theme().sidebar)
            .p_3()
            .v_flex()
            .justify_between()
            .child(
                div()
                    .v_flex()
                    .gap_4()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .px_2()
                            .pt_1()
                            .child(
                                Button::new("home-brand-reset")
                                    .ghost()
                                    .small()
                                    .label("Folio")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.home_section = HomeSection::Compose;
                                        this.home_agent_picker_open = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("home-command-palette")
                                    .ghost()
                                    .xsmall()
                                    .label("Ctrl+K")
                                    .tooltip("Command Palette")
                                    .on_click(cx.listener(Self::open_palette)),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                ListItem::new("home-nav-projects")
                                    .rounded(cx.theme().radius)
                                    .selected(self.home_section == HomeSection::Projects)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.home_section = HomeSection::Projects;
                                        this.home_agent_picker_open = false;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(Icon::new(IconName::FolderOpen).small())
                                            .child(nav_projects),
                                    ),
                            )
                            .child(
                                ListItem::new("home-nav-styles")
                                    .rounded(cx.theme().radius)
                                    .selected(self.home_section == HomeSection::Styles)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.home_section = HomeSection::Styles;
                                        this.home_agent_picker_open = false;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(Icon::new(IconName::Copy).small())
                                            .child(nav_styles),
                                    ),
                            )
                            .child(
                                ListItem::new("home-nav-agents")
                                    .rounded(cx.theme().radius)
                                    .selected(self.home_section == HomeSection::Agents)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.home_section = HomeSection::Agents;
                                        this.home_agent_picker_open = false;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(Icon::new(IconName::Settings).small())
                                            .child(nav_agents),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        ListItem::new("home-nav-whats-new")
                            .rounded(cx.theme().radius)
                            .selected(self.home_whats_new_open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.home_whats_new_open = !this.home_whats_new_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .h_flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(Icon::new(IconName::ArrowUp).small())
                                            .child(nav_whats_new),
                                    )
                                    .child(Badge::new().count(1)),
                            ),
                    )
                    .child(
                        ListItem::new("home-nav-settings")
                            .rounded(cx.theme().radius)
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.toggle_settings(&ClickEvent::default(), win, cx);
                            }))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2p5()
                                    .child(Icon::new(IconName::Settings).small())
                                    .child(nav_settings),
                            ),
                    ),
            );

        let window_controls_bar = div()
            .w_full()
            .h(px(38.0))
            .px_3()
            .h_flex()
            .items_center()
            .justify_between()
            .window_control_area(WindowControlArea::Drag)
            .child(div().when(self.home_section != HomeSection::Compose, |el| {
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
            }))
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(render_custom_window_controls(window, false, cx))
            });

        let body = match self.home_section {
            HomeSection::Compose => self.render_home_compose(window, cx).into_any_element(),
            HomeSection::Projects => self.render_home_projects(cx).into_any_element(),
            HomeSection::Styles => self.render_home_styles(cx).into_any_element(),
            HomeSection::Agents => self.render_home_agents(cx).into_any_element(),
        };

        let whats_new_overlay = self.home_whats_new_open.then(|| {
            div()
                .id("home-whats-new-overlay")
                .absolute()
                .inset_0()
                .bg(cx.theme().background.opacity(0.72))
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.home_whats_new_open = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("home-whats-new-card")
                        .w(px(460.0))
                        .max_w_full()
                        .v_flex()
                        .gap_3()
                        .p_5()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .shadow_lg()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(format!(
                                            "{} · v{}",
                                            self.t(&LocalizedMessage::new(keys::HOME_NAV_WHATS_NEW)),
                                            env!("CARGO_PKG_VERSION")
                                        )),
                                )
                                .child(
                                    Button::new("home-whats-new-close")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.home_whats_new_open = false;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("Agent-first start screen, Typst + Pandoc workflow, Style Packs, Fontsource directory, and full Linux/macOS/Windows support."),
                        ),
                )
        });

        div()
            .size_full()
            .h_flex()
            .bg(cx.theme().sidebar)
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
                        .overflow_hidden()
                        .child(window_controls_bar)
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .flex()
                                .items_center()
                                .justify_center()
                                .px_8()
                                .py_6()
                                .child(body),
                        )
                        .children(whats_new_overlay),
                ),
            )
    }

    #[expect(clippy::too_many_lines)]
    fn render_home_compose(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hero_title = self.t(&LocalizedMessage::new(keys::HOME_HERO_TITLE));
        let hero_subtitle = self.t(&LocalizedMessage::new(keys::HOME_HERO_SUBTITLE));
        let open_folder_title = self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER));
        let open_folder_desc = self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER_DESC));
        let new_project_title = self.t(&LocalizedMessage::new(keys::HOME_QUICK_NEW_PROJECT));
        let new_project_desc = self.t(&LocalizedMessage::new(keys::HOME_QUICK_NEW_PROJECT_DESC));
        let typst_note = self.t(&LocalizedMessage::new(keys::HOME_TYPST_INCLUDED));

        let composer_focused = self
            .agent_prompt_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let can_send = !self.agent_prompt_input.read(cx).value().trim().is_empty()
            || !self.agent_panel.attached_files.is_empty();
        let active_agent_label: SharedString = self
            .agent_panel
            .threads
            .get(self.agent_panel.active_thread)
            .map_or_else(|| "Agent".to_owned(), |t| t.title.clone())
            .into();

        let attachments = (!self.agent_panel.attached_files.is_empty()).then(|| {
            div()
                .w_full()
                .h_flex()
                .flex_wrap()
                .gap_1p5()
                .children(
                    self.agent_panel
                        .attached_files
                        .iter()
                        .enumerate()
                        .map(|(ix, path)| {
                            let label = path.file_name().map_or_else(
                                || path.to_string_lossy().into_owned(),
                                |n| n.to_string_lossy().into_owned(),
                            );
                            Button::new(("home-attached-chip", ix))
                                .outline()
                                .xsmall()
                                .label(label)
                                .icon(IconName::Close)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if ix < this.agent_panel.attached_files.len() {
                                        this.agent_panel.attached_files.remove(ix);
                                        cx.notify();
                                    }
                                }))
                        }),
                )
        });

        let agent_picker_popover = self.home_agent_picker_open.then(|| {
            div()
                .id("home-agent-picker-menu")
                .mt_1()
                .w_full()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .p_1()
                .shadow_md()
                .v_flex()
                .gap_0p5()
                .children(self.agent_panel.threads.iter().enumerate().map(|(ix, thread)| {
                    let active = self.agent_panel.active_thread == ix;
                    ListItem::new(("home-agent-opt", ix))
                        .rounded(cx.theme().radius)
                        .selected(active)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.agent_panel.active_thread = ix;
                            this.home_agent_picker_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(thread.title.clone())
                                .when(active, |el| el.child(Icon::new(IconName::Check).xsmall())),
                        )
                }))
        });

        let composer = div()
            .w_full()
            .v_flex()
            .gap_1()
            .child(
                div()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if composer_focused {
                        cx.theme().ring
                    } else {
                        cx.theme().border
                    })
                    .bg(cx.theme().background)
                    .p_3()
                    .v_flex()
                    .gap_2()
                    .shadow_sm()
                    .child(
                        div()
                            .w_full()
                            .min_h(px(64.0))
                            .max_h(px(180.0))
                            .child(Textarea::new(&self.agent_prompt_input).appearance(false)),
                    )
                    .children(attachments)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Button::new("home-composer-attach")
                                    .ghost()
                                    .small()
                                    .icon(IconName::Plus)
                                    .tooltip("Attach files")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        Self::attach_home_file_dialog(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Button::new("home-composer-agent")
                                            .ghost()
                                            .small()
                                            .label(active_agent_label)
                                            .icon(IconName::ChevronDown)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.home_agent_picker_open =
                                                    !this.home_agent_picker_open;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("home-composer-send")
                                            .primary()
                                            .small()
                                            .icon(IconName::ArrowUp)
                                            .disabled(!can_send)
                                            .on_click(cx.listener(|this, _, win, cx| {
                                                this.submit_home_prompt(win, cx);
                                            })),
                                    ),
                            ),
                    ),
            )
            .children(agent_picker_popover);

        let quick_actions = div()
            .w_full()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted.opacity(0.35))
            .overflow_hidden()
            .v_flex()
            .children(self.available_style_packs.iter().take(2).map(|preset| {
                let preset_id = preset.id.clone();
                let preset_label = preset.label.clone();
                let lang = if self.locale == UiLocale::Spanish {
                    DocumentLanguage::Es
                } else {
                    DocumentLanguage::En
                };
                ListItem::new(SharedString::from(format!("home-preset-{preset_id}")))
                    .py_2p5()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .on_click(cx.listener(move |this, _, win, cx| {
                        this.open_home_style_pack(&preset_id, lang, win, cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(Icon::new(IconName::Plus).small())
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(preset_label),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(format!(
                                                        "{} · {}",
                                                        preset.paper.to_uppercase(),
                                                        preset.margin
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                Icon::new(IconName::ChevronRight)
                                    .small()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
            }))
            .child(
                ListItem::new("home-quick-new-project")
                    .py_2p5()
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .on_click(cx.listener(Self::open_new_project_modal))
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(Icon::new(IconName::Settings).small())
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(new_project_title),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(new_project_desc),
                                            ),
                                    ),
                            )
                            .child(
                                Icon::new(IconName::ChevronRight)
                                    .small()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(
                ListItem::new("home-quick-open-folder")
                    .py_2p5()
                    .px_3()
                    .on_click(cx.listener(Self::prompt_open_folder))
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(Icon::new(IconName::FolderOpen).small())
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(open_folder_title),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(open_folder_desc),
                                            ),
                                    ),
                            )
                            .child(
                                Icon::new(IconName::ChevronRight)
                                    .small()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            );

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .items_center()
            .gap_6()
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(hero_title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .text_center()
                            .child(hero_subtitle),
                    ),
            )
            .child(composer)
            .child(quick_actions)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(cx.theme().success),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(typst_note),
                    ),
            )
    }

    #[expect(clippy::too_many_lines)]
    fn render_home_projects(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::HOME_NAV_PROJECTS));
        let empty = self.t(&LocalizedMessage::new(keys::HOME_PROJECTS_EMPTY));
        let open_label = self.t(&LocalizedMessage::new(keys::HOME_QUICK_OPEN_FOLDER));
        let new_label = self.t(&LocalizedMessage::new(keys::HOME_QUICK_NEW_PROJECT));
        let recents = self.config.general.recent_workspaces.clone();

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .gap_4()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(title),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("home-projects-open")
                                    .outline()
                                    .small()
                                    .icon(IconName::FolderOpen)
                                    .label(open_label)
                                    .on_click(cx.listener(Self::prompt_open_folder)),
                            )
                            .child(
                                Button::new("home-projects-new")
                                    .primary()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label(new_label)
                                    .on_click(cx.listener(Self::open_new_project_modal)),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .v_flex()
                    .when(recents.is_empty(), |el| {
                        el.child(
                            div()
                                .p_6()
                                .text_sm()
                                .text_center()
                                .text_color(cx.theme().muted_foreground)
                                .child(empty),
                        )
                    })
                    .children(recents.into_iter().enumerate().map(|(ix, path)| {
                        let name = path.file_name().map_or_else(
                            || path.to_string_lossy().into_owned(),
                            |n| n.to_string_lossy().into_owned(),
                        );
                        let full = path.display().to_string();
                        ListItem::new(("home-recent-project", ix))
                            .py_2p5()
                            .px_3()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .on_click(cx.listener(move |this, _, win, cx| {
                                this.load_workspace(&path, win, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(name),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(full),
                                            ),
                                    )
                                    .child(Icon::new(IconName::ChevronRight).small()),
                            )
                    })),
            )
    }

    fn render_home_styles(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::HOME_NAV_STYLES));
        let presets = self.available_style_packs.clone();
        let lang = if self.locale == UiLocale::Spanish {
            DocumentLanguage::Es
        } else {
            DocumentLanguage::En
        };

        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .gap_4()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(title),
                    )
                    .child(
                        Button::new("home-styles-settings")
                            .outline()
                            .small()
                            .label(self.t(&LocalizedMessage::new(keys::HOME_NAV_SETTINGS)))
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.settings_category = SettingsCategory::Appearance;
                                this.toggle_settings(&ClickEvent::default(), win, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .v_flex()
                    .children(presets.into_iter().map(|preset| {
                        let pid = preset.id.clone();
                        ListItem::new(SharedString::from(format!("home-style-{pid}")))
                            .py_2p5()
                            .px_3()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .on_click(cx.listener(move |this, _, win, cx| {
                                this.open_home_style_pack(&pid, lang, win, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(preset.label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(format!(
                                                        "{} · {}",
                                                        preset.paper.to_uppercase(),
                                                        preset.margin
                                                    )),
                                            ),
                                    )
                                    .child(Icon::new(IconName::ChevronRight).small()),
                            )
                    })),
            )
    }

    fn render_home_agents(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::HOME_NAV_AGENTS));
        div()
            .w_full()
            .max_w(px(640.0))
            .v_flex()
            .gap_4()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(title),
                    )
                    .child(
                        Button::new("home-agents-settings")
                            .outline()
                            .small()
                            .icon(IconName::Settings)
                            .label(self.t(&LocalizedMessage::new(keys::HOME_NAV_SETTINGS)))
                            .on_click(cx.listener(|this, _, win, cx| {
                                this.settings_category = SettingsCategory::Agent;
                                this.toggle_settings(&ClickEvent::default(), win, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .v_flex()
                    .children(self.agent_panel.threads.iter().enumerate().map(|(ix, thread)| {
                        let active = self.agent_panel.active_thread == ix;
                        ListItem::new(("home-agent-row", ix))
                            .py_2p5()
                            .px_3()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .selected(active)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.agent_panel.active_thread = ix;
                                this.home_section = HomeSection::Compose;
                                cx.notify();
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
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(thread.title.clone()),
                                    )
                                    .when(active, |el| el.child(Icon::new(IconName::Check).small())),
                            )
                    })),
            )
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
