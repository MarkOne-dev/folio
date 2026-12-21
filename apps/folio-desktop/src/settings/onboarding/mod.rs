//! Full-screen First-Run Onboarding Experience (Splash, Language & Theme, Engines, ACP Agents & AI, and Quick Start).

mod chrome;
mod step_appearance;
mod step_engines_agents;
mod step_start;

use crate::animated_logo::ease_in_out_cubic;
use crate::shell::FolioShell;
use folio_settings::i18n::{LocalizedMessage, MessageKey};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

pub(super) const TOTAL_STEPS: usize = 4;

impl FolioShell {
    pub(super) fn tr(&self, key: MessageKey) -> SharedString {
        self.t(&LocalizedMessage::new(key))
    }

    /// Spawns the 60fps splash reveal timer on first launch.
    pub(crate) fn start_onboarding_splash_timer(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let start = std::time::Instant::now();
            let total = std::time::Duration::from_millis(2800);
            let draw_duration = 2.1_f32;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let elapsed = start.elapsed();
                let done = elapsed >= total;
                let eased = ease_in_out_cubic(elapsed.as_secs_f32() / draw_duration);
                let alive = this.update(cx, |shell, cx| {
                    shell.onboarding_splash_progress = eased;
                    if done {
                        shell.onboarding_splash = false;
                    }
                    cx.notify();
                });
                if alive.is_err() || done {
                    break;
                }
            }
        })
        .detach();
    }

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

    /// Renders the full-screen Onboarding workspace view (or initial first-run splash) inside the main shell area.
    pub(crate) fn render_onboarding_wizard(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.onboarding_splash {
            return self.render_onboarding_splash(self.onboarding_splash_progress, cx);
        }
        let step = self.onboarding_step.min(TOTAL_STEPS - 1);

        let body = match step {
            0 => self.render_onboarding_step_appearance(cx),
            1 => self.render_onboarding_step_engines(cx),
            2 => self.render_onboarding_step_agents(cx),
            _ => self.render_onboarding_step_start(cx),
        };

        div()
            .id("onboarding-fullscreen")
            .size_full()
            .h_flex()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::gpui::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    this.complete_onboarding(window, cx);
                }
            }))
            .child(self.render_onboarding_sidebar(step, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .v_flex()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scrollbar()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .max_w(px(960.0))
                                    .mx_auto()
                                    .px_8()
                                    .py_6()
                                    .v_flex()
                                    .gap_4()
                                    .child(body),
                            ),
                    )
                    .child(self.render_onboarding_bottom_bar(step, cx)),
            )
            .into_any_element()
    }
}
