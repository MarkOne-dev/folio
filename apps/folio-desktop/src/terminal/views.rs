//! Presentation views for the Terminal bounded context.

use crate::shell::FolioShell;
use crate::terminal::pty::TerminalFontStyle;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_bottom_terminal_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let active_tab = self
            .bottom_terminals
            .get(self.active_bottom_terminal)
            .cloned()?;
        let has_split = !active_tab.splits.is_empty();

        let mut tabs_row = div().h_flex().items_center().gap_1().overflow_hidden();
        for (idx, tab) in self.bottom_terminals.iter().enumerate() {
            let is_active = idx == self.active_bottom_terminal;
            let tab_id = tab.id.clone();
            tabs_row = tabs_row.child(
                div()
                    .id(ElementId::Name(format!("bottom-term-tab-{idx}").into()))
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded_t(cx.theme().radius)
                    .border_b_2()
                    .border_color(if is_active {
                        cx.theme().primary
                    } else {
                        cx.theme().background
                    })
                    .bg(if is_active {
                        cx.theme().secondary.opacity(0.28)
                    } else {
                        cx.theme().background
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary.opacity(0.4)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_bottom_terminal = idx;
                        if let Some(session) = this.pty_sessions.get(&tab_id) {
                            session.focus_handle.focus(window, cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        Icon::new(LucideIcon::Terminal)
                            .xsmall()
                            .text_color(if is_active {
                                cx.theme().primary
                            } else {
                                cx.theme().muted_foreground
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if is_active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active {
                                cx.theme().foreground
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(tab.title.clone()),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("bottom-term-close-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::X)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_bottom_terminal_tab(idx, cx);
                            })),
                    ),
            );
        }

        let active_id_ctrlc = active_tab.id.clone();
        let active_id_restart = active_tab.id.clone();
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .pt_0p5()
            .border_t_1()
            .border_b_1()
            .border_color(cx.theme().border.opacity(0.55))
            .bg(cx.theme().background)
            .child(tabs_row)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_0p5()
                    .pb_0p5()
                    .child(
                        Button::new("bottom-term-ctrlc")
                            .ghost()
                            .xsmall()
                            .label("^C")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) = this.pty_sessions.get_mut(&active_id_ctrlc) {
                                    s.write_bytes(b"\x03");
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("bottom-term-restart")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::RefreshCw)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.restart_pty_session(&active_id_restart, window, cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-new")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Plus)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.spawn_bottom_terminal_tab(Some(window), cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-split-btn")
                            .ghost()
                            .xsmall()
                            .selected(has_split)
                            .icon(LucideIcon::Columns2)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.split_active_terminal(window, cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-center-btn")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::PanelTop)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_center_terminal(window, cx);
                            })),
                    )
                    .child(
                        Button::new("bottom-term-zoom-btn")
                            .ghost()
                            .xsmall()
                            .selected(self.terminal_zoomed)
                            .icon(if self.terminal_zoomed {
                                LucideIcon::Minimize2
                            } else {
                                LucideIcon::Maximize2
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.terminal_zoomed = !this.terminal_zoomed;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("bottom-term-close-panel")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::X)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.terminal_open = false;
                                this.terminal_zoomed = false;
                                cx.notify();
                            })),
                    ),
            );

        let left_el =
            self.render_pty_session_element_with_header(&active_tab.id, false, window, cx)?;
        let body = if active_tab.splits.is_empty() {
            left_el
        } else {
            let mut split = h_resizable("bottom-term-split")
                .child(resizable_panel().child(div().size_full().overflow_hidden().child(left_el)));
            for split_id in &active_tab.splits {
                if let Some(el) =
                    self.render_pty_session_element_with_header(split_id, false, window, cx)
                {
                    split = split.child(
                        resizable_panel().child(div().size_full().overflow_hidden().child(el)),
                    );
                }
            }
            split.into_any_element()
        };

        Some(
            div()
                .size_full()
                .v_flex()
                .overflow_hidden()
                .child(header)
                .child(div().flex_1().min_h_0().overflow_hidden().child(body))
                .into_any_element(),
        )
    }

    pub(crate) fn render_pty_session_element(
        &self,
        session_id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.render_pty_session_element_with_header(session_id, true, window, cx)
    }

    pub(crate) fn render_pty_session_element_with_header(
        &self,
        session_id: &str,
        show_header: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tid_restart = session_id.to_owned();
        let tid_ctrl_c = tid_restart.clone();
        let tid_key = tid_restart.clone();
        let tid_down = tid_restart.clone();
        let tid_move = tid_restart.clone();
        let tid_up = tid_restart.clone();
        let tid_scroll = tid_restart.clone();

        let font_style = TerminalFontStyle {
            font_family: self
                .config
                .terminal
                .font_family
                .clone()
                .or_else(|| self.config.editor.font_family.clone())
                .map(Into::into),
            font_size_px: f32::from(self.config.terminal.font_size_px),
            font_weight: self.config.terminal.font_weight,
        };

        self.pty_sessions.get(session_id).map(|session| {
            session
                .render(
                    window,
                    show_header,
                    font_style,
                    move |this: &mut Self, win, cx| {
                        this.restart_pty_session(&tid_restart, win, cx);
                    },
                    move |this: &mut Self, _, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_ctrl_c) {
                            s.write_bytes(b"\x03");
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, event, _, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_key)
                            && s.handle_key_down(event, cx)
                        {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, event, win, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_down) {
                            s.focus_handle.focus(win, cx);
                            s.start_selection(event);
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, event, _, cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_move) {
                            s.update_selection(event);
                            cx.notify();
                        }
                    },
                    move |this: &mut Self, _, _cx| {
                        if let Some(s) = this.pty_sessions.get_mut(&tid_up) {
                            s.end_selection();
                        }
                    },
                    move |this: &mut Self, event, _, cx| {
                        let delta_y: f32 = event.delta.pixel_delta(px(18.0)).y.into();
                        let lines = if delta_y > 0.0 { 3 } else { -3 };
                        if let Some(s) = this.pty_sessions.get_mut(&tid_scroll) {
                            s.scroll_by(lines);
                            cx.notify();
                        }
                    },
                    cx,
                )
                .into_any_element()
        })
    }
}
