//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;

use folio_agent::skills::AgentSkill;
use folio_agent::threads::{
    ExternalAgentSpec, ThreadKind, ThreadStore, format_relative_age, now_epoch_secs,
};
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

/// An independent agent conversation or terminal thread.
#[derive(Debug, Clone)]
pub struct AgentThread {
    /// Unique thread identifier.
    pub id: String,
    /// Workspace root this thread belongs to.
    pub workspace_root: PathBuf,
    /// Human-readable thread title.
    pub title: String,
    /// Execution backend (`FolioAgent`, `Terminal`, or `ExternalAgent`).
    pub kind: ThreadKind,
    /// Ordered entries in this thread.
    pub entries: Vec<AgentChatEntry>,
    /// Pre-turn file checkpoint for one-click restore.
    pub checkpoint: Option<CheckpointSnapshot>,
}

impl AgentThread {
    /// Creates a fresh empty thread.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self::with_kind(PathBuf::new(), title, ThreadKind::FolioAgent)
    }

    /// Creates a fresh thread bound to `workspace_root` and `kind`.
    #[must_use]
    pub fn with_kind(workspace_root: PathBuf, title: impl Into<String>, kind: ThreadKind) -> Self {
        Self {
            id: format!("thread-{}", now_epoch_secs()),
            workspace_root,
            title: title.into(),
            kind,
            entries: Vec::new(),
            checkpoint: None,
        }
    }
}

/// Retained state for the Agent Panel inside `FolioShell`.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct AgentPanelState {
    /// Whether the right-docked Agent Panel is visible.
    pub open: bool,
    /// Whether the Threads drawer is expanded.
    pub threads_open: bool,
    /// Whether the `+` New Thread menu popover is open.
    pub new_thread_menu_open: bool,
    /// Persistent workspace-grouped thread store.
    pub thread_store: ThreadStore,
    /// Discovered external CLI/ACP agents.
    pub external_agents: Vec<ExternalAgentSpec>,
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
            new_thread_menu_open: false,
            thread_store: ThreadStore::load_default(),
            external_agents: Vec::new(),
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
    /// Open `Settings → Agent` to configure API keys and custom agents.
    pub open_settings: AgentClickCb,
    /// Toggle threads drawer.
    pub toggle_threads: AgentClickCb,
    /// Toggle the `+` New Thread menu popover.
    pub toggle_new_menu: AgentClickCb,
    /// Start a new thread of a given [`ThreadKind`].
    pub start_thread_kind: AgentArgCb<ThreadKind>,
    /// Select a persisted thread by its ID.
    pub select_persisted_thread: AgentArgCb<String>,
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
#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn render_agent_panel<V: 'static>(
    state: &AgentPanelState,
    labels: &AgentPanelLabels,
    prompt_input: &Entity<InputState>,
    workspace_files: &[PathBuf],
    active_workspace: Option<&std::path::Path>,
    pty_terminal: Option<AnyElement>,
    callbacks: AgentPanelCallbacks,
    cx: &Context<V>,
) -> AnyElement {
    let active_thread = state.current_thread();
    let select_persisted_rc = Rc::new(callbacks.select_persisted_thread);
    let start_kind_rc = Rc::new(callbacks.start_thread_kind);
    let open_settings_rc = Rc::new(callbacks.open_settings);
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
                        .on_click(callbacks.toggle_new_menu),
                )
                .child({
                    let cb = Rc::clone(&open_settings_rc);
                    Button::new("agent-open-settings")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Settings)
                        .on_click(move |ev, win, app| cb(ev, win, app))
                })
                .child(
                    Button::new("agent-panel-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(callbacks.close),
                ),
        );

    let new_thread_menu = state.new_thread_menu_open.then(|| {
        render_new_thread_menu(
            &state.external_agents,
            &start_kind_rc,
            &open_settings_rc,
            cx,
        )
    });

    let threads_drawer = state.threads_open.then(|| {
        render_grouped_threads_drawer(
            &state.thread_store,
            active_workspace,
            active_thread.map(|t| t.id.as_str()),
            &select_persisted_rc,
            &start_kind_rc,
            cx,
        )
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

    let mut root = div()
        .relative()
        .size_full()
        .v_flex()
        .bg(cx.theme().sidebar)
        .border_l_1()
        .border_color(cx.theme().border)
        .child(header)
        .children(threads_drawer);

    if let Some(terminal_view) = pty_terminal {
        root = root.child(div().flex_1().min_h_0().child(terminal_view));
    } else {
        root = root
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(feed))
            .children(checkpoint_bar)
            .child(prompt_box);
    }

    root.children(new_thread_menu).into_any_element()
}

