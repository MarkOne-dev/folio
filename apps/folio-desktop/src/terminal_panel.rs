//! Integrated command-runner terminal panel with persistent working directory,
//! live streaming output, ANSI stripping, and cross-platform shell execution.

use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};

/// Maximum number of lines retained per terminal entry before truncating oldest lines.
const MAX_OUTPUT_LINES: usize = 500;
/// Maximum number of entries retained in terminal scrollback.
const MAX_ENTRIES: usize = 100;

/// Single command execution record inside the terminal panel.
#[derive(Debug, Clone)]
pub struct TerminalEntry {
    /// Working directory when the command started.
    pub cwd: String,
    /// Raw command string submitted by the user.
    pub command: String,
    /// Captured stdout/stderr output with ANSI escapes stripped.
    pub output: String,
    /// Process exit code once completed (`None` while running).
    pub exit_code: Option<i32>,
}

/// Event emitted from the background shell runner thread.
pub enum TerminalEvent {
    /// Incremental line of stdout or stderr.
    Line(String),
    /// Process finished with an optional exit status code.
    Finished(Option<i32>),
}

/// Persistent state for the integrated terminal panel.
pub struct TerminalState {
    /// Active working directory for subsequent commands.
    pub cwd: PathBuf,
    /// Previous working directory supporting `cd -`.
    pub previous_cwd: Option<PathBuf>,
    /// Scrollback command entries.
    pub entries: Vec<TerminalEntry>,
    /// Submitted command history.
    pub history: Vec<String>,
    /// Cancellation flag shared with the active running command thread.
    pub cancel_flag: Option<Arc<AtomicBool>>,
    /// Whether a command is currently executing.
    pub running: bool,
}

impl Default for TerminalState {
    fn default() -> Self {
        let cwd = std::env::current_dir()
            .or_else(|_| dirs::home_dir().ok_or(()))
            .unwrap_or_else(|()| PathBuf::from("."));
        Self {
            cwd,
            previous_cwd: None,
            entries: Vec::new(),
            history: Vec::new(),
            cancel_flag: None,
            running: false,
        }
    }
}

impl TerminalState {
    /// Updates the working directory when a workspace is opened.
    pub fn set_cwd(&mut self, dir: PathBuf) {
        if dir.is_dir() && dir != self.cwd {
            self.previous_cwd = Some(self.cwd.clone());
            self.cwd = dir;
        }
    }

    /// Appends a new entry and trims scrollback to [`MAX_ENTRIES`].
    pub fn push_entry(&mut self, entry: TerminalEntry) {
        self.entries.push(entry);
        if self.entries.len() > MAX_ENTRIES {
            let excess = self.entries.len() - MAX_ENTRIES;
            self.entries.drain(0..excess);
        }
    }

    /// Appends one line to the latest entry, capping total lines at [`MAX_OUTPUT_LINES`].
    pub fn append_line(&mut self, line: &str) {
        let Some(last) = self.entries.last_mut() else {
            return;
        };
        if !last.output.is_empty() {
            last.output.push('\n');
        }
        last.output.push_str(line);

        let line_count = last.output.lines().count();
        if line_count > MAX_OUTPUT_LINES {
            let skip = line_count - MAX_OUTPUT_LINES;
            let trimmed: String = last
                .output
                .lines()
                .skip(skip)
                .collect::<Vec<_>>()
                .join("\n");
            last.output = trimmed;
        }
    }

    /// Marks the active command as finished with the given exit code.
    pub fn finish_active(&mut self, code: Option<i32>) {
        self.running = false;
        self.cancel_flag = None;
        if let Some(last) = self.entries.last_mut() {
            last.exit_code = Some(code.unwrap_or(-1));
        }
    }

