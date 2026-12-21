//! Onboarding chrome: first-run splash screen, vertical stepper sidebar, and bottom navigation bar.

use super::TOTAL_STEPS;
use crate::animated_logo::{FOLIO_LOGO_SVG, render_svg_stroke_draw};
use crate::shell::FolioShell;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::stepper::{Stepper, StepperItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, div, px, svg,
};

impl FolioShell {
    pub(super) fn render_onboarding_sidebar(
        &self,
        step: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let items = [
            (
                LucideIcon::BookOpen,
                self.tr(keys::ONBOARDING_STEP1_TITLE),
                self.tr(keys::ONBOARDING_STEP1_SUBTITLE),
            ),
            (
                LucideIcon::Terminal,
                self.tr(keys::ONBOARDING_STEP2_TITLE),
                self.tr(keys::ONBOARDING_STEP2_SUBTITLE),
            ),
            (
                LucideIcon::Sparkles,
                self.tr(keys::ONBOARDING_STEP3_TITLE),
                self.tr(keys::ONBOARDING_STEP3_SUBTITLE),
            ),
            (
                LucideIcon::FolderOpen,
                self.tr(keys::ONBOARDING_STEP4_TITLE),
                self.tr(keys::ONBOARDING_STEP4_SUBTITLE),
            ),
        ];

        let stepper = Stepper::new("onboarding-stepper")
            .vertical()
            .w_full()
            .selected_index(step)
            .items(items.into_iter().map(|(icon, title, subtitle)| {
                StepperItem::new().icon(icon).child(
                    div()
                        .v_flex()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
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
            }))
            .on_click(cx.listener(|this, idx, _, cx| {
                this.onboarding_step = *idx;
                cx.notify();
            }));

        div()
            .w(px(280.0))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.30))
            .p_6()
            .v_flex()
            .justify_between()
            .gap_6()
            .child(
                div()
                    .v_flex()
                    .gap_6()
                    .child(self.render_onboarding_brand_header(cx))
                    .child(stepper),
            )
            .child(
                Button::new("onboarding-skip")
                    .ghost()
                    .small()
                    .label(self.tr(keys::ONBOARDING_SKIP))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.complete_onboarding(window, cx);
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_onboarding_splash(
        &self,
        progress: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("onboarding-splash")
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_6()
            .bg(cx.theme().background)
            .child(render_svg_stroke_draw(
                FOLIO_LOGO_SVG,
                24.0,
                progress,
                136.0,
                8.5,
                cx.theme().primary,
            ))
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Folio"),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(Spinner::new().small().color(cx.theme().primary))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(self.tr(keys::ONBOARDING_SPLASH_PREPARING)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_onboarding_brand_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .h_flex()
            .items_center()
            .gap_3()
            .child(
                svg()
                    .path("icons/folio/folio.svg")
                    .size(px(28.0))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .v_flex()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(self.tr(keys::ONBOARDING_WELCOME_TITLE)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.tr(keys::ONBOARDING_WELCOME_SUBTITLE)),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_onboarding_bottom_bar(
        &self,
        step: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let counter = self.t(
            &LocalizedMessage::new(keys::ONBOARDING_STEP_COUNTER)
                .with_arg("current", (step + 1).to_string())
                .with_arg("total", TOTAL_STEPS.to_string()),
        );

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
                            .child(counter),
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
                                    .label(self.tr(keys::ONBOARDING_BACK))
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
                                    .label(self.tr(keys::ONBOARDING_NEXT))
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
                                    .label(self.tr(keys::ONBOARDING_FINISH))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.complete_onboarding(window, cx);
                                    }))
                            }),
                    ),
            )
            .into_any_element()
    }
}