#[expect(clippy::too_many_lines)]
fn render_new_thread_menu<V: 'static>(
    external_agents: &[ExternalAgentSpec],
    on_start: &Rc<AgentArgCb<ThreadKind>>,
    on_open_settings: &Rc<AgentClickCb>,
    cx: &Context<V>,
) -> AnyElement {
    let cb_folio = Rc::clone(on_start);
    let cb_term = Rc::clone(on_start);
    let cb_settings = Rc::clone(on_open_settings);

    let mut menu = div()
        .id("agent-new-thread-menu")
        .absolute()
        .top(px(40.0))
        .right(px(8.0))
        .w(px(232.0))
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            div()
                .id("agent-new:folio")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb_folio(ThreadKind::FolioAgent, win, app))
                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                .child("Folio Agent"),
        )
        .child(
            div()
                .id("agent-new:terminal")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().popover_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb_term(ThreadKind::Terminal, win, app))
                .child(Icon::new(LucideIcon::Terminal).xsmall())
                .child("Terminal"),
        )
        .child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child(
            div()
                .px_2()
                .py_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("External Agents"),
        );

    for (idx, spec) in external_agents.iter().enumerate() {
        let cb = Rc::clone(on_start);
        let kind = ThreadKind::ExternalAgent {
            name: spec.name.clone(),
            command: spec.command.clone(),
        };
        menu = menu.child(
            div()
                .id(ElementId::Name(format!("agent-ext-{idx}").into()))
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(if spec.installed {
                    cx.theme().popover_foreground
                } else {
                    cx.theme().muted_foreground
                })
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |_, win, app| cb(kind.clone(), win, app))
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(LucideIcon::Bot).xsmall())
                        .child(spec.name.clone()),
                )
                .children((!spec.installed).then(|| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("CLI")
                })),
        );
    }

    menu.child(div().w_full().h(px(1.0)).my_1().bg(cx.theme().border))
        .child(
            div()
                .id("agent-add-more")
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(move |ev, win, app| cb_settings(ev, win, app))
                .child(Icon::new(IconName::Plus).xsmall())
                .child("Add More Agents / Keys"),
        )
        .into_any_element()
}

#[expect(clippy::too_many_lines)]
fn render_grouped_threads_drawer<V: 'static>(
    store: &ThreadStore,
    active_workspace: Option<&std::path::Path>,
    active_thread_id: Option<&str>,
    on_select: &Rc<AgentArgCb<String>>,
    on_new: &Rc<AgentArgCb<ThreadKind>>,
    cx: &Context<V>,
) -> AnyElement {
    let groups = store.grouped_by_workspace(active_workspace);
    let mut drawer = div()
        .w_full()
        .max_h(px(240.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_2()
        .p_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background);

    for (ws_idx, (ws_path, threads)) in groups.into_iter().enumerate() {
        let ws_name = ws_path.file_name().map_or_else(
            || ws_path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let cb_new = Rc::clone(on_new);
        let mut group_el = div().w_full().v_flex().gap_0p5().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(ws_name),
                )
                .child(
                    Button::new(ElementId::Name(format!("agent-ws-add-{ws_idx}").into()))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .on_click(move |_, win, app| cb_new(ThreadKind::FolioAgent, win, app)),
                ),
        );

        if threads.is_empty() {
            group_el = group_el.child(
                div()
                    .px_2()
                    .py_0p5()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No threads yet"),
            );
        } else {
            for (t_idx, thread) in threads.into_iter().enumerate() {
                let selected = active_thread_id == Some(thread.id.as_str());
                let icon = match thread.kind {
                    ThreadKind::FolioAgent => LucideIcon::Sparkles,
                    ThreadKind::Terminal | ThreadKind::ExternalAgent { .. } => LucideIcon::Terminal,
                };
                let cb = Rc::clone(on_select);
                let tid = thread.id.clone();
                group_el = group_el.child(
                    div()
                        .id(ElementId::Name(
                            format!("agent-persisted-{ws_idx}-{t_idx}").into(),
                        ))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .bg(if selected {
                            cx.theme().secondary
                        } else {
                            cx.theme().background
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(cx.theme().list_hover))
                        .on_click(move |_, win, app| cb(tid.clone(), win, app))
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    Icon::new(icon)
                                        .xsmall()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(thread.title.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format_relative_age(thread.updated_epoch_secs)),
                        ),
                );
            }
        }

        drawer = drawer.child(group_el);
    }

    drawer.into_any_element()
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
