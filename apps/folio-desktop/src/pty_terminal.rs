//! Real interactive PTY terminal session and GPUI renderer backed by `portable-pty` and `vt100`.

use std::io::{Read as _, Write};
use std::num::NonZeroU16;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::{
    Context, FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseDownEvent, ParentElement as _, ScrollEvent, SharedString, Styled as _, Task, Window, div,
    px, rgb, rgba,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Default terminal columns before layout sizing.
const DEFAULT_COLS: u16 = 72;
/// Default terminal rows before layout sizing.
const DEFAULT_ROWS: u16 = 32;
/// Scrollback buffer depth in lines.
const SCROLLBACK_LEN: usize = 2000;

/// Live PTY session state shared between the UI and the background reader thread.
pub struct PtyTerminalSession {
    /// Unique identifier (matches the Agent Panel thread ID).
    pub id: String,
    /// Display title for the session header.
    pub title: String,
    /// Optional command launched inside the PTY (`None` spawns the user's login shell).
    pub command: Option<String>,
    /// Working directory where the PTY was started.
    pub cwd: PathBuf,
    /// Focus handle for routing keyboard events to this terminal.
    pub focus_handle: FocusHandle,
    parser: Arc<Mutex<vt100::Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    exited: Arc<AtomicBool>,
    exit_status: Arc<Mutex<Option<String>>>,
    rows: u16,
    cols: u16,
    scroll_offset: usize,
    _wakeup_task: Task<()>,
}

/// Styled run of characters within a single terminal row.
struct TerminalRun {
    text: String,
    fg: Hsla,
    bg: Option<Hsla>,
    bold: bool,
    italic: bool,
    underline: bool,
}

impl PtyTerminalSession {
    /// Spawns a new interactive PTY session in `cwd`.
    ///
    /// When `command` is `None`, the user's default shell (`$SHELL` or `/bin/bash`) is started.
    /// When `command` is `Some(cmd)`, it runs inside an interactive/login shell so tools in
    /// `~/.local/bin`, `~/.cargo/bin`, `nvm`, etc. resolve properly.
    #[expect(clippy::too_many_lines)]
    pub fn spawn<T: 'static>(
        id: impl Into<String>,
        title: impl Into<String>,
        command: Option<String>,
        cwd: PathBuf,
        cx: &mut Context<T>,
    ) -> Result<Self, String> {
        let pty_system = native_pty_system();
        let size = PtySize {
            rows: DEFAULT_ROWS,
            cols: DEFAULT_COLS,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = pty_system
            .openpty(size)
            .map_err(|err| format!("Failed to open PTY: {err}"))?;

        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/bin/bash".to_owned());

        let mut cmd_builder = match command.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(cmd) => {
                let mut builder = CommandBuilder::new(&shell);
                builder.arg("-lc");
                builder.arg(cmd);
                builder
            }
            None => CommandBuilder::new(&shell),
        };
        cmd_builder.cwd(&cwd);
        cmd_builder.env("TERM", "xterm-256color");
        cmd_builder.env("COLORTERM", "truecolor");

        let mut child = pair
            .slave
            .spawn_command(cmd_builder)
            .map_err(|err| format!("Failed to spawn PTY process: {err}"))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| format!("Failed to clone PTY reader: {err}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|err| format!("Failed to acquire PTY writer: {err}"))?;

        let rows_nz = NonZeroU16::new(DEFAULT_ROWS).unwrap_or(NonZeroU16::MIN);
        let cols_nz = NonZeroU16::new(DEFAULT_COLS).unwrap_or(NonZeroU16::MIN);
        let parser = Arc::new(Mutex::new(vt100::Parser::new(
            rows_nz,
            cols_nz,
            SCROLLBACK_LEN,
        )));
        let exited = Arc::new(AtomicBool::new(false));
        let exit_status = Arc::new(Mutex::new(None));

        let (notify_tx, mut notify_rx) = tokio::sync::mpsc::unbounded_channel::<()>();

        let reader_parser = Arc::clone(&parser);
        let reader_exited = Arc::clone(&exited);
        let reader_status = Arc::clone(&exit_status);
        std::thread::spawn(move || {
            let mut buf = [0_u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut guard) = reader_parser.lock() {
                            guard.process(&buf[..n]);
                        }
                        let _ = notify_tx.send(());
                    }
                }
            }
            let status_text = match child.wait() {
                Ok(status) => format!("exited ({})", status.exit_code()),
                Err(err) => format!("exited ({err})"),
            };
            if let Ok(mut guard) = reader_status.lock() {
                *guard = Some(status_text);
            }
            reader_exited.store(true, Ordering::Release);
            let _ = notify_tx.send(());
        });

        let wakeup_task = cx.spawn(async move |this, cx| {
            while notify_rx.recv().await.is_some() {
                // Drain any queued bursts over a tiny window so rapid TUI redraws coalesce cleanly.
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                while notify_rx.try_recv().is_ok() {}
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });

        Ok(Self {
            id: id.into(),
            title: title.into(),
            command,
            cwd,
            focus_handle: cx.focus_handle(),
            parser,
            writer: Arc::new(Mutex::new(writer)),
            master: Arc::new(Mutex::new(pair.master)),
            exited,
            exit_status,
            rows: DEFAULT_ROWS,
            cols: DEFAULT_COLS,
            scroll_offset: 0,
            _wakeup_task: wakeup_task,
        })
    }

    /// Returns whether the underlying PTY process has exited.
    #[must_use]
    pub fn has_exited(&self) -> bool {
        self.exited.load(Ordering::Acquire)
    }

    /// Returns the human-readable exit status once the process has terminated.
    #[must_use]
    pub fn exit_status_label(&self) -> Option<String> {
        self.exit_status.lock().ok().and_then(|guard| guard.clone())
    }

    /// Writes raw bytes to the PTY stdin.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || self.has_exited() {
            return;
        }
        self.scroll_offset = 0;
        if let Ok(mut parser) = self.parser.lock() {
            parser.screen_mut().set_scrollback(0);
        }
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.write_all(bytes);
            let _ = writer.flush();
        }
    }

    /// Resizes the PTY and `vt100` parser if `rows` or `cols` changed.
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(6);
        let cols = cols.max(20);
        if self.rows == rows && self.cols == cols {
            return;
        }
        self.rows = rows;
        self.cols = cols;
        if let Ok(master) = self.master.lock() {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        if let Ok(mut parser) = self.parser.lock()
            && let (Some(rows_nz), Some(cols_nz)) = (NonZeroU16::new(rows), NonZeroU16::new(cols))
        {
            parser.screen_mut().set_size(rows_nz, cols_nz);
        }
    }

    /// Scrolls the terminal scrollback by `delta_lines` (positive scrolls up into history).
    pub fn scroll_by(&mut self, delta_lines: isize) {
        let next = if delta_lines >= 0 {
            self.scroll_offset
                .saturating_add(delta_lines.unsigned_abs())
        } else {
            self.scroll_offset
                .saturating_sub(delta_lines.unsigned_abs())
        };
        if let Ok(mut parser) = self.parser.lock() {
            parser.screen_mut().set_scrollback(next);
            self.scroll_offset = parser.screen().scrollback();
        }
    }

    /// Translates a GPUI `KeyDownEvent` into VT/ANSI bytes and writes them to the PTY.
    ///
    /// Returns `true` if the key event was handled.
    pub fn handle_key_down(&mut self, event: &KeyDownEvent) -> bool {
        let app_cursor = self
            .parser
            .lock()
            .is_ok_and(|p| p.screen().application_cursor());

        let Some(bytes) = encode_keystroke(event, app_cursor) else {
            return false;
        };
        self.write_bytes(&bytes);
        true
    }

    /// Renders the terminal header + interactive VT screen grid.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::similar_names
    )]
    pub fn render<T: 'static>(
        &self,
        panel_width: f32,
        window: &Window,
        on_restart: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
        on_ctrl_c: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
        on_key_down: impl Fn(&mut T, &KeyDownEvent, &mut Window, &mut Context<T>) + 'static,
        on_focus: impl Fn(&mut T, &MouseDownEvent, &mut Window, &mut Context<T>) + 'static,
        on_scroll: impl Fn(&mut T, &ScrollEvent, &mut Window, &mut Context<T>) + 'static,
        cx: &mut Context<T>,
    ) -> impl IntoElement {
        let exited = self.has_exited();
        let exit_label = self.exit_status_label();
        let is_focused = self.focus_handle.is_focused(window);

        let term_fg = cx.theme().foreground;
        let term_bg = cx.theme().background;
        let cursor_bg = cx.theme().primary;
        let cursor_fg = cx.theme().primary_foreground;
        let mono_font = cx.theme().mono_font_family.clone();

        let (rows_data, scrollback_pos) = if let Ok(guard) = self.parser.lock() {
            let screen = guard.screen();
            (
                collect_screen_rows(screen, term_fg, cursor_bg, cursor_fg, is_focused),
                screen.scrollback(),
            )
        } else {
            (Vec::new(), 0)
        };

        let status_dot_color = if exited {
            cx.theme().muted_foreground
        } else {
            rgb(0x0022_c55e).into()
        };

        let cwd_label = self.cwd.file_name().map_or_else(
            || self.cwd.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );

        let subtitle = match (&self.command, exit_label) {
            (Some(cmd), Some(status)) => format!("{cmd} · {status}"),
            (Some(cmd), None) => format!("{cmd} · {cwd_label}"),
            (None, Some(status)) => format!("shell · {status}"),
            (None, None) => cwd_label,
        };

        div()
            .id(SharedString::from(format!("pty-terminal-{}", self.id)))
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(term_bg)
            .child(
                // Compact terminal status/control bar
                div()
                    .w_full()
                    .px_2p5()
                    .py_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(div().size(px(7.0)).rounded_full().bg(status_dot_color))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(self.title.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .children((scrollback_pos > 0).then(|| {
                                div()
                                    .text_xs()
                                    .px_1()
                                    .rounded(px(4.0))
                                    .bg(cx.theme().muted)
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("+{scrollback_pos}"))
                            }))
                            .children((!exited).then(|| {
                                Button::new(SharedString::from(format!("pty-ctrl-c-{}", self.id)))
                                    .ghost()
                                    .xsmall()
                                    .label("^C")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        on_ctrl_c(this, window, cx);
                                    }))
                            }))
                            .child(
                                Button::new(SharedString::from(format!("pty-restart-{}", self.id)))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::RefreshCw)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        on_restart(this, window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                // Interactive terminal surface
                div()
                    .id(SharedString::from(format!("pty-surface-{}", self.id)))
                    .track_focus(&self.focus_handle)
                    .flex_1()
                    .min_h_0()
                    .w(px((panel_width - 2.0).max(160.0)))
                    .overflow_hidden()
                    .px_2()
                    .py_1p5()
                    .bg(term_bg)
                    .border_1()
                    .border_color(if is_focused {
                        cx.theme().ring
                    } else {
                        rgba(0x0000_0000).into()
                    })
                    .font_family(mono_font)
                    .text_size(px(12.5))
                    .line_height(px(16.5))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(move |this, event, window, cx| {
                            on_focus(this, event, window, cx);
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        on_key_down(this, event, window, cx);
                    }))
                    .on_scroll(cx.listener(move |this, event, window, cx| {
                        on_scroll(this, event, window, cx);
                    }))
                    .children(rows_data.into_iter().enumerate().map(|(row_idx, runs)| {
                        div()
                            .id(SharedString::from(format!("pty-row-{}-{row_idx}", self.id)))
                            .w_full()
                            .h(px(16.5))
                            .flex()
                            .flex_row()
                            .items_center()
                            .whitespace_nowrap()
                            .children(runs.into_iter().map(|run| {
                                let mut span =
                                    div().text_color(run.fg).whitespace_nowrap().child(run.text);
                                if let Some(bg) = run.bg {
                                    span = span.bg(bg);
                                }
                                if run.bold {
                                    span = span.font_weight(FontWeight::BOLD);
                                }
                                if run.italic {
                                    span = span.italic();
                                }
                                if run.underline {
                                    span = span.underline();
                                }
                                span
                            }))
                    })),
            )
    }
}

