//! Full-screen First-Run Onboarding Experience (Language & Theme, Document Engines, ACP Agents & AI, and Quick Start).

use crate::shell::settings::views::{render_zed_section_header, render_zed_setting_row};
use crate::shell::{FolioShell, UiLocale};
use folio_settings::config::{AutoSaveMode, LocalePreference, ThemePreference};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, ThemeMode};
use gpui_kit::gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

const TOTAL_STEPS: usize = 4;

impl FolioShell {
    /// Marks onboarding as completed, confirms any live-previewed theme, and persists config.
    pub(crate) fn complete_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_theme_preview.is_some() {
            self.confirm_theme_preview(window, cx);
        }
        self.onboarding_open = false;
        self.config.general.onboarding_completed = true;
        self.persist_config();
        cx.notify();
    }

    /// Renders the full-screen Onboarding workspace view inside the main shell area.
    pub(crate) fn render_onboarding_wizard(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_es = self.locale == UiLocale::Spanish;
        let step = self.onboarding_step.min(TOTAL_STEPS - 1);

        let body = match step {
            0 => self.render_onboarding_step_appearance(is_es, cx),
            1 => self.render_onboarding_step_engines(is_es, cx),
            2 => self.render_onboarding_step_agents(is_es, cx),
            _ => self.render_onboarding_step_start(is_es, cx),
        };

        div()
            .id("onboarding-fullscreen")
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::gpui::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    this.complete_onboarding(window, cx);
                }
            }))
            .child(Self::render_onboarding_top_bar(step, is_es, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(1020.0))
                            .mx_auto()
                            .px_8()
                            .py_6()
                            .v_flex()
                            .gap_4()
                            .child(body),
                    ),
            )
            .child(Self::render_onboarding_bottom_bar(step, is_es, cx))
            .into_any_element()
    }

    fn render_onboarding_top_bar(
        step: usize,
        is_es: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .child(
                div()
                    .w_full()
                    .max_w(px(1020.0))
                    .mx_auto()
                    .px_8()
                    .py_4()
                    .v_flex()
                    .gap_4()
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
                                    .gap_3()
                                    .child(
                                        div()
                                            .size(px(36.0))
                                            .rounded(cx.theme().radius_lg)
                                            .bg(cx.theme().primary.opacity(0.14))
                                            .border_1()
                                            .border_color(cx.theme().primary.opacity(0.3))
                                            .h_flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(LucideIcon::Sparkles)
                                                    .small()
                                                    .text_color(cx.theme().primary),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .v_flex()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(cx.theme().foreground)
                                                    .child(if is_es {
                                                        "Bienvenido a Folio"
                                                    } else {
                                                        "Welcome to Folio"
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(if is_es {
                                                        "Configura tu entorno Docs-as-Code antes de comenzar"
                                                    } else {
                                                        "Configure your Docs-as-Code workspace before getting started"
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("onboarding-skip")
                                    .ghost()
                                    .small()
                                    .label(if is_es {
                                        "Omitir configuración"
                                    } else {
                                        "Skip setup"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.complete_onboarding(window, cx);
                                    })),
                            ),
                    )
                    .child(Self::render_onboarding_stepper(step, is_es, cx)),
            )
            .into_any_element()
    }

    fn render_onboarding_stepper(
        step: usize,
        is_es: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let step_titles = if is_es {
            [
                "Idioma y Tema",
                "Motores",
                "Agentes ACP e IA",
                "Comenzar",
            ]
        } else {
            ["Language & Theme", "Engines", "ACP Agents & AI", "Get Started"]
        };

        let mut stepper = div().h_flex().items_center().gap_2();
        for (idx, label) in step_titles.iter().enumerate() {
            let active = idx == step;
            let completed = idx < step;
            stepper = stepper.child(
                div()
                    .id(ElementId::Name(format!("onboard-step-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if active {
                        cx.theme().primary
                    } else if completed {
                        cx.theme().primary.opacity(0.35)
                    } else {
                        cx.theme().border
                    })
                    .bg(if active {
                        cx.theme().primary.opacity(0.14)
                    } else {
                        cx.theme().secondary.opacity(0.5)
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(cx.theme().primary.opacity(0.65)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.onboarding_step = idx;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(20.0))
                            .rounded_full()
                            .bg(if active || completed {
                                cx.theme().primary
                            } else {
                                cx.theme().muted
                            })
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if active || completed {
                                cx.theme().primary_foreground
                            } else {
                                cx.theme().muted_foreground
                            })
                            .h_flex()
                            .items_center()
                            .justify_center()
                            .child(if completed {
                                "✓".to_owned()
                            } else {
                                format!("{}", idx + 1)
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                cx.theme().foreground
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(*label),
                    ),
            );
        }
        stepper.into_any_element()
    }

    fn render_onboarding_bottom_bar(
        step: usize,
        is_es: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .child(
                div()
                    .w_full()
                    .max_w(px(1020.0))
                    .mx_auto()
                    .px_8()
                    .py_3()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if is_es {
                                format!("Paso {} de {TOTAL_STEPS}", step + 1)
                            } else {
                                format!("Step {} of {TOTAL_STEPS}", step + 1)
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .children((step > 0).then(|| {
                                Button::new("onboarding-back")
                                    .outline()
                                    .small()
                                    .label(if is_es { "Atrás" } else { "Back" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.onboarding_step =
                                            this.onboarding_step.saturating_sub(1);
                                        cx.notify();
                                    }))
                            }))
                            .child(if step + 1 < TOTAL_STEPS {
                                Button::new("onboarding-next")
                                    .primary()
                                    .small()
                                    .label(if is_es { "Siguiente" } else { "Next" })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if this.pending_theme_preview.is_some() {
                                            this.confirm_theme_preview(window, cx);
                                        }
                                        this.onboarding_step =
                                            (this.onboarding_step + 1).min(TOTAL_STEPS - 1);
                                        cx.notify();
                                    }))
                            } else {
                                Button::new("onboarding-finish")
                                    .primary()
                                    .small()
                                    .label(if is_es {
                                        "Finalizar y empezar"
                                    } else {
                                        "Finish & Start"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.complete_onboarding(window, cx);
                                    }))
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_onboarding_step_appearance(
        &self,
        is_es: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_2()
            .child(render_zed_section_header(
                if is_es { "Idioma" } else { "Language" },
                cx,
            ))
            .child(Self::render_onboarding_language_row(is_es, cx))
            .child(render_zed_section_header(
                if is_es { "Apariencia y Tema" } else { "Appearance & Theme" },
                cx,
            ))
            .child(self.render_onboarding_theme_mode_row(is_es, cx))
            .child(self.render_theme_gallery(cx))
            .into_any_element()
    }

    fn render_onboarding_language_row(is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        render_zed_setting_row(
            "onboard-lang",
            if is_es {
                "Idioma de la interfaz"
            } else {
                "Interface Language"
            }
            .into(),
            if is_es {
                "Selecciona el idioma principal de menús, paneles y configuración."
            } else {
                "Choose the display language for menus, panels, and settings."
            }
            .into(),
            false,
            None,
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("onboard-lang-en")
                        .outline()
                        .xsmall()
                        .selected(!is_es)
                        .label("English")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.locale = UiLocale::English;
                            this.active_catalog = this.locale.catalog();
                            this.config.general.locale = LocalePreference::En;
                            this.persist_config();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("onboard-lang-es")
                        .outline()
                        .xsmall()
                        .selected(is_es)
                        .label("Español")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.locale = UiLocale::Spanish;
                            this.active_catalog = this.locale.catalog();
                            this.config.general.locale = LocalePreference::Es;
                            this.persist_config();
                            cx.notify();
                        })),
                ),
            cx,
        )
        .into_any_element()
    }

    fn render_onboarding_theme_mode_row(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        let is_dark = cx.theme().mode.is_dark();
        render_zed_setting_row(
            "onboard-theme-mode",
            if is_es { "Modo de tema" } else { "Theme Mode" }.into(),
            if is_es {
                "Cambia rápidamente entre modo oscuro y claro o elige un tema debajo."
            } else {
                "Quickly switch between dark and light mode or pick a theme below."
            }
            .into(),
            self.config.general.theme != ThemePreference::Dark
                || self.config.general.theme_name.is_some(),
            Some(Box::new(cx.listener(|this, _, window, cx| {
                this.select_theme(None, window, cx);
            }))),
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("onboard-theme-dark")
                        .outline()
                        .xsmall()
                        .selected(is_dark)
                        .label("Dark")
                        .on_click(cx.listener(|this, ev, window, cx| {
                            if !cx.theme().mode.is_dark() {
                                this.toggle_theme(ev, window, cx);
                            }
                        })),
                )
                .child(
                    Button::new("onboard-theme-light")
                        .outline()
                        .xsmall()
                        .selected(!is_dark)
                        .label("Light")
                        .on_click(cx.listener(|this, ev, window, cx| {
                            if cx.theme().mode.is_dark() {
                                this.toggle_theme(ev, window, cx);
                            }
                        })),
                ),
            cx,
        )
        .into_any_element()
    }

    fn render_onboarding_step_engines(
        &self,
        is_es: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(render_zed_section_header(
                if is_es {
                    "Motores de Documentos (Typst, Tectonic, Pandoc)"
                } else {
                    "Document Engines (Typst, Tectonic, Pandoc)"
                },
                cx,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if is_es {
                        "Instala o gestiona los motores que usarás para compilar PDF y previsualizaciones en tiempo real."
                    } else {
                        "Install or manage the engines used to compile PDFs and live previews."
                    }),
            )
            .child(self.render_engines_settings(cx))
            .into_any_element()
    }

    fn render_onboarding_step_agents(
        &self,
        is_es: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let edit_pred_on = self.config.editor.edit_prediction_enabled;
        let auto_save_on = self.config.editor.auto_save_mode != AutoSaveMode::Off;

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(render_zed_section_header(
                if is_es {
                    "Asistencia de Edición y Guardado"
                } else {
                    "Editing Assistance & Saving"
                },
                cx,
            ))
            .child(Self::render_onboarding_toggle_row(
                "onboard-toggle-pred",
                "Edit Prediction (Tab)",
                if is_es {
                    "Sugerencias inline mientras escribes (configura proveedor u Ollama en Settings)"
                } else {
                    "Inline ghost suggestions while typing (configure provider or Ollama in Settings)"
                },
                edit_pred_on,
                cx.listener(|this, _, _, cx| {
                    this.config.editor.edit_prediction_enabled =
                        !this.config.editor.edit_prediction_enabled;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(Self::render_onboarding_toggle_row(
                "onboard-toggle-autosave",
                if is_es {
                    "Autoguardado en tiempo real"
                } else {
                    "Real-time Auto-save"
                },
                if is_es {
                    "Mantiene sincronizado el disco para PDF Studio y vista previa"
                } else {
                    "Keeps disk in sync for PDF Studio and live preview"
                },
                auto_save_on,
                cx.listener(|this, _, _, cx| {
                    this.config.editor.auto_save_mode =
                        if this.config.editor.auto_save_mode == AutoSaveMode::Off {
                            AutoSaveMode::AfterDelay
                        } else {
                            AutoSaveMode::Off
                        };
                    this.config.editor.auto_save =
                        this.config.editor.auto_save_mode != AutoSaveMode::Off;
                    this.persist_config();
                    cx.notify();
                }),
                cx,
            ))
            .child(render_zed_section_header(
                if is_es {
                    "Registro Oficial de Agentes ACP"
                } else {
                    "Official ACP Agent Registry"
                },
                cx,
            ))
            .child(self.render_acp_registry_settings(cx))
            .into_any_element()
    }

    fn render_onboarding_toggle_row(
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        enabled: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        render_zed_setting_row(
            id,
            title.into(),
            subtitle.into(),
            false,
            None,
            Button::new(id)
                .outline()
                .xsmall()
                .selected(enabled)
                .label(if enabled { "On" } else { "Off" })
                .on_click(on_click),
            cx,
        )
        .into_any_element()
    }

    fn render_onboarding_step_start(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_4()
            .child(render_zed_section_header(
                if is_es {
                    "Todo listo para empezar"
                } else {
                    "Ready to start"
                },
                cx,
            ))
            .child(self.render_onboarding_summary_bar(is_es, cx))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .gap_4()
                    .child(Self::render_onboarding_action_card(
                        "onboard-start-new-project",
                        LucideIcon::FilePlus,
                        if is_es {
                            "Nuevo Proyecto"
                        } else {
                            "New Project"
                        },
                        if is_es {
                            "Crea un documento académico, tesis o reporte con plantillas y presets."
                        } else {
                            "Scaffold an academic paper, thesis, or report with templates and presets."
                        },
                        cx.listener(|this, ev, window, cx| {
                            this.complete_onboarding(window, cx);
                            this.open_new_project_modal(ev, window, cx);
                        }),
                        cx,
                    ))
                    .child(Self::render_onboarding_action_card(
                        "onboard-start-open-folder",
                        LucideIcon::FolderOpen,
                        if is_es {
                            "Abrir Carpeta"
                        } else {
                            "Open Folder"
                        },
                        if is_es {
                            "Abre un repositorio o carpeta de documentos existente."
                        } else {
                            "Open an existing document folder or Git repository."
                        },
                        cx.listener(|this, ev, window, cx| {
                            this.complete_onboarding(window, cx);
                            this.prompt_open_folder(ev, window, cx);
                        }),
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn render_onboarding_summary_bar(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        let installed_engines = self
            .engine_catalog
            .iter()
            .filter(|p| {
                self.engine_resolved_cache
                    .get(&p.id)
                    .is_some_and(Option::is_some)
            })
            .count();
        let installed_acps = self.agent_panel.installed_acp_ids.len();
        let theme_name = self
            .config
            .general
            .theme_name
            .as_deref()
            .unwrap_or_else(|| {
                if cx.theme().mode == ThemeMode::Dark {
                    "Default Dark"
                } else {
                    "Default Light"
                }
            });

        div()
            .w_full()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .h_flex()
            .flex_wrap()
            .gap_6()
            .child(Self::render_summary_stat(
                if is_es { "Idioma" } else { "Language" },
                if is_es { "Español" } else { "English" }.to_owned(),
                cx,
            ))
            .child(Self::render_summary_stat(
                if is_es { "Tema" } else { "Theme" },
                theme_name.to_owned(),
                cx,
            ))
            .child(Self::render_summary_stat(
                if is_es { "Motores" } else { "Engines" },
                installed_engines.to_string(),
                cx,
            ))
            .child(Self::render_summary_stat(
                if is_es { "Agentes ACP" } else { "ACP Agents" },
                installed_acps.to_string(),
                cx,
            ))
            .into_any_element()
    }

    fn render_onboarding_action_card(
        id: &'static str,
        icon: LucideIcon,
        title: &'static str,
        subtitle: &'static str,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .flex_1()
            .p_5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.45))
            .cursor_pointer()
            .hover(|s| {
                s.border_color(cx.theme().primary.opacity(0.75))
                    .bg(cx.theme().accent.opacity(0.35))
            })
            .v_flex()
            .gap_2()
            .child(Icon::new(icon).small().text_color(cx.theme().primary))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(subtitle),
            )
            .on_click(on_click)
            .into_any_element()
    }

    fn render_summary_stat(label: &'static str, value: String, cx: &mut Context<Self>) -> AnyElement {
        div()
            .v_flex()
            .gap_0p5()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(value),
            )
            .into_any_element()
    }
}
