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
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Processor, StdSyncHandler,
};
use gpui_kit::{
    ClipboardItem, Context, FocusHandle, KeyDownEvent, MouseDownEvent,
    MouseMoveEvent, Pixels, SharedString,
    Task,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Default terminal columns before first layout pass.
const DEFAULT_COLS: usize = 80;
/// Default terminal rows before first layout pass.
const DEFAULT_LINES: usize = 24;

mod render;

use render::{TerminalLayoutMetrics, encode_keystroke};

#[derive(Clone, Copy)]
pub(super) struct TermDimensions {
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
pub(super) struct FolioEventProxy {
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
    pub(super) term: Arc<Mutex<Term<FolioEventProxy>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    metrics: Arc<Mutex<TerminalLayoutMetrics>>,
    pub(super) exited: Arc<AtomicBool>,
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

        let shell = folio_terminal::infrastructure::resolve_shell(None);

        let mut cmd_builder = match command.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(cmd) => {
                let mut builder = CommandBuilder::new(&shell);
                let shell_lower = std::path::Path::new(&shell)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&shell)
                    .to_ascii_lowercase();
                if shell_lower == "cmd.exe" || shell_lower == "cmd" {
                    builder.arg("/C");
                } else if matches!(
                    shell_lower.as_str(),
                    "powershell.exe" | "powershell" | "pwsh.exe" | "pwsh"
                ) {
                    builder.arg("-Command");
                } else {
                    builder.arg("-lc");
                }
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

    pub(super) fn pixel_to_point(&self, pos: gpui_kit::Point<Pixels>) -> Option<AlacPoint> {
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

}