/// Estimates terminal `(rows, cols)` from the available panel width and window height.
#[must_use]
pub fn estimate_pty_dimensions(panel_width: f32, window_height: f32) -> (u16, u16) {
    let inner_w = (panel_width - 20.0).max(160.0);
    let inner_h = (window_height - 150.0).max(120.0);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cols = (inner_w / 7.6).floor().clamp(24.0, 220.0) as u16;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rows = (inner_h / 16.5).floor().clamp(8.0, 100.0) as u16;
    (rows, cols)
}

#[expect(clippy::similar_names)]
fn collect_screen_rows(
    screen: &vt100::Screen,
    base_fg: Hsla,
    caret_bg: Hsla,
    caret_fg: Hsla,
    is_focused: bool,
) -> Vec<Vec<TerminalRun>> {
    let (rows_nz, cols_nz) = screen.size();
    let rows = rows_nz.get();
    let cols = cols_nz.get();
    let (cursor_row, cursor_col) = screen.cursor_position();
    let show_cursor = !screen.hide_cursor() && screen.scrollback() == 0;

    let mut all_rows = Vec::with_capacity(usize::from(rows));
    for row in 0..rows {
        let mut runs: Vec<TerminalRun> = Vec::new();
        for col in 0..cols {
            let cell = screen.cell(row, col);
            let is_cursor = show_cursor && row == cursor_row && col == cursor_col;

            let (ch, mut fg, mut bg, bold, italic, underline) = match cell {
                Some(cell) => {
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let contents = cell.contents();
                    let text_char = if contents.is_empty() {
                        " ".to_owned()
                    } else {
                        contents.to_owned()
                    };
                    let mut fg = vt_color_to_hsla(cell.fgcolor(), base_fg, true);
                    let mut bg = vt_color_to_hsla_opt(cell.bgcolor());
                    if cell.inverse() {
                        let inv_fg = bg.unwrap_or(base_fg);
                        let inv_bg = fg;
                        fg = inv_fg;
                        bg = Some(inv_bg);
                    }
                    (
                        text_char,
                        fg,
                        bg,
                        cell.bold(),
                        cell.italic(),
                        cell.underline(),
                    )
                }
                None => (" ".to_owned(), base_fg, None, false, false, false),
            };

            if is_cursor {
                if is_focused {
                    fg = caret_fg;
                    bg = Some(caret_bg);
                } else {
                    bg = Some(rgba(0xffff_ff33).into());
                }
            }

            if let Some(last) = runs.last_mut()
                && last.fg == fg
                && last.bg == bg
                && last.bold == bold
                && last.italic == italic
                && last.underline == underline
            {
                last.text.push_str(&ch);
            } else {
                runs.push(TerminalRun {
                    text: ch,
                    fg,
                    bg,
                    bold,
                    italic,
                    underline,
                });
            }
        }
        all_rows.push(runs);
    }
    all_rows
}