    /// Signals the active command to terminate early.
    pub fn stop_running(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Clears all scrollback entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Handles a built-in `cd` command and returns the new path if valid.
    pub fn try_builtin_cd(&mut self, command: &str) -> Option<Result<String, String>> {
        let trimmed = command.trim();
        let target_arg = if trimmed == "cd" {
            ""
        } else if let Some(rest) = trimmed.strip_prefix("cd ") {
            rest.trim()
        } else {
            return None;
        };

        let resolved = resolve_cd_target(target_arg, &self.cwd, self.previous_cwd.as_deref());
        match resolved {
            Ok(path) if path.is_dir() => {
                let prev = std::mem::replace(&mut self.cwd, path.clone());
                self.previous_cwd = Some(prev);
                Some(Ok(path.display().to_string()))
            }
            Ok(path) => Some(Err(format!("cd: {}: No such directory", path.display()))),
            Err(msg) => Some(Err(msg)),
        }
    }
}

/// Resolves a `cd` target relative to `current` and `previous`.
pub fn resolve_cd_target(
    arg: &str,
    current: &Path,
    previous: Option<&Path>,
) -> Result<PathBuf, String> {
    let trimmed = arg.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() || trimmed == "~" {
        return dirs::home_dir().ok_or_else(|| "cd: HOME not set".to_owned());
    }
    if trimmed == "-" {
        return previous
            .map(Path::to_path_buf)
            .ok_or_else(|| "cd: OLDPWD not set".to_owned());
    }
    let candidate = if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = dirs::home_dir().ok_or_else(|| "cd: HOME not set".to_owned())?;
        home.join(rest)
    } else {
        let p = Path::new(trimmed);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            current.join(p)
        }
    };
    Ok(candidate.canonicalize().unwrap_or(candidate))
}

/// Strips ANSI CSI/OSC escape sequences from shell output for clean plain-text rendering.
#[must_use]
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if ch != '\r' {
            out.push(ch);
        }
    }
    out
}

/// Spawns a shell command on a background thread and streams lines via an `mpsc::Receiver`.
#[must_use]
pub fn spawn_shell_command(
    command: String,
    cwd: PathBuf,
    cancel: Arc<AtomicBool>,
) -> mpsc::Receiver<TerminalEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut cmd = if cfg!(target_os = "windows") {
            let mut c = Command::new("cmd");
            c.args(["/C", &command]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", &command]);
            c
        };

        let mut child = match cmd
            .current_dir(&cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(err) => {
                let _ = tx.send(TerminalEvent::Line(err.to_string()));
                let _ = tx.send(TerminalEvent::Finished(Some(127)));
                return;
            }
        };

        let stdout_handle = child.stdout.take().map(|stdout| {
            let tx_out = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if tx_out.send(TerminalEvent::Line(strip_ansi(&line))).is_err() {
                        break;
                    }
                }
            })
        });

        let stderr_handle = child.stderr.take().map(|stderr| {
            let tx_err = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if tx_err.send(TerminalEvent::Line(strip_ansi(&line))).is_err() {
                        break;
                    }
                }
            })
        });

        let exit_code = loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                break Some(130);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status.code(),
                Ok(None) => thread::sleep(std::time::Duration::from_millis(25)),
                Err(_) => break Some(-1),
            }
        };

        if let Some(handle) = stdout_handle {
            let _ = handle.join();
        }
        if let Some(handle) = stderr_handle {
            let _ = handle.join();
        }
        let _ = tx.send(TerminalEvent::Finished(exit_code));
    });
    rx
}

/// Localized strings used inside the integrated terminal panel.
pub struct TerminalLabels {
    /// Panel title.
    pub title: SharedString,
    /// Hint shown when no commands have been run yet.
    pub empty: SharedString,
    /// Running status indicator label.
    pub running: SharedString,
    /// Clear button tooltip.
    pub clear_tooltip: SharedString,
    /// Stop button tooltip.
    pub stop_tooltip: SharedString,
}

/// Callbacks wired from the shell into the terminal panel.
pub struct TerminalActions<S, Cl, C> {
    /// Invoked to stop a running command.
    pub stop: S,
    /// Invoked to clear terminal output.
    pub clear: Cl,
    /// Invoked to close/hide the terminal panel.
    pub close: C,
}

