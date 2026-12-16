//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;

use folio_agent::skills::AgentSkill;
use folio_agent::tools::CheckpointSnapshot;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

/// A single item inside an agent conversation thread.
#[derive(Debug, Clone)]
pub enum AgentChatEntry {
    /// Prompt submitted by the user (with optional attached `@file` chips).
    User {
        /// Prompt text.
        text: String,
        /// Workspace-relative attached file paths.
        files: Vec<PathBuf>,
    },
    /// Assistant prose response.
    Assistant(String),
    /// Executed or in-progress tool call card.
    ToolCall {
        /// Unique call identifier.
        id: String,
        /// Tool name (e.g. `read_file`, `edit_file`, `compile_typst`).
        name: String,
        /// Compact summary of tool arguments.
        summary: String,
        /// `None` while running, `Some(true)` on success, `Some(false)` on error.
        ok: Option<bool>,
        /// Output or error preview.
        output: String,
    },
    /// Error banner for failed requests or missing API keys.
    Error(String),
}

/// An independent agent conversation thread.
#[derive(Debug, Clone)]
pub struct AgentThread {
    /// Human-readable thread title.
    pub title: String,
    /// Ordered entries in this thread.
    pub entries: Vec<AgentChatEntry>,
    /// Pre-turn file checkpoint for one-click restore.
    pub checkpoint: Option<CheckpointSnapshot>,
}

impl AgentThread {
    /// Creates a fresh empty thread.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            entries: Vec::new(),
            checkpoint: None,
        }
    }
}

/// Retained state for the Agent Panel inside `FolioShell`.
#[derive(Debug)]
pub struct AgentPanelState {
    /// Whether the right-docked Agent Panel is visible.
    pub open: bool,
    /// Whether the Threads drawer is expanded.
    pub threads_open: bool,
    /// All conversation threads in the current session.
    pub threads: Vec<AgentThread>,
    /// Active thread index into `threads`.
    pub active_thread: usize,
    /// Discovered workspace & built-in skills.
    pub skills: Vec<AgentSkill>,
    /// Optional active skill name applied to the next turn.
    pub active_skill: Option<String>,
    /// Files attached via `@file` mentions for the next prompt.
    pub attached_files: Vec<PathBuf>,
    /// Active `@mention` filter query when typing `@...`.
    pub mention_query: Option<String>,
    /// Pending shell command permission `(call_id, command)`.
    pub pending_permission: Option<(String, String)>,
    /// `true` while a background turn is executing.
    pub running: bool,
}

impl Default for AgentPanelState {
    fn default() -> Self {
        Self {
            open: false,
            threads_open: false,
            threads: vec![AgentThread::new("New thread")],
            active_thread: 0,
            skills: Vec::new(),
            active_skill: None,
            attached_files: Vec::new(),
            mention_query: None,
            pending_permission: None,
            running: false,
        }
    }
}

impl AgentPanelState {
    /// Returns the active thread mutably.
    pub fn current_thread_mut(&mut self) -> &mut AgentThread {
        if self.threads.is_empty() {
            self.threads.push(AgentThread::new("New thread"));
            self.active_thread = 0;
        }
        let idx = self.active_thread.min(self.threads.len() - 1);
        &mut self.threads[idx]
    }

    /// Returns the active thread immutably.
    #[must_use]
    pub fn current_thread(&self) -> Option<&AgentThread> {
        self.threads.get(self.active_thread)
    }
}

/// Localized labels passed to [`render_agent_panel`].
pub struct AgentPanelLabels {
    /// Panel title.
    pub title: SharedString,
    /// New thread button label.
    pub new_thread: SharedString,
    /// Send button label.
    pub send: SharedString,
    /// Restore checkpoint button label.
    pub restore_checkpoint: SharedString,
    /// Active provider/model display label.
    pub model_badge: SharedString,
}

/// Typed click callback for Agent Panel actions.
pub type AgentClickCb = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
/// Typed index/path callback for Agent Panel actions.
pub type AgentArgCb<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;

/// Callbacks wired from `FolioShell` into [`render_agent_panel`].
pub struct AgentPanelCallbacks {
    /// Close panel.
    pub close: AgentClickCb,
    /// Toggle threads drawer.
    pub toggle_threads: AgentClickCb,
    /// Create a new thread.
    pub new_thread: AgentClickCb,
    /// Select an existing thread by index.
    pub select_thread: AgentArgCb<usize>,
    /// Send the current prompt (or stop if running).
    pub send_or_stop: AgentClickCb,
    /// Restore the active thread's checkpoint.
    pub restore_checkpoint: AgentClickCb,
    /// Respond to a pending `run_command` permission request.
    pub respond_permission: AgentArgCb<bool>,
    /// Toggle or cycle the active skill.
    pub toggle_skill: AgentArgCb<String>,
    /// Attach a file from the `@mention` picker.
    pub attach_file: AgentArgCb<PathBuf>,
    /// Remove an attached file chip by index.
    pub remove_attached_file: AgentArgCb<usize>,
}