fn vt_color_to_hsla(color: vt100::Color, default_fg: Hsla, is_fg: bool) -> Hsla {
    vt_color_to_hsla_opt(color).unwrap_or(if is_fg {
        default_fg
    } else {
        rgba(0x0000_0000).into()
    })
}

fn vt_color_to_hsla_opt(color: vt100::Color) -> Option<Hsla> {
    match color {
        vt100::Color::Default => None,
        vt100::Color::Idx(idx) => Some(ansi_256_to_hsla(idx)),
        vt100::Color::Rgb(r, g, b) => {
            let hex = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
            Some(rgb(hex).into())
        }
    }
}

fn ansi_256_to_hsla(idx: u8) -> Hsla {
    const ANSI_16: [u32; 16] = [
        0x001e_1e2e,
        0x00f3_8ba8,
        0x00a6_e3a1,
        0x00f9_e2af,
        0x0089_b4fa,
        0x00cb_a6f7,
        0x0094_e2d5,
        0x00cd_d6f4,
        0x0058_5b70,
        0x00f3_8ba8,
        0x00a6_e3a1,
        0x00f9_e2af,
        0x0089_b4fa,
        0x00cb_a6f7,
        0x0094_e2d5,
        0x00ff_ffff,
    ];
    if idx < 16 {
        return rgb(ANSI_16[usize::from(idx)]).into();
    }
    if idx < 232 {
        let v = idx - 16;
        let r = (v / 36) % 6;
        let g = (v / 6) % 6;
        let b = v % 6;
        let scale = |c: u8| -> u32 { if c == 0 { 0 } else { 55 + u32::from(c) * 40 } };
        let hex = (scale(r) << 16) | (scale(g) << 8) | scale(b);
        return rgb(hex).into();
    }
    let gray = 8 + u32::from(idx - 232) * 10;
    let hex = (gray << 16) | (gray << 8) | gray;
    rgb(hex).into()
}

