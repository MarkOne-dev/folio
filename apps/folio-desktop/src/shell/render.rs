//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

use super::*;
impl Render for FolioShell {
    #[expect(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(px(f32::from(
            self.config.general.ui_font_size_px.clamp(11, 24),
        )));
        let window_active = window.is_window_active();
        if !self.was_window_active && window_active {
            self.sync_external_changes_on_focus(window, cx);
        }
        self.flush_pending_editor_reloads(window, cx);
        self.drain_lsp_events(cx);
        if self.was_window_active
            && !window_active
            && matches!(
                self.config.editor.effective_auto_save_mode(),
                AutoSaveMode::OnWindowChange
                    | AutoSaveMode::OnFocusChange
                    | AutoSaveMode::AfterDelay
            )
        {
            self.save_all_dirty_buffers(cx);
        }
        self.was_window_active = window_active;
        let show_trust_banner = !self.trust_banner_dismissed
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| !self.is_workspace_trusted(ws.root()));
        let show_migration_banner = self.migration_banner_visible && self.workspace.is_some();
        let center_with_banner = if show_migration_banner || show_trust_banner {
            div()
                .relative()
                .size_full()
                .v_flex()
                .when(show_trust_banner, |el| {
                    el.child(Self::render_workspace_trust_banner(cx))
                })
                .when(show_migration_banner, |el| {
                    el.child(self.render_migration_banner(cx))
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.render_editor_area(window, cx)),
                )
                .children(
                    (show_migration_banner && self.migration_menu_open)
                        .then(|| self.render_migration_menu(cx)),
                )
                .into_any_element()
        } else {
            self.render_editor_area(window, cx).into_any_element()
        };

        let diagnostics_panel = (self.diagnostics_open && !self.terminal_open).then(|| {
            use crate::intelligence::diagnostics_panel::{
                DiagnosticFilterCb, DiagnosticJumpCb, DiagnosticScopeCb, DiagnosticSendCb,
                DiagnosticToggleFileCb, DiagnosticsPanelProps,
            };

            let rows: Vec<DiagnosticRow> = self
                .unified_diagnostics()
                .iter()
                .map(DiagnosticRow::from_unified)
                .collect();
            let active_doc_id = self
                .pane_tree
                .focused()
                .and_then(|id| self.pane_tree.active_tab_of(id))
                .map(|tab| tab.document_id().as_str().to_owned());

            let shell_send = cx.entity();
            let on_send: DiagnosticSendCb = std::rc::Rc::new(move |text, win, app| {
                shell_send.update(app, |this, cx| {
                    this.send_diagnostics_to_active_agent(&text, win, cx);
                });
            });
            let shell_jump = cx.entity();
            let on_jump: DiagnosticJumpCb = std::rc::Rc::new(move |doc_id, line, col, win, app| {
                shell_jump.update(app, |this, cx| {
                    this.jump_to_diagnostic(doc_id, line, col, win, cx);
                });
            });
            let shell_filter = cx.entity();
            let on_filter: DiagnosticFilterCb = std::rc::Rc::new(move |filter, _, app| {
                shell_filter.update(app, |this, cx| {
                    this.set_diagnostics_filter(filter, cx);
                });
            });
            let shell_scope = cx.entity();
            let on_toggle_active_file: DiagnosticScopeCb = std::rc::Rc::new(move |_, app| {
                shell_scope.update(app, FolioShell::toggle_diagnostics_active_file_only);
            });
            let shell_file = cx.entity();
            let on_toggle_file: DiagnosticToggleFileCb = std::rc::Rc::new(move |doc_id, _, app| {
                shell_file.update(app, |this, cx| {
                    this.toggle_diagnostics_file_collapsed(doc_id, cx);
                });
            });

            render_diagnostics_panel(
                DiagnosticsPanelProps {
                    title: self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_TITLE)),
                    empty_label: self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_EMPTY)),
                    rows,
                    filter: self.diagnostics_filter,
                    active_file_only: self.diagnostics_active_file_only,
                    active_doc_id,
                    collapsed_files: self.diagnostics_collapsed_files.clone(),
                    on_filter,
                    on_toggle_active_file,
                    on_toggle_file,
                    on_jump,
                    on_send_to_agent: on_send,
                },
                cx.listener(Self::toggle_diagnostics),
                cx,
            )
            .into_any_element()
        });

        let terminal_panel = if self.terminal_open {
            if self.bottom_terminals.is_empty() {
                self.spawn_bottom_terminal_tab(None, cx);
            }
            self.render_bottom_terminal_panel(window, cx)
        } else {
            None
        };

        let center_with_bottom = if self.terminal_open && self.terminal_zoomed {
            if let Some(term) = terminal_panel {
                div()
                    .size_full()
                    .overflow_hidden()
                    .child(term)
                    .into_any_element()
            } else {
                center_with_banner
            }
        } else if let Some(term) = terminal_panel {
            v_resizable("shell-bottom-split")
                .child(
                    resizable_panel().child(
                        div()
                            .size_full()
                            .overflow_hidden()
                            .child(center_with_banner),
                    ),
                )
                .child(
                    resizable_panel()
                        .size(px(230.0))
                        .size_range(px(120.0)..px(520.0))
                        .child(term),
                )
                .into_any_element()
        } else if let Some(diag) = diagnostics_panel {
            v_resizable("shell-bottom-split")
                .child(
                    resizable_panel().child(
                        div()
                            .size_full()
                            .overflow_hidden()
                            .child(center_with_banner),
                    ),
                )
                .child(
                    resizable_panel()
                        .size(px(180.0))
                        .size_range(px(100.0)..px(420.0))
                        .child(diag),
                )
                .into_any_element()
        } else {
            center_with_banner
        };

        let agent_dock_side = self.config.agent.dock_side;
        let center_and_agent = if self.agent_panel.open {
            let center_res = resizable_panel().child(center_with_bottom);
            let agent_res = resizable_panel()
                .size(px(360.0))
                .size_range(px(280.0)..px(560.0))
                .child(self.render_agent_dock(window, cx));
            let mut split = h_resizable("shell-agent-split");
            match agent_dock_side {
                DockSide::Right => {
                    split = split.child(center_res).child(agent_res);
                }
                DockSide::Left => {
                    split = split.child(agent_res).child(center_res);
                }
            }
            split.into_any_element()
        } else {
            center_with_bottom
        };

        let workspace = if self.sidebar_open {
            let sidebar_res = resizable_panel()
                .size(px(240.0))
                .size_range(px(180.0)..px(420.0))
                .child(self.render_sidebar(cx));
            let main_res = resizable_panel().child(center_and_agent);
            match agent_dock_side.opposite() {
                DockSide::Left => h_resizable("shell-workspace-split")
                    .child(sidebar_res)
                    .child(main_res)
                    .into_any_element(),
                DockSide::Right => h_resizable("shell-workspace-split")
                    .child(main_res)
                    .child(sidebar_res)
                    .into_any_element(),
            }
        } else {
            center_and_agent
        };

        let title_bar = self.render_title_bar(cx).into_any_element();
        let status_bar = self.render_status_bar(cx).into_any_element();
        let app_menu = self
            .app_menu_open
            .then(|| self.render_app_menu(cx).into_any_element());
        let project_switcher = self
            .project_switcher_open
            .then(|| self.render_project_switcher(cx).into_any_element());
        let palette = self
            .palette_open
            .then(|| self.render_command_palette(cx).into_any_element());
        let branch_switcher = self
            .branch_switcher_open
            .then(|| self.render_branch_switcher(cx).into_any_element());
        let workspace_trust_modal = self
            .workspace_trust_modal_open
            .then(|| self.render_workspace_trust_modal(cx).into_any_element());
        let explorer_context_menu = self
            .explorer_context_menu
            .as_ref()
            .map(|(path, is_dir, pos)| {
                Self::render_explorer_context_menu(path.clone(), *is_dir, *pos, cx)
                    .into_any_element()
            });
        let center = workspace;

        let new_project_modal = self.new_project_open.then(|| {
            let name_value = self.new_project_name_input.read(cx).value().to_string();
            let labels = NewProjectLabels {
                title: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_TITLE)),
                name_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_NAME)),
                location_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_LOCATION)),
                browse_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_BROWSE)),
                preview_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_PREVIEW)),
                init_git_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_INIT_GIT)),
                create_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_CREATE)),
                cancel_label: self.t(&LocalizedMessage::new(keys::PROJECT_NEW_CANCEL)),
            };
            let required_engine_ids: Vec<&str> = self
                .template_registry
                .find(&self.new_project_template_id)
                .map_or_else(
                    || vec![self.new_project_template_id.as_str()],
                    |t| t.required_engines().to_vec(),
                );
            let extra_engines: Vec<EngineProjectChoice> = self
                .engine_catalog
                .iter()
                .filter(|pkg| {
                    self.template_registry.find(&pkg.id).is_none()
                        && self.resolved_engine(&pkg.id).is_some()
                })
                .map(|pkg| EngineProjectChoice {
                    id: pkg.id.clone(),
                    title: pkg.name.clone(),
                    subtitle: format!("Installed engine ({})", pkg.id),
                })
                .collect();
            let required_engines: Vec<RequiredEngineStatus<'_>> = required_engine_ids
                .iter()
                .map(|&engine_id| {
                    let active_version = self.resolved_engine(engine_id).map(|res| {
                        let origin = match res.source {
                            EngineToolchainSource::Managed => "Folio",
                            EngineToolchainSource::CustomPath => "Custom",
                            EngineToolchainSource::SystemPath => "PATH",
                        };
                        format!("{} ({origin})", res.version)
                    });
                    let installed_versions = list_installed_engine_versions(engine_id)
                        .into_iter()
                        .map(|m| m.version)
                        .collect();
                    let available_versions = self
                        .engine_catalog
                        .iter()
                        .find(|p| p.id == engine_id)
                        .map(|p| p.releases.iter().map(|r| r.version.clone()).collect())
                        .unwrap_or_default();
                    RequiredEngineStatus {
                        engine_id,
                        active_version,
                        installed_versions,
                        available_versions,
                        dropdown_open: self.new_project_engine_dropdown.as_deref()
                            == Some(engine_id),
                        installing: self.engine_installing.contains(engine_id),
                        install_progress: self.engine_install_progress.get(engine_id).copied(),
                    }
                })
                .collect();

            let view_state = NewProjectViewState {
                name_input: &self.new_project_name_input,
                name_value: &name_value,
                parent_dir: &self.new_project_parent_dir,
                selected_template_id: &self.new_project_template_id,
                architecture: self.new_project_architecture,
                extra_engines: &extra_engines,
                init_git: self.new_project_init_git,
                error: self.new_project_error.as_deref(),
                required_engines: &required_engines,
            };
            let this_for_tpl = cx.entity();
            let this_for_arch = cx.entity();
            let this_for_dd = cx.entity();
            let this_for_ver = cx.entity();
            let this_for_eng = cx.entity();
            let this_for_eng_ver = cx.entity();
            let this_for_browse = cx.entity();
            let this_for_sys = cx.entity();
            let actions = NewProjectActions {
                select_template: move |id: String, _: &mut Window, cx: &mut App| {
                    this_for_tpl.update(cx, |shell, cx| {
                        shell.new_project_template_id = id;
                        shell.new_project_error = None;
                        shell.new_project_engine_dropdown = None;
                        cx.notify();
                    });
                },
                select_architecture: Box::new(move |arch, _: &mut Window, cx: &mut App| {
                    this_for_arch.update(cx, |shell, cx| {
                        shell.new_project_architecture = arch;
                        shell.new_project_error = None;
                        cx.notify();
                    });
                }),
                browse_location: cx.listener(Self::browse_new_project_dir),
                create: cx.listener(Self::create_new_project),
                close: cx.listener(Self::close_new_project_modal),
                on_key_down: cx.listener(Self::on_new_project_key_down),
                toggle_git: cx.listener(|this, checked: &bool, _, cx| {
                    this.new_project_init_git = *checked;
                    cx.notify();
                }),
                engine: NewProjectEngineCallbacks {
                    toggle_dropdown: Box::new(move |engine_id: String, _: &mut Window, cx: &mut App| {
                        this_for_dd.update(cx, |shell, cx| {
                            if shell.new_project_engine_dropdown.as_deref()
                                == Some(engine_id.as_str())
                            {
                                shell.new_project_engine_dropdown = None;
                            } else {
                                shell.new_project_engine_dropdown = Some(engine_id);
                            }
                            cx.notify();
                        });
                    }),
                    select_version: Box::new(
                        move |engine_id: String, version: String, _: &mut Window, cx: &mut App| {
                            this_for_ver.update(cx, |shell, cx| {
                                let entry = shell
                                    .config
                                    .engines
                                    .entry(engine_id)
                                    .or_default();
                                entry.active_version = Some(version);
                                entry.custom_binary = None;
                                shell.persist_config();
                                shell.sync_active_engine_paths();
                                shell.new_project_engine_dropdown = None;
                                cx.notify();
                            });
                        },
                    ),
                    install_latest: Box::new(
                        move |engine_id: String, _: &mut Window, cx: &mut App| {
                            this_for_eng.update(cx, |shell, cx| {
                                shell.new_project_engine_dropdown = None;
                                shell.install_engine_toolchain_action(engine_id, None, cx);
                            });
                        },
                    ),
                    install_version: Box::new(
                        move |engine_id: String, version: String, _: &mut Window, cx: &mut App| {
                            this_for_eng_ver.update(cx, |shell, cx| {
                                shell.new_project_engine_dropdown = None;
                                shell.install_engine_toolchain_action(
                                    engine_id,
                                    Some(version),
                                    cx,
                                );
                            });
                        },
                    ),
                    browse_binary: Box::new(
                        move |engine_id: String, _: &mut Window, cx: &mut App| {
                            this_for_browse.update(cx, |shell, cx| {
                                shell.new_project_engine_dropdown = None;
                                shell.browse_custom_engine_binary(engine_id, cx);
                            });
                        },
                    ),
                    install_system: Box::new(
                        move |engine_id: String, win: &mut Window, cx: &mut App| {
                            if let Some(sys) = folio_extensions::infrastructure::engine_registry::system_install_command(&engine_id) {
                                this_for_sys.update(cx, |shell, cx| {
                                    folio_extensions::infrastructure::engine_registry::invalidate_system_engine_cache();
                                    shell.new_project_open = false;
                                    shell.new_project_engine_dropdown = None;
                                    shell.run_command_in_bottom_terminal(&sys.install_command, win, cx);
                                });
                            }
                        },
                    ),
                },
            };
            render_new_project_modal(&self.template_registry, &view_state, &labels, actions, cx)
                .into_any_element()
        });

        let font_picker_modal = self.font_picker_target.map(|target| {
            self.render_font_picker_modal(target, window, cx)
                .into_any_element()
        });

        let image_lightbox_modal = self.preview_image_path.as_ref().map(|path| {
            let name = path.file_name().map_or_else(
                || path.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            div()
                .id("agent-image-lightbox-backdrop")
                .absolute()
                .inset_0()
                .bg(cx.theme().background.opacity(0.82))
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.preview_image_path = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("agent-image-lightbox-card")
                        .max_w(px(860.0))
                        .max_h(px(680.0))
                        .v_flex()
                        .gap_2()
                        .p_3()
                        .rounded(cx.theme().radius_lg)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().popover)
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
                                .gap_3()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(name),
                                )
                                .child(
                                    Button::new("agent-image-lightbox-close")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.preview_image_path = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .max_w(px(820.0))
                                .max_h(px(600.0))
                                .rounded(cx.theme().radius)
                                .overflow_hidden()
                                .child(
                                    img(path.clone())
                                        .max_w(px(820.0))
                                        .max_h(px(600.0))
                                        .object_fit(ObjectFit::Contain),
                                ),
                        ),
                )
                .into_any_element()
        });

        let main_area = if self.onboarding_open {
            self.render_onboarding_wizard(window, cx)
        } else {
            center
        };

        let mut root = div()
            .size_full()
            .relative()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &crate::keybindings::SaveActiveDocument, win, cx| {
                this.save_active_document(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::OpenCommandPalette, win, cx| {
                this.open_palette(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::OpenRecentProjects, win, cx| {
                this.toggle_project_switcher(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleProjectSearch, win, cx| {
                this.show_search(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::FindInFile, win, cx| {
                this.toggle_file_find(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::UndoActiveEditor, win, cx| {
                this.dispatch_active_editor_action(gpui_kit::component::input::Undo, win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::RedoActiveEditor, win, cx| {
                this.dispatch_active_editor_action(gpui_kit::component::input::Redo, win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::CopyPdfSelection, _, cx| {
                if this.pdf_studio.open {
                    this.copy_pdf_selection(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::CloseActiveTab, win, cx| {
                if let Some(pane_id) = this.pane_tree.focused()
                    && let Some(tab) = this.pane_tree.active_tab_of(pane_id).cloned()
                {
                    this.close_pane_tab(pane_id, &tab, win, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleSidebar, win, cx| {
                this.toggle_sidebar(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::OpenSettings, win, cx| {
                this.toggle_settings(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleBottomTerminal, win, cx| {
                this.toggle_terminal(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::SplitPaneVertical, win, cx| {
                if let Some(pane_id) = this.pane_tree.focused() {
                    this.split_pane_action(
                        pane_id,
                        crate::authoring::pane_tree::SplitAxis::Vertical,
                        win,
                        cx,
                    );
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::ToggleAgentPanel, win, cx| {
                this.toggle_agent_panel(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::keybindings::TogglePreview, win, cx| {
                this.toggle_preview(&gpui_kit::gpui::ClickEvent::default(), win, cx);
            }))
            .child(title_bar)
            .child(div().flex_1().min_h_0().overflow_hidden().child(main_area))
            .children((!self.onboarding_open).then_some(status_bar))
            .children(app_menu)
            .children(project_switcher)
            .children(explorer_context_menu)
            .children(palette)
            .children(branch_switcher)
            .children(new_project_modal)
            .children(workspace_trust_modal)
            .children(font_picker_modal)
            .children(image_lightbox_modal);
        if let Some(ref ui_font) = self.config.general.ui_font_family {
            root = root.font_family(ui_font.clone());
        }
        root
    }
}