/// Renders the bottom-docked integrated terminal panel.
// Declarative layout for terminal header, scrollable output history, and command input.
#[expect(clippy::too_many_lines)]
pub fn render_terminal_panel<S, Cl, C>(
    state: &TerminalState,
    input: &Entity<InputState>,
    labels: &TerminalLabels,
    actions: TerminalActions<S, Cl, C>,
    cx: &App,
) -> impl IntoElement
where
    S: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    Cl: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let cwd_label: SharedString = state.cwd.display().to_string().into();
    let mut output_list = div().v_flex().w_full().gap_2().p_3();

    if state.entries.is_empty() {
        output_list = output_list.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(labels.empty.clone()),
        );
    } else {
        for entry in &state.entries {
            let status_color = match entry.exit_code {
                Some(0) => cx.theme().success,
                Some(_) => cx.theme().danger,
                None => cx.theme().warning,
            };
            let prompt_line: SharedString = format!("{} $ {}", entry.cwd, entry.command).into();
            output_list = output_list.child(
                div()
                    .v_flex()
                    .w_full()
                    .gap_0p5()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().primary)
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .truncate()
                                    .child(prompt_line),
                            )
                            .children(entry.exit_code.map(|code| {
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(status_color)
                                    .child(SharedString::from(format!("[{code}]")))
                            })),
                    )
                    .children((!entry.output.is_empty()).then(|| {
                        div()
                            .w_full()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(SharedString::from(entry.output.clone()))
                    })),
            );
        }
    }

    div()
        .w_full()
        .h(px(230.0))
        .flex_shrink_0()
        .v_flex()
        .bg(cx.theme().background)
        .border_t_1()
        .border_color(cx.theme().border)
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .h(px(30.0))
                .flex_shrink_0()
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .bg(cx.theme().sidebar)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(Icon::new(LucideIcon::Terminal).xsmall())
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(labels.title.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(cwd_label),
                        )
                        .children(state.running.then(|| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().warning)
                                .child(labels.running.clone())
                        })),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .flex_shrink_0()
                        .children(state.running.then(|| {
                            Button::new("terminal-stop")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::Square)
                                .tooltip(labels.stop_tooltip.clone())
                                .on_click(actions.stop)
                        }))
                        .child(
                            Button::new("terminal-clear")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::Trash2)
                                .tooltip(labels.clear_tooltip.clone())
                                .on_click(actions.clear),
                        )
                        .child(
                            Button::new("terminal-close")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .on_click(actions.close),
                        ),
                ),
        )
        .child(
            div()
                .id("terminal-output-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(output_list),
        )
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .h_flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().primary)
                        .child("$"),
                )
                .child(div().flex_1().min_w_0().child(Input::new(input))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_should_remove_csi_and_osc_sequences() {
        let raw = "\x1b[32mOK\x1b[0m \x1b]0;title\x07done\r";
        assert_eq!(strip_ansi(raw), "OK done");
    }

    #[test]
    fn resolve_cd_target_should_handle_relative_and_previous_dirs() {
        let current = Path::new("/tmp");
        let prev = Path::new("/var");
        assert_eq!(
            resolve_cd_target("-", current, Some(prev)).ok(),
            Some(PathBuf::from("/var"))
        );
        assert!(resolve_cd_target("-", current, None).is_err());
        let sub = resolve_cd_target("foo", current, None).unwrap_or_default();
        assert_eq!(sub, PathBuf::from("/tmp/foo"));
    }

    #[test]
    fn terminal_state_should_cap_entries_and_output_lines() {
        let mut state = TerminalState::default();
        state.push_entry(TerminalEntry {
            cwd: ".".to_owned(),
            command: "seq".to_owned(),
            output: String::new(),
            exit_code: None,
        });
        for i in 0..520 {
            state.append_line(&format!("line {i}"));
        }
        assert_eq!(state.entries[0].output.lines().count(), MAX_OUTPUT_LINES);
    }
}
