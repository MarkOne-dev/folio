//! Real interactive PTY terminal backed by `portable-pty`, `alacritty_terminal`,
//! and a GPUI `canvas` grid renderer with exact monospace cell metrics.

use std::io::{Read as _, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use alacritty_terminal::event::{Event as AlacEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point as AlacPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Color as AnsiColor, CursorShape, NamedColor, Processor, StdSyncHandler,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::{
    Animation, AnimationExt as _, Bounds, ClipboardItem, Context, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, ScrollEvent, ShapedLine, SharedString, Styled as _,
    Task, TextAlign, TextRun, UnderlineStyle, Window, canvas, div, ease_in_out, fill, font, point,
    px, rgb, rgba, size,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Default terminal columns before first layout pass.
const DEFAULT_COLS: usize = 80;
/// Default terminal rows before first layout pass.
const DEFAULT_LINES: usize = 24;

#[derive(Clone, Copy)]
struct TermDimensions {
    cols: usize,
    lines: usize,
}

impl Dimensions for TermDimensions {
    fn total_lines(&self) -> usize {
        self.lines
    }

    fn screen_lines(&self) -> usize {
        self.lines
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

/// Bridges `alacritty_terminal` events (including `PtyWrite` capability replies) to the PTY and UI.
struct FolioEventProxy {
    wakeup_tx: tokio::sync::mpsc::UnboundedSender<()>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl EventListener for FolioEventProxy {
    fn send_event(&self, event: AlacEvent) {
        match event {
            AlacEvent::PtyWrite(text) => {
                if let Ok(mut writer) = self.writer.lock() {
                    let _ = writer.write_all(text.as_bytes());
                    let _ = writer.flush();
                }
            }
            AlacEvent::Wakeup | AlacEvent::Title(_) | AlacEvent::Bell => {
                let _ = self.wakeup_tx.send(());
            }
            _ => {}
        }
    }
}

/// Shared layout metrics updated during `prepaint` so mouse coordinates map accurately to cells.
#[derive(Clone, Copy, Default)]
struct TerminalLayoutMetrics {
    origin_x: f32,
    origin_y: f32,
    cell_width: f32,
    line_height: f32,
    cols: usize,
    lines: usize,
}

struct PrepaintedTerminal {
    bg_quads: Vec<(Bounds<Pixels>, Hsla)>,
    shaped_rows: Vec<(gpui_kit::Point<Pixels>, ShapedLine)>,
    cursor_quad: Option<(Bounds<Pixels>, Hsla)>,
    line_height: Pixels,
}

/// Live PTY session using `alacritty_terminal` and `portable-pty`.
pub struct PtyTerminalSession {
    /// Unique identifier (matches the owning thread or dock ID).
    pub id: String,
    /// Display title for the session header.
    pub title: String,
    /// Optional command launched inside the PTY (`None` spawns the user's login shell).
    pub command: Option<String>,
    /// Working directory where the PTY was started.
    pub cwd: PathBuf,
    /// Focus handle for routing keyboard events to this terminal.
    pub focus_handle: FocusHandle,
    term: Arc<Mutex<Term<FolioEventProxy>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    metrics: Arc<Mutex<TerminalLayoutMetrics>>,
    exited: Arc<AtomicBool>,
    exit_status: Arc<Mutex<Option<String>>>,
    selecting: bool,
    _wakeup_task: Task<()>,
}

/// Typography settings applied when rendering a [`PtyTerminalSession`].
#[derive(Debug, Clone)]
#[expect(clippy::struct_field_names)]
pub struct TerminalFontStyle {
    /// Optional monospace font family override (`None` = theme mono font).
    pub font_family: Option<SharedString>,
    /// Font size in logical pixels.
    pub font_size_px: f32,
    /// Font weight (`100`..=`900`).
    pub font_weight: u16,
}

impl PtyTerminalSession {
    /// Spawns a new interactive PTY session in `cwd`.
    #[expect(clippy::too_many_lines)]
    pub fn spawn<T: 'static>(
        id: impl Into<String>,
        title: impl Into<String>,
        command: Option<String>,
        cwd: PathBuf,
        cx: &mut Context<T>,
    ) -> Result<Self, String> {
        let pty_system = native_pty_system();
        #[expect(clippy::cast_possible_truncation)]
        let pty_size = PtySize {
            rows: DEFAULT_LINES as u16,
            cols: DEFAULT_COLS as u16,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = pty_system
            .openpty(pty_size)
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
        let writer = Arc::new(Mutex::new(writer));
        let master = Arc::new(Mutex::new(pair.master));

        let (notify_tx, mut notify_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let proxy = FolioEventProxy {
            wakeup_tx: notify_tx.clone(),
            writer: Arc::clone(&writer),
        };
        let term_config = TermConfig {
            scrolling_history: 5000,
            ..TermConfig::default()
        };
        let dims = TermDimensions {
            cols: DEFAULT_COLS,
            lines: DEFAULT_LINES,
        };
        let term = Arc::new(Mutex::new(Term::new(term_config, &dims, proxy)));

        let exited = Arc::new(AtomicBool::new(false));
        let exit_status = Arc::new(Mutex::new(None));

        let reader_term = Arc::clone(&term);
        let reader_exited = Arc::clone(&exited);
        let reader_status = Arc::clone(&exit_status);
        let reader_notify = notify_tx;
        std::thread::spawn(move || {
            let mut processor: Processor<StdSyncHandler> = Processor::new();
            let mut buf = [0_u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut guard) = reader_term.lock() {
                            processor.advance(&mut *guard, &buf[..n]);
                        }
                        let _ = reader_notify.send(());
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
            let _ = reader_notify.send(());
        });

        let wakeup_task = cx.spawn(async move |this, cx| {
            while notify_rx.recv().await.is_some() {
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
            term,
            writer,
            master,
            metrics: Arc::new(Mutex::new(TerminalLayoutMetrics::default())),
            exited,
            exit_status,
            selecting: false,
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

    /// Writes raw bytes to the PTY stdin and resets scrollback to live output.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || self.has_exited() {
            return;
        }
        if let Ok(mut term) = self.term.lock() {
            term.scroll_display(Scroll::Bottom);
        }
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.write_all(bytes);
            let _ = writer.flush();
        }
    }

    /// Scrolls the terminal display by `delta_lines` (positive scrolls up into history).
    pub fn scroll_by(&mut self, delta_lines: i32) {
        if let Ok(mut term) = self.term.lock() {
            term.scroll_display(Scroll::Delta(delta_lines));
        }
    }

    /// Copies the currently selected terminal text to the system clipboard.
    pub fn copy_selection<T: 'static>(&self, cx: &mut Context<T>) -> bool {
        let selected = self
            .term
            .lock()
            .ok()
            .and_then(|term| term.selection_to_string());
        if let Some(text) = selected.filter(|s| !s.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            return true;
        }
        false
    }

    /// Pastes text from the system clipboard into the PTY.
    pub fn paste_clipboard<T: 'static>(&mut self, cx: &mut Context<T>) -> bool {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return false;
        };
        if text.is_empty() {
            return false;
        }
        let bracketed = self
            .term
            .lock()
            .is_ok_and(|t| t.mode().contains(TermMode::BRACKETED_PASTE));
        if bracketed {
            let mut payload = Vec::with_capacity(text.len() + 12);
            payload.extend_from_slice(b"\x1b[200~");
            payload.extend_from_slice(text.as_bytes());
            payload.extend_from_slice(b"\x1b[201~");
            self.write_bytes(&payload);
        } else {
            self.write_bytes(text.as_bytes());
        }
        true
    }

    /// Begins a mouse text selection at `event.position`.
    pub fn start_selection(&mut self, event: &MouseDownEvent) {
        self.selecting = true;
        if let Some(point) = self.pixel_to_point(event.position)
            && let Ok(mut term) = self.term.lock()
        {
            let sel_type = match event.click_count {
                2 => SelectionType::Semantic,
                3 => SelectionType::Lines,
                _ => SelectionType::Simple,
            };
            term.selection = Some(Selection::new(sel_type, point, Side::Left));
        }
    }

    /// Extends an active mouse selection while dragging.
    pub fn update_selection(&mut self, event: &MouseMoveEvent) {
        if !self.selecting {
            return;
        }
        if let Some(point) = self.pixel_to_point(event.position)
            && let Ok(mut term) = self.term.lock()
            && let Some(selection) = term.selection.as_mut()
        {
            selection.update(point, Side::Right);
        }
    }

    /// Ends mouse text selection.
    pub fn end_selection(&mut self) {
        self.selecting = false;
    }

    fn pixel_to_point(&self, pos: gpui_kit::Point<Pixels>) -> Option<AlacPoint> {
        let metrics = self.metrics.lock().ok()?;
        if metrics.cell_width <= 0.0 || metrics.line_height <= 0.0 || metrics.cols == 0 {
            return None;
        }
        let rel_x = (f32::from(pos.x) - metrics.origin_x).max(0.0);
        let rel_y = (f32::from(pos.y) - metrics.origin_y).max(0.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let col = (rel_x / metrics.cell_width)
            .floor()
            .clamp(0.0, (metrics.cols.saturating_sub(1)) as f32) as usize;
        #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let screen_line = (rel_y / metrics.line_height)
            .floor()
            .clamp(0.0, (metrics.lines.saturating_sub(1)) as f32) as i32;
        let display_offset = self.term.lock().map_or(0_i32, |t| {
            i32::try_from(t.grid().display_offset()).unwrap_or(0)
        });
        Some(AlacPoint::new(
            Line(screen_line - display_offset),
            Column(col),
        ))
    }

    /// Translates a GPUI `KeyDownEvent` into VT/ANSI bytes (or copy/paste shortcuts).
    pub fn handle_key_down<T: 'static>(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<T>,
    ) -> bool {
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();

        if mods.control && mods.shift && key.eq_ignore_ascii_case("c") {
            return self.copy_selection(cx);
        }
        if mods.control && mods.shift && key.eq_ignore_ascii_case("v") {
            return self.paste_clipboard(cx);
        }

        let app_cursor = self
            .term
            .lock()
            .is_ok_and(|t| t.mode().contains(TermMode::APP_CURSOR));

        let Some(bytes) = encode_keystroke(event, app_cursor) else {
            return false;
        };
        self.write_bytes(&bytes);
        true
    }

    /// Renders the terminal header and GPU-canvas VT grid.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::similar_names
    )]
    pub fn render<T: 'static>(
        &self,
        window: &Window,
        show_header: bool,
        font_style: TerminalFontStyle,
        on_restart: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
        on_ctrl_c: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
        on_key_down: impl Fn(&mut T, &KeyDownEvent, &mut Window, &mut Context<T>) + 'static,
        on_mouse_down: impl Fn(&mut T, &MouseDownEvent, &mut Window, &mut Context<T>) + 'static,
        on_mouse_move: impl Fn(&mut T, &MouseMoveEvent, &mut Window, &mut Context<T>) + 'static,
        on_mouse_up: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
        on_scroll: impl Fn(&mut T, &ScrollEvent, &mut Window, &mut Context<T>) + 'static,
        cx: &mut Context<T>,
    ) -> impl IntoElement {
        let exited = self.has_exited();
        let exit_label = self.exit_status_label();
        let is_focused = self.focus_handle.is_focused(window);

        let term_fg = cx.theme().foreground;
        let term_bg = cx.theme().background;
        let cursor_color = cx.theme().primary;
        let selection_bg: Hsla = rgba(0x3b82_f644).into();
        let mono_font_name = font_style
            .font_family
            .unwrap_or_else(|| cx.theme().mono_font_family.clone());
        let term_font_size = font_style.font_size_px.clamp(10.0, 24.0);
        let term_font_weight = font_style.font_weight.clamp(100, 900);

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

        let display_offset = self.term.lock().map_or(0, |t| t.grid().display_offset());

        let term_arc = Arc::clone(&self.term);
        let master_arc = Arc::clone(&self.master);
        let metrics_arc = Arc::clone(&self.metrics);

        let grid_canvas = canvas(
            move |bounds, window, _cx| {
                prepare_terminal_paint(
                    bounds,
                    &term_arc,
                    &master_arc,
                    &metrics_arc,
                    &mono_font_name,
                    term_font_size,
                    term_font_weight,
                    term_fg,
                    cursor_color,
                    selection_bg,
                    is_focused,
                    window,
                )
            },
            move |_bounds, pre, window, cx| {
                for (quad_bounds, bg) in pre.bg_quads {
                    window.paint_quad(fill(quad_bounds, bg));
                }
                for (origin, shaped) in pre.shaped_rows {
                    let _ =
                        shaped.paint(origin, pre.line_height, TextAlign::Left, None, window, cx);
                }
                if let Some((quad_bounds, bg)) = pre.cursor_quad {
                    window.paint_quad(fill(quad_bounds, bg));
                }
            },
        )
        .size_full();

        let header = show_header.then(|| {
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
                        .child(if exited {
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(status_dot_color)
                                .into_any_element()
                        } else {
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(status_dot_color)
                                .with_animation(
                                    "term-live-dot",
                                    Animation::new(Duration::from_secs_f32(1.8))
                                        .repeat()
                                        .with_easing(ease_in_out),
                                    |this, delta| {
                                        let pulse = 1.0 - (delta - 0.5).abs() * 0.9;
                                        this.opacity(pulse.clamp(0.5, 1.0))
                                    },
                                )
                                .into_any_element()
                        })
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
                        .children((display_offset > 0).then(|| {
                            div()
                                .text_xs()
                                .px_1()
                                .rounded(px(4.0))
                                .bg(cx.theme().muted)
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("+{display_offset}"))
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
                )
        });

        div()
            .id(SharedString::from(format!("pty-terminal-{}", self.id)))
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(term_bg)
            .children(header)
            .child(
                div()
                    .id(SharedString::from(format!("pty-surface-{}", self.id)))
                    .track_focus(&self.focus_handle)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .p_1p5()
                    .bg(term_bg)
                    .border_1()
                    .border_color(if is_focused {
                        cx.theme().ring
                    } else {
                        rgba(0x0000_0000).into()
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event, window, cx| {
                            on_mouse_down(this, event, window, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, event, window, cx| {
                        on_mouse_move(this, event, window, cx);
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            on_mouse_up(this, window, cx);
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        on_key_down(this, event, window, cx);
                    }))
                    .on_scroll(cx.listener(move |this, event, window, cx| {
                        on_scroll(this, event, window, cx);
                    }))
                    .child(grid_canvas),
            )
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names
)]
fn prepare_terminal_paint(
    bounds: Bounds<Pixels>,
    term_arc: &Arc<Mutex<Term<FolioEventProxy>>>,
    master_arc: &Arc<Mutex<Box<dyn MasterPty + Send>>>,
    metrics_arc: &Arc<Mutex<TerminalLayoutMetrics>>,
    mono_font_name: &SharedString,
    font_size_px: f32,
    font_weight: u16,
    default_fg: Hsla,
    cursor_color: Hsla,
    selection_bg: Hsla,
    is_focused: bool,
    window: &Window,
) -> PrepaintedTerminal {
    let font_size = px(font_size_px);
    let line_height = px((font_size_px * 1.4).round().max(font_size_px + 4.0));
    let mut base_font = font(mono_font_name.clone());
    base_font.weight = FontWeight(f32::from(font_weight));

    let sample_run = TextRun {
        len: 1,
        font: base_font.clone(),
        color: default_fg,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let sample = window
        .text_system()
        .shape_line("M".into(), font_size, &[sample_run], None);
    let cell_width = sample.width.max(px(6.0));

    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cols = (f32::from(bounds.size.width) / f32::from(cell_width))
        .floor()
        .clamp(16.0, 300.0) as usize;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lines = (f32::from(bounds.size.height) / f32::from(line_height))
        .floor()
        .clamp(4.0, 140.0) as usize;

    if let Ok(mut metrics) = metrics_arc.lock() {
        let size_changed = metrics.cols != cols || metrics.lines != lines;
        metrics.origin_x = f32::from(bounds.origin.x);
        metrics.origin_y = f32::from(bounds.origin.y);
        metrics.cell_width = f32::from(cell_width);
        metrics.line_height = f32::from(line_height);
        metrics.cols = cols;
        metrics.lines = lines;

        if size_changed {
            #[expect(clippy::cast_possible_truncation)]
            if let Ok(master) = master_arc.lock() {
                let _ = master.resize(PtySize {
                    rows: lines as u16,
                    cols: cols as u16,
                    pixel_width: 0,
                    pixel_height: 0,
                });
            }
            if let Ok(mut term) = term_arc.lock() {
                term.resize(TermDimensions { cols, lines });
            }
        }
    }

    let mut bg_quads = Vec::new();
    let mut shaped_rows = Vec::with_capacity(lines);
    let mut cursor_quad = None;

    let Ok(term) = term_arc.lock() else {
        return PrepaintedTerminal {
            bg_quads,
            shaped_rows,
            cursor_quad,
            line_height,
        };
    };

    let content = term.renderable_content();
    let display_offset = i32::try_from(content.display_offset).unwrap_or(0);
    let selection = content.selection;
    let cursor = content.cursor;

    let mut rows_text: Vec<String> = vec![String::with_capacity(cols); lines];
    let mut rows_runs: Vec<Vec<TextRun>> = vec![Vec::new(); lines];

    for indexed in content.display_iter {
        let row_idx = indexed.point.line.0 + display_offset;
        if row_idx < 0 {
            continue;
        }
        #[expect(clippy::cast_sign_loss)]
        let row_usize = row_idx as usize;
        if row_usize >= lines {
            continue;
        }
        let col_usize = indexed.point.column.0;
        if col_usize >= cols {
            continue;
        }

        let cell = indexed.cell;
        if cell.flags.contains(CellFlags::WIDE_CHAR_SPACER) {
            continue;
        }

        let is_selected =
            selection.is_some_and(|sel| sel.contains_cell(&indexed, cursor.point, cursor.shape));

        let mut fg = ansi_color_to_hsla(cell.fg, default_fg);
        let mut bg = ansi_color_to_hsla_opt(cell.bg, default_fg);
        if cell.flags.contains(CellFlags::INVERSE) {
            let inv_fg = bg.unwrap_or(default_fg);
            let inv_bg = fg;
            fg = inv_fg;
            bg = Some(inv_bg);
        }
        if is_selected {
            bg = Some(selection_bg);
        }

        if let Some(cell_bg) = bg {
            #[expect(clippy::cast_precision_loss)]
            let x = bounds.origin.x + cell_width * (col_usize as f32);
            #[expect(clippy::cast_precision_loss)]
            let y = bounds.origin.y + line_height * (row_usize as f32);
            let w = if cell.flags.contains(CellFlags::WIDE_CHAR) {
                cell_width * 2.0
            } else {
                cell_width
            };
            bg_quads.push((Bounds::new(point(x, y), size(w, line_height)), cell_bg));
        }

        let ch = if cell.c == '\0' { ' ' } else { cell.c };
        let ch_len = ch.len_utf8();
        rows_text[row_usize].push(ch);

        let mut run_font = base_font.clone();
        if cell.flags.contains(CellFlags::BOLD) {
            run_font.weight = FontWeight::BOLD;
        }
        if cell.flags.contains(CellFlags::ITALIC) {
            run_font.style = gpui_kit::FontStyle::Italic;
        }
        let underline = cell
            .flags
            .contains(CellFlags::UNDERLINE)
            .then_some(UnderlineStyle {
                thickness: px(1.0),
                color: Some(fg),
                wavy: false,
            });

        let runs = &mut rows_runs[row_usize];
        if let Some(last) = runs.last_mut()
            && last.color == fg
            && last.font == run_font
            && last.underline == underline
        {
            last.len += ch_len;
        } else {
            runs.push(TextRun {
                len: ch_len,
                font: run_font,
                color: fg,
                background_color: None,
                underline,
                strikethrough: None,
            });
        }
    }

    for (row_idx, (text, runs)) in rows_text.into_iter().zip(rows_runs).enumerate() {
        if text.is_empty() || runs.is_empty() {
            continue;
        }
        #[expect(clippy::cast_precision_loss)]
        let origin = point(
            bounds.origin.x,
            bounds.origin.y + line_height * (row_idx as f32),
        );
        let shaped = window.text_system().shape_line(
            SharedString::from(text),
            font_size,
            &runs,
            Some(cell_width),
        );
        shaped_rows.push((origin, shaped));
    }

    if cursor.shape != CursorShape::Hidden {
        let cursor_row = cursor.point.line.0 + display_offset;
        if cursor_row >= 0 {
            #[expect(clippy::cast_sign_loss)]
            let row_usize = cursor_row as usize;
            let col_usize = cursor.point.column.0;
            if row_usize < lines && col_usize < cols {
                #[expect(clippy::cast_precision_loss)]
                let x = bounds.origin.x + cell_width * (col_usize as f32);
                #[expect(clippy::cast_precision_loss)]
                let y = bounds.origin.y + line_height * (row_usize as f32);
                let mut color = cursor_color;
                if is_focused {
                    color.a = 0.65;
                } else {
                    color.a = 0.35;
                }
                let q = match cursor.shape {
                    CursorShape::Beam => Bounds::new(point(x, y), size(px(2.0), line_height)),
                    CursorShape::Underline => Bounds::new(
                        point(x, y + line_height - px(2.0)),
                        size(cell_width, px(2.0)),
                    ),
                    _ => Bounds::new(point(x, y), size(cell_width, line_height)),
                };
                cursor_quad = Some((q, color));
            }
        }
    }

    PrepaintedTerminal {
        bg_quads,
        shaped_rows,
        cursor_quad,
        line_height,
    }
}

fn ansi_color_to_hsla(color: AnsiColor, default_fg: Hsla) -> Hsla {
    ansi_color_to_hsla_opt(color, default_fg).unwrap_or(default_fg)
}

fn ansi_color_to_hsla_opt(color: AnsiColor, default_fg: Hsla) -> Option<Hsla> {
    match color {
        AnsiColor::Named(named) => named_color_to_hsla(named, default_fg),
        AnsiColor::Spec(rgb_val) => {
            let hex =
                (u32::from(rgb_val.r) << 16) | (u32::from(rgb_val.g) << 8) | u32::from(rgb_val.b);
            Some(rgb(hex).into())
        }
        AnsiColor::Indexed(idx) => Some(ansi_256_to_hsla(idx)),
    }
}

fn named_color_to_hsla(named: NamedColor, default_fg: Hsla) -> Option<Hsla> {
    match named {
        NamedColor::Background => None,
        NamedColor::Foreground | NamedColor::Cursor | NamedColor::DimForeground => Some(default_fg),
        NamedColor::Black | NamedColor::DimBlack => Some(rgb(0x001e_1e2e).into()),
        NamedColor::Red | NamedColor::DimRed | NamedColor::BrightRed => {
            Some(rgb(0x00f3_8ba8).into())
        }
        NamedColor::Green | NamedColor::DimGreen | NamedColor::BrightGreen => {
            Some(rgb(0x00a6_e3a1).into())
        }
        NamedColor::Yellow | NamedColor::DimYellow | NamedColor::BrightYellow => {
            Some(rgb(0x00f9_e2af).into())
        }
        NamedColor::Blue | NamedColor::DimBlue | NamedColor::BrightBlue => {
            Some(rgb(0x0089_b4fa).into())
        }
        NamedColor::Magenta | NamedColor::DimMagenta | NamedColor::BrightMagenta => {
            Some(rgb(0x00cb_a6f7).into())
        }
        NamedColor::Cyan | NamedColor::DimCyan | NamedColor::BrightCyan => {
            Some(rgb(0x0094_e2d5).into())
        }
        NamedColor::White | NamedColor::DimWhite => Some(rgb(0x00cd_d6f4).into()),
        NamedColor::BrightBlack => Some(rgb(0x0058_5b70).into()),
        NamedColor::BrightWhite | NamedColor::BrightForeground => Some(rgb(0x00ff_ffff).into()),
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