/// Renders the right-docked Agent Panel.
#[expect(clippy::too_many_lines)]
pub fn render_agent_panel<V: 'static>(
    state: &AgentPanelState,
    labels: &AgentPanelLabels,
    prompt_input: &Entity<InputState>,
    workspace_files: &[PathBuf],
    callbacks: AgentPanelCallbacks,
    cx: &Context<V>,
) -> AnyElement {
    let active_thread = state.current_thread();
    let select_thread_rc = Rc::new(callbacks.select_thread);
    let respond_perm_rc = Rc::new(callbacks.respond_permission);
    let toggle_skill_rc = Rc::new(callbacks.toggle_skill);
    let attach_file_rc = Rc::new(callbacks.attach_file);
    let remove_file_rc = Rc::new(callbacks.remove_attached_file);

    let header = div()
        .w_full()
        .h(px(38.0))
        .h_flex()
        .items_center()
        .justify_between()
        .px_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    Button::new("agent-threads-toggle")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Menu)
                        .on_click(callbacks.toggle_threads),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(labels.title.clone()),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("agent-new-thread")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .label(labels.new_thread.clone())
                        .on_click(callbacks.new_thread),
                )
                .child(
                    Button::new("agent-panel-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(callbacks.close),
                ),
        );

    let threads_drawer = state.threads_open.then(|| {
        let mut list = div()
            .w_full()
            .v_flex()
            .gap_1()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background);
        for (idx, thread) in state.threads.iter().enumerate() {
            let selected = idx == state.active_thread;
            let cb = Rc::clone(&select_thread_rc);
            list = list.child(
                div()
                    .id(ElementId::Name(format!("agent-thread-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(if selected {
                        cx.theme().secondary
                    } else {
                        cx.theme().background
                    })
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |_, win, app| cb(idx, win, app))
                    .child(thread.title.clone())
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{}", thread.entries.len())),
                    ),
            );
        }
        list.into_any_element()
    });

    let mut feed = div().w_full().v_flex().gap_2p5().p_3();
    if let Some(thread) = active_thread {
        if thread.entries.is_empty() {
            feed = feed.child(render_empty_agent_state(
                &state.skills,
                &toggle_skill_rc,
                cx,
            ));
        } else {
            for (idx, entry) in thread.entries.iter().enumerate() {
                feed = feed.child(render_chat_entry(idx, entry, cx));
            }
        }
    }

    if let Some((_, cmd)) = &state.pending_permission {
        let allow_cb = Rc::clone(&respond_perm_rc);
        let deny_cb = Rc::clone(&respond_perm_rc);
        feed = feed.child(
            div()
                .w_full()
                .v_flex()
                .gap_2()
                .p_2p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().warning)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child("Allow command execution?"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(cmd.clone()),
                )
                .child(
                    div()
                        .h_flex()
                        .justify_end()
                        .gap_1p5()
                        .child(
                            Button::new("agent-perm-deny")
                                .outline()
                                .xsmall()
                                .label("Deny")
                                .on_click(move |_, win, app| deny_cb(false, win, app)),
                        )
                        .child(
                            Button::new("agent-perm-allow")
                                .primary()
                                .xsmall()
                                .label("Allow")
                                .on_click(move |_, win, app| allow_cb(true, win, app)),
                        ),
                ),
        );
    }

    let checkpoint_bar = active_thread
        .and_then(|t| t.checkpoint.as_ref())
        .filter(|cp| !cp.is_empty())
        .map(|cp| {
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} file(s) modified", cp.file_count())),
                )
                .child(
                    Button::new("agent-restore-checkpoint")
                        .outline()
                        .xsmall()
                        .icon(LucideIcon::Undo2)
                        .label(labels.restore_checkpoint.clone())
                        .on_click(callbacks.restore_checkpoint),
                )
        });

    let mention_popover = state
        .mention_query
        .as_ref()
        .map(|query| render_mention_popover(query, workspace_files, &attach_file_rc, cx));

    let mut chips_row = div().w_full().h_flex().flex_wrap().gap_1();
    if let Some(skill_name) = &state.active_skill {
        let cb = Rc::clone(&toggle_skill_rc);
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
    for (idx, path) in state.attached_files.iter().enumerate() {
        let cb = Rc::clone(&remove_file_rc);
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        chips_row = chips_row.child(
            div()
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
                .child(format!("@{name} ×")),
        );
    }

    let has_chips = state.active_skill.is_some() || !state.attached_files.is_empty();
    let migration_skill_name = "folio-project-migration".to_owned();
    let skill_btn_cb = Rc::clone(&toggle_skill_rc);

    let prompt_box = div()
        .w_full()
        .relative()
        .v_flex()
        .gap_2()
        .p_2p5()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .children(mention_popover)
        .children(has_chips.then_some(chips_row))
        .child(Input::new(prompt_input))
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("agent-toggle-migration-skill")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::Sparkles)
                                .label("Skill")
                                .on_click(move |_, win, app| {
                                    skill_btn_cb(migration_skill_name.clone(), win, app);
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.model_badge.clone()),
                        ),
                )
                .child(
                    Button::new("agent-send-btn")
                        .primary()
                        .xsmall()
                        .disabled(state.running)
                        .label(if state.running {
                            SharedString::from("…")
                        } else {
                            labels.send.clone()
                        })
                        .on_click(callbacks.send_or_stop),
                ),
        );

    div()
        .size_full()
        .v_flex()
        .bg(cx.theme().sidebar)
        .border_l_1()
        .border_color(cx.theme().border)
        .child(header)
        .children(threads_drawer)
        .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(feed))
        .children(checkpoint_bar)
        .child(prompt_box)
        .into_any_element()
}