fn encode_keystroke(event: &KeyDownEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let ks = &event.keystroke;
    let key = ks.key.as_str();
    let mods = ks.modifiers;

    // Control + ASCII letter/symbol combinations
    if mods.control && !mods.alt && !mods.platform && key.len() == 1 {
        let ch = key.as_bytes()[0].to_ascii_lowercase();
        if ch.is_ascii_lowercase() {
            return Some(vec![ch - b'a' + 1]);
        }
        match ch {
            b'[' => return Some(vec![0x1b]),
            b'\\' => return Some(vec![0x1c]),
            b']' => return Some(vec![0x1d]),
            b'^' | b'6' => return Some(vec![0x1e]),
            b'_' | b'-' => return Some(vec![0x1f]),
            b' ' | b'2' => return Some(vec![0x00]),
            _ => {}
        }
    }

    let named: Option<&[u8]> = match key {
        "enter" => Some(b"\r"),
        "backspace" => Some(if mods.alt { b"\x1b\x7f" } else { b"\x7f" }),
        "tab" => Some(if mods.shift { b"\x1b[Z" } else { b"\t" }),
        "escape" => Some(b"\x1b"),
        "space" => Some(b" "),
        "up" => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        "down" => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        "right" => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        "left" => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        "home" => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        "end" => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        "insert" => Some(b"\x1b[2~"),
        "delete" => Some(b"\x1b[3~"),
        "pageup" => Some(b"\x1b[5~"),
        "pagedown" => Some(b"\x1b[6~"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };

    if let Some(seq) = named {
        return Some(seq.to_vec());
    }

    if !mods.control
        && !mods.platform
        && let Some(key_char) = ks.key_char.as_deref()
        && !key_char.is_empty()
    {
        let mut out = Vec::new();
        if mods.alt {
            out.push(0x1b);
        }
        out.extend_from_slice(key_char.as_bytes());
        return Some(out);
    }

    None
}
