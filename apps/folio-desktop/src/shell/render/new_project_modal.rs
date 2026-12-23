use super::super::*;

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(super) fn render_new_project_modal_overlay(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        self.new_project_open.then(|| {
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
            let extra_engines: Vec<EngineProjectChoice> = Vec::new();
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
                style_packs: &self.available_style_packs,
                selected_preset_id: &self.new_project_preset_id,
                language: self.new_project_language,
                layout: self.new_project_layout,
                extra_engines: &extra_engines,
                init_git: self.new_project_init_git,
                error: self.new_project_error.as_deref(),
                required_engines: &required_engines,
            };
            let this_for_tpl = cx.entity();
            let this_for_arch = cx.entity();
            let this_for_preset = cx.entity();
            let this_for_lang = cx.entity();
            let this_for_layout = cx.entity();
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
                select_preset: Box::new(move |preset_id, _: &mut Window, cx: &mut App| {
                    this_for_preset.update(cx, |shell, cx| {
                        shell.new_project_preset_id = preset_id;
                        shell.new_project_error = None;
                        cx.notify();
                    });
                }),
                select_language: Box::new(move |lang, _: &mut Window, cx: &mut App| {
                    this_for_lang.update(cx, |shell, cx| {
                        shell.new_project_language = lang;
                        shell.new_project_error = None;
                        cx.notify();
                    });
                }),
                select_layout: Box::new(move |layout, _: &mut Window, cx: &mut App| {
                    this_for_layout.update(cx, |shell, cx| {
                        shell.new_project_layout = layout;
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
            .into_any_element()
        })
    }
}