fn render_empty_agent_state<V: 'static>(
    skills: &[AgentSkill],
    on_toggle_skill: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let mut skill_list = div().w_full().v_flex().gap_1p5();
    for (idx, skill) in skills.iter().take(4).enumerate() {
        let cb = Rc::clone(on_toggle_skill);
        let name = skill.name.clone();
        skill_list = skill_list.child(
            div()
                .id(ElementId::Name(format!("agent-empty-skill-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_0p5()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |_, win, app| cb(name.clone(), win, app))
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(Icon::new(LucideIcon::Sparkles).xsmall())
                        .child(skill.name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(skill.description.clone()),
                ),
        );
    }

    div()
        .w_full()
        .v_flex()
        .gap_3()
        .py_2()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Folio Agent reads AGENTS.md & .agents/skills/ and verifies Typst builds."),
        )
        .child(skill_list)
}

fn render_chat_entry<V: 'static>(
    idx: usize,
    entry: &AgentChatEntry,
    cx: &Context<V>,
) -> gpui_kit::AnyElement {
    match entry {
        AgentChatEntry::User { text, files } => div()
            .id(ElementId::Name(format!("agent-msg-{idx}").into()))
            .w_full()
            .v_flex()
            .gap_1()
            .p_2p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .children((!files.is_empty()).then(|| {
                div().text_xs().text_color(cx.theme().primary).child(
                    files
                        .iter()
                        .map(|p| format!("@{}", p.display()))
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            }))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(text.clone()),
            )
            .into_any_element(),
        AgentChatEntry::Assistant(text) => div()
            .id(ElementId::Name(format!("agent-msg-{idx}").into()))
            .w_full()
            .text_xs()
            .text_color(cx.theme().foreground)
            .child(text.clone())
            .into_any_element(),
        AgentChatEntry::ToolCall {
            name,
            summary,
            ok,
            output,
            ..
        } => {
            let (status_label, status_color) = match ok {
                None => ("Running", cx.theme().primary),
                Some(true) => ("Done", cx.theme().success),
                Some(false) => ("Error", cx.theme().danger),
            };
            div()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_1()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .child(Icon::new(LucideIcon::Wrench).xsmall())
                                .child(if summary.is_empty() {
                                    name.clone()
                                } else {
                                    format!("{name} · {summary}")
                                }),
                        )
                        .child(div().text_xs().text_color(status_color).child(status_label)),
                )
                .children((!output.is_empty()).then(|| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(output.clone())
                }))
                .into_any_element()
        }
        AgentChatEntry::Error(err) => div()
            .id(ElementId::Name(format!("agent-msg-{idx}").into()))
            .w_full()
            .p_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().danger)
            .text_xs()
            .text_color(cx.theme().danger)
            .child(err.clone())
            .into_any_element(),
    }
}

fn render_mention_popover<V: 'static>(
    query: &str,
    workspace_files: &[PathBuf],
    on_attach: &Rc<AgentArgCb<PathBuf>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let needle = query.to_ascii_lowercase();
    let mut matches: Vec<&PathBuf> = workspace_files
        .iter()
        .filter(|p| needle.is_empty() || p.to_string_lossy().to_ascii_lowercase().contains(&needle))
        .take(6)
        .collect();
    matches.sort();

    let mut box_el = div()
        .id("agent-mention-popover")
        .w_full()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md();
    for (idx, path) in matches.into_iter().enumerate() {
        let owned = path.clone();
        let cb = Rc::clone(on_attach);
        box_el = box_el.child(
            div()
                .id(ElementId::Name(format!("agent-mention-{idx}").into()))
                .w_full()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb(owned.clone(), win, app))
                .child(path.to_string_lossy().into_owned()),
        );
    }
    box_el
}
