use std::rc::Rc;

use folio_agent::infrastructure::threads::now_epoch_secs;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, Styled as _, div, px,
};

use super::super::types::{AgentClickCb, AgentPanelState};

pub(super) fn render_voice_recording_bar(
    state: &AgentPanelState,
    toggle_voice_rc: &Rc<AgentClickCb>,
    cycle_voice_device: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static,
    discard_voice_recording: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static,
    cx: &App,
) -> Option<AnyElement> {
    state.voice_recording.then(|| {
        let elapsed = state
            .voice_started_epoch
            .map_or(0, |s| now_epoch_secs().saturating_sub(s));
        let mins = elapsed / 60;
        let secs = elapsed % 60;
        let mut eq = div().h_flex().items_center().gap(px(2.5)).h(px(16.0));
        for level in state.voice_levels {
            let h_px = 3.0 + level.clamp(0.0, 1.0) * 13.0;
            eq = eq.child(
                div()
                    .w(px(2.0))
                    .h(px(h_px))
                    .rounded_full()
                    .bg(cx.theme().foreground),
            );
        }
        let mic_btn = (state.voice_input_devices.len() > 1).then(|| {
            let raw = state
                .selected_voice_device
                .as_deref()
                .or_else(|| state.voice_input_devices.first().map(String::as_str))
                .unwrap_or("Mic");
            let short = raw
                .split("USB ")
                .last()
                .unwrap_or(raw)
                .chars()
                .take(14)
                .collect::<String>();
            Button::new("agent-voice-device-cycle")
                .ghost()
                .xsmall()
                .label(short)
                .tooltip(raw.to_owned())
                .on_click(cycle_voice_device)
        });
        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(cx.theme().danger),
                    )
                    .child(eq)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{mins}:{secs:02}")),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .children(mic_btn)
                    .child({
                        let cb = Rc::clone(toggle_voice_rc);
                        Button::new("agent-voice-stop-btn")
                            .outline()
                            .xsmall()
                            .icon(LucideIcon::Square)
                            .label("Stop")
                            .on_click(move |ev, win, app| cb(ev, win, app))
                    })
                    .child(
                        Button::new("agent-voice-discard-btn")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Discard recording")
                            .on_click(discard_voice_recording),
                    ),
            )
    }).map(IntoElement::into_any_element)
}
