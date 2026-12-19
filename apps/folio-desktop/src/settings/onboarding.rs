//! First-run Onboarding Wizard (language, theme, document engines, AI/CLI setup, and quick start).

use crate::shell::UiLocale;
use crate::shell::FolioShell;
use folio_settings::config::{AutoSaveMode, LocalePreference};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, ThemeRegistry};
use gpui_kit::gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

const TOTAL_STEPS: usize = 4;

impl FolioShell {
    pub(crate) fn complete_onboarding(&mut self, cx: &mut Context<Self>) {
        self.onboarding_open = false;
        self.config.general.onboarding_completed = true;
        self.persist_config();
        cx.notify();
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_onboarding_wizard(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_es = self.locale == UiLocale::Spanish;
        let step = self.onboarding_step.min(TOTAL_STEPS - 1);

        let step_titles: [&str; TOTAL_STEPS] = if is_es {
            ["Idioma y Tema", "Motores", "Agentes e IA", "Comenzar"]
        } else {
            ["Language & Theme", "Engines", "Agents & AI", "Get Started"]
        };

        let mut stepper = div().w_full().h_flex().items_center().gap_1p5();
        for (idx, label) in step_titles.iter().enumerate() {
            let active = idx == step;
            let done = idx < step;
            stepper = stepper.child(
                div()
                    .id(ElementId::Name(format!("onboard-step-{idx}").into()))
                    .flex_1()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(if active {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .bg(if active {
                        cx.theme().primary.opacity(0.14)
                    } else if done {
                        cx.theme().secondary.opacity(0.6)
                    } else {
                        cx.theme().background
                    })
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.onboarding_step = idx;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_full()
                            .bg(if active || done {
                                cx.theme().primary
                            } else {
                                cx.theme().secondary
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if active || done {
                                cx.theme().primary_foreground
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(format!("{}", idx + 1)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active {
                                cx.theme().foreground
                            } else {
                                cx.theme().muted_foreground
                            })
                            .truncate()
                            .child(*label),
                    ),
            );
        }

        let body = match step {
            0 => self.render_onboarding_step_appearance(is_es, cx),
            1 => self.render_onboarding_step_engines(is_es, cx),
            2 => self.render_onboarding_step_agents(is_es, cx),
            _ => Self::render_onboarding_step_start(is_es, cx),
        };

        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(LucideIcon::Sparkles).small())
                    .child(
                        div()
                            .v_flex()
                            .child(
                                div()
                                    .text_base()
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
                                        "Configura tu entorno Docs-as-Code en segundos"
                                    } else {
                                        "Configure your Docs-as-Code workspace in seconds"
                                    }),
                            ),
                    ),
            )
            .child(
                Button::new("onboarding-skip")
                    .ghost()
                    .xsmall()
                    .label(if is_es { "Omitir" } else { "Skip" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.complete_onboarding(cx);
                    })),
            );

        let footer = div()
            .w_full()
            .pt_2()
            .border_t_1()
            .border_color(cx.theme().border)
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
                                this.onboarding_step = this.onboarding_step.saturating_sub(1);
                                cx.notify();
                            }))
                    }))
                    .child(if step + 1 < TOTAL_STEPS {
                        Button::new("onboarding-next")
                            .primary()
                            .small()
                            .label(if is_es { "Siguiente" } else { "Next" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.onboarding_step =
                                    (this.onboarding_step + 1).min(TOTAL_STEPS - 1);
                                cx.notify();
                            }))
                    } else {
                        Button::new("onboarding-finish")
                            .primary()
                            .small()
                            .label(if is_es { "Finalizar" } else { "Finish" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.complete_onboarding(cx);
                            }))
                    }),
            );

        div()
            .id("onboarding-backdrop")
            .absolute()
            .inset_0()
            .bg(cx.theme().background.opacity(0.75))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|_, _, _, _| {}))
            .child(
                div()
                    .w(px(640.0))
                    .max_h(px(580.0))
                    .p_5()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .shadow_lg()
                    .v_flex()
                    .gap_4()
                    .child(header)
                    .child(stepper)
                    .child(
                        div()
                            .id("onboarding-body-scroll")
                            .flex_1()
                            .min_h(px(260.0))
                            .overflow_y_scroll()
                            .child(body),
                    )
                    .child(footer),
            )
            .into_any_element()
    }

    fn render_onboarding_step_appearance(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut theme_names: Vec<String> = ThemeRegistry::global(cx)
            .themes()
            .keys()
            .map(ToString::to_string)
            .collect();
        theme_names.sort();
        theme_names.truncate(12);
        let active_theme_name = self.config.general.theme_name.as_deref();

        let mut theme_grid = div().w_full().h_flex().gap_1p5().flex_wrap();
        theme_grid = theme_grid.child(
            Button::new("onboard-theme-default")
                .outline()
                .xsmall()
                .selected(active_theme_name.is_none())
                .label(if is_es { "Por defecto" } else { "Default" })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.select_theme(None, window, cx);
                })),
        );
        for (idx, name) in theme_names.into_iter().enumerate() {
            let selected = active_theme_name == Some(name.as_str());
            let pick = name.clone();
            theme_grid = theme_grid.child(
                Button::new(SharedString::from(format!("onboard-theme-{idx}")))
                    .outline()
                    .xsmall()
                    .selected(selected)
                    .label(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_theme(Some(pick.clone()), window, cx);
                    })),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_4()
            .child(
                div()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(if is_es {
                                "Idioma de la interfaz"
                            } else {
                                "Interface language"
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("onboard-lang-en")
                                    .outline()
                                    .small()
                                    .selected(self.locale == UiLocale::English)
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
                                    .small()
                                    .selected(self.locale == UiLocale::Spanish)
                                    .label("Español")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.locale = UiLocale::Spanish;
                                        this.active_catalog = this.locale.catalog();
                                        this.config.general.locale = LocalePreference::Es;
                                        this.persist_config();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(if is_es { "Tema visual" } else { "Color theme" }),
                    )
                    .child(theme_grid),
            )
            .into_any_element()
    }

    fn render_onboarding_step_engines(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div().w_full().v_flex().gap_1p5();
        for pkg in &self.engine_catalog {
            let installed = self.resolved_engine(&pkg.id).is_some();
            let installing = self.engine_installing.contains(&pkg.id);
            let pkg_id = pkg.id.clone();
            list = list.child(
                div()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary.opacity(0.35))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .child(pkg.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(pkg.description.clone()),
                            ),
                    )
                    .child(if installed {
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().success.opacity(0.15))
                            .text_xs()
                            .text_color(cx.theme().success)
                            .child(if is_es { "Instalado" } else { "Installed" })
                            .into_any_element()
                    } else if installing {
                        Spinner::new().small().into_any_element()
                    } else {
                        Button::new(SharedString::from(format!("onboard-eng-{}", pkg.id)))
                            .outline()
                            .xsmall()
                            .label(if is_es { "Instalar" } else { "Install" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.install_engine_toolchain_action(pkg_id.clone(), None, cx);
                            }))
                            .into_any_element()
                    }),
            );
        }

        div()
            .w_full()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if is_es {
                        "Folio detectó tus motores instalados. Puedes instalar los que necesites en 1 clic:"
                    } else {
                        "Folio scanned your installed toolchains. Install any additional engines in 1 click:"
                    }),
            )
            .child(list)
            .into_any_element()
    }

    fn render_onboarding_step_agents(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        let edit_pred_on = self.config.editor.edit_prediction_enabled;
        let auto_save_on = self.config.editor.auto_save_mode != AutoSaveMode::Off;

        let pred_subtitle = if is_es {
            "Sugerencias inline mientras escribes (requiere proveedor/Ollama en Settings)"
        } else {
            "Inline ghost suggestions while typing (configure provider in Settings)"
        };
        let autosave_title = if is_es {
            "Autoguardado en tiempo real"
        } else {
            "Real-time Auto-save"
        };
        let autosave_subtitle = if is_es {
            "Mantiene sincronizado el disco para PDF Studio y vista previa"
        } else {
            "Keeps disk in sync for PDF Studio and live preview"
        };

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(self.render_onboarding_detected_clis(is_es, cx))
            .child(Self::render_onboarding_toggle_row(
                "onboard-toggle-pred",
                "Edit Prediction (Tab)",
                pred_subtitle,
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
                autosave_title,
                autosave_subtitle,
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
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .p_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .v_flex()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle),
                    ),
            )
            .child(
                Button::new(id)
                    .outline()
                    .xsmall()
                    .selected(enabled)
                    .label(if enabled { "On" } else { "Off" })
                    .on_click(on_click),
            )
            .into_any_element()
    }

    fn render_onboarding_detected_clis(&self, is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        let installed_clis: Vec<_> = self
            .agent_panel
            .external_agents
            .iter()
            .filter(|a| a.installed)
            .collect();
        let mut cli_pills = div().h_flex().gap_1p5().flex_wrap();
        if installed_clis.is_empty() {
            cli_pills = cli_pills.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if is_es {
                        "No se detectaron CLIs externos (agy, claude, codex, gemini) en PATH."
                    } else {
                        "No external CLIs (agy, claude, codex, gemini) detected on PATH."
                    }),
            );
        } else {
            for cli in installed_clis {
                cli_pills = cli_pills.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().primary.opacity(0.14))
                        .text_xs()
                        .text_color(cx.theme().primary)
                        .child(format!("{} ({})", cli.name, cli.command)),
                );
            }
        }
        div()
            .p_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .v_flex()
            .gap_1p5()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(if is_es {
                        "Agentes CLI detectados"
                    } else {
                        "Detected CLI Agents"
                    }),
            )
            .child(cli_pills)
            .into_any_element()
    }

    fn render_onboarding_step_start(is_es: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if is_es {
                        "Todo está listo. Elige cómo quieres empezar:"
                    } else {
                        "You are all set. Choose how you want to start:"
                    }),
            )
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .gap_3()
                    .child(
                        div()
                            .id("onboard-start-new")
                            .flex_1()
                            .p_4()
                            .rounded(cx.theme().radius_lg)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary.opacity(0.4))
                            .v_flex()
                            .gap_2()
                            .cursor_pointer()
                            .hover(|s| s.border_color(cx.theme().primary))
                            .on_click(cx.listener(|this, ev, window, cx| {
                                this.complete_onboarding(cx);
                                this.open_new_project_modal(ev, window, cx);
                            }))
                            .child(Icon::new(IconName::Plus).small())
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(if is_es { "Nuevo proyecto" } else { "New Project" }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(if is_es {
                                        "Crea una estructura Typst, Markdown, LaTeX o Dual"
                                    } else {
                                        "Scaffold a Typst, Markdown, LaTeX, or Dual repo"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("onboard-start-open")
                            .flex_1()
                            .p_4()
                            .rounded(cx.theme().radius_lg)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary.opacity(0.4))
                            .v_flex()
                            .gap_2()
                            .cursor_pointer()
                            .hover(|s| s.border_color(cx.theme().primary))
                            .on_click(cx.listener(|this, ev, window, cx| {
                                this.complete_onboarding(cx);
                                this.prompt_open_folder(ev, window, cx);
                            }))
                            .child(Icon::new(LucideIcon::FolderOpen).small())
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(if is_es { "Abrir carpeta" } else { "Open Folder" }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(if is_es {
                                        "Abre un repositorio existente (con migración guiada opcional)"
                                    } else {
                                        "Open an existing repository (with optional guided migration)"
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }
}
