use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    Anchor, App, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, StyledImage as _, div, px,
};

use std::path::PathBuf;
use super::super::types::{AgentArgCb, AgentClickCb, AgentPanelState};

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn render_composer_chips_row(
    state: &AgentPanelState,
    toggle_skill_rc: &Rc<AgentArgCb<String>>,
    toggle_diag_rc: &Rc<AgentClickCb>,
    toggle_sel_rc: &Rc<AgentClickCb>,
    toggle_git_rc: &Rc<AgentClickCb>,
    remove_file_rc: &Rc<AgentArgCb<usize>>,
    preview_img_rc: &Rc<AgentArgCb<PathBuf>>,
    voice_play_rc: &Rc<AgentArgCb<PathBuf>>,
    cx: &App,
) -> impl IntoElement {
    let mut chips_row = div().w_full().h_flex().flex_wrap().gap_1();
    if let Some(skill_name) = &state.active_skill {
        let cb = Rc::clone(toggle_skill_rc);
        let name_owned = skill_name.clone();
        chips_row = chips_row.child(
            div()
                .id("agent-active-skill-chip")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().primary)
                .cursor_pointer()
                .on_click(move |_, win, app| cb(name_owned.clone(), win, app))
                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                .child(skill_name.clone())
                .child("×"),
        );
    }
    if state.attach_diagnostics {
        let cb = Rc::clone(toggle_diag_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-diagnostics")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().warning)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@diagnostics ×"),
        );
    }
    if state.attach_selection {
        let cb = Rc::clone(toggle_sel_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-selection")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@selection ×"),
        );
    }
    if state.attach_git {
        let cb = Rc::clone(toggle_git_rc);
        chips_row = chips_row.child(
            div()
                .id("agent-attach-git")
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().primary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |ev, win, app| cb(ev, win, app))
                .child("@git ×"),
        );
    }
    for (idx, path) in state.attached_files.iter().enumerate() {
        let cb = Rc::clone(remove_file_rc);
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let is_img = matches!(
            ext.as_deref(),
            Some("png" | "jpg" | "jpeg" | "webp" | "gif")
        );
        let is_audio = matches!(
            ext.as_deref(),
            Some("wav" | "mp3" | "ogg" | "flac" | "m4a" | "webm")
        );
        if is_img {
            let preview_cb = Rc::clone(preview_img_rc);
            let path_preview = path.clone();
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-img-{idx}").into()))
                    .relative()
                    .w(px(56.0))
                    .h(px(56.0))
                    .rounded(cx.theme().radius)
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .cursor_pointer()
                    .on_click(move |_, win, app| preview_cb(path_preview.clone(), win, app))
                    .child(
                        gpui_kit::img(path.clone())
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("agent-attach-img-rm-{idx}").into()))
                            .absolute()
                            .top(px(2.0))
                            .right(px(2.0))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_full()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .h_flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .cursor_pointer()
                            .on_click(move |_, win, app| {
                                app.stop_propagation();
                                cb(idx, win, app);
                            })
                            .child("×"),
                    ),
            );
        } else if is_audio {
            let play_cb = Rc::clone(voice_play_rc);
            let path_play = path.clone();
            let is_playing = state.playing_audio_path.as_ref() == Some(path);
            let duration_secs =
                std::fs::metadata(path).map_or(0, |m| m.len().saturating_sub(44) / 32_000);
            let d_mins = duration_secs / 60;
            let d_secs = duration_secs % 60;
            let tick = if is_playing { state.voice_anim_tick } else { 0 };
            let t0 = f32::from((tick % 3) as u8);
            let t1 = f32::from(((tick + 1) % 3) as u8);
            let t2 = f32::from(((tick + 2) % 3) as u8);
            let t_even = f32::from((tick % 2) as u8);
            let heights = [
                6.0 + t0 * 3.0,
                10.0 + t1 * 2.5,
                13.0 - t2 * 2.5,
                8.0 + t_even * 4.0,
                11.0 - t0 * 2.0,
            ];
            let mut bars = div().h_flex().items_center().gap_0p5().h(px(16.0));
            for h_px in heights {
                bars = bars.child(
                    div()
                        .w(px(2.5))
                        .h(px(h_px))
                        .rounded_full()
                        .bg(if is_playing {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        }),
                );
            }
            chips_row = chips_row.child(
                div()
                    .id(ElementId::Name(format!("agent-attach-audio-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(if is_playing {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .child(
                        Button::new(ElementId::Name(
                            format!("agent-attach-audio-play-{idx}").into(),
                        ))
                        .ghost()
                        .xsmall()
                        .icon(if is_playing {
                            LucideIcon::Square
                        } else {
                            LucideIcon::Play
                        })
                        .on_click(move |_, win, app| play_cb(path_play.clone(), win, app)),
                    )
                    .child(bars)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(format!("Voice · {d_mins}:{d_secs:02}")),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("agent-attach-audio-rm-{idx}").into(),
                            ))
                            .px_1()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .cursor_pointer()
                            .on_click(move |_, win, app| cb(idx, win, app))
                            .child("×"),
                    ),
            );
        } else {
            let full_path = path.display().to_string();
            let chip = div()
                .id(ElementId::Name(format!("agent-attach-{idx}").into()))
                .h_flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().foreground)
                .cursor_pointer()
                .on_click(move |_, win, app| cb(idx, win, app))
                .child(format!("@{name} ×"));
            chips_row = chips_row.child(
                HoverCard::new(ElementId::Name(format!("agent-attach-hover-{idx}").into()))
                    .anchor(Anchor::TopLeft)
                    .open_delay(Duration::from_millis(350))
                    .close_delay(Duration::from_millis(150))
                    .trigger(chip)
                    .content(move |_, _, cx| {
                        div()
                            .v_flex()
                            .gap_1()
                            .max_w(px(280.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().popover_foreground)
                                    .child(full_path.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Attached file context · Click chip to remove"),
                            )
                    }),
            );
        }
    }
    chips_row
}
