//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;

use crate::icons::acp_agent_icon_element;
use folio_agent::infrastructure::skills::AgentSkill;
use folio_agent::infrastructure::threads::{
    ThreadKind, format_relative_age,
};
use folio_extensions::infrastructure::acp_registry::AcpSessionSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::messages::render_chat_entry;
use super::types::{AgentPanelState, AgentArgCb, AgentClickCb, AgentChatEntry, AgentDiffCb};

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn render_threads_sidebar_panel<V: 'static>(
    state: &AgentPanelState,
    active_workspace: Option<&std::path::Path>,
    on_select: AgentArgCb<String>,
    on_delete: AgentArgCb<String>,
    on_new_in_ws: AgentArgCb<PathBuf>,
    on_resume_acp: AgentArgCb<AcpSessionSummary>,
    on_new_thread: AgentClickCb,
    on_close_view: AgentClickCb,
    cx: &Context<V>,
) -> AnyElement {
    let active_thread_id = state.current_thread().map(|t| t.id.as_str());
    let on_select = Rc::new(on_select);
    let on_delete = Rc::new(on_delete);
    let on_new_in_ws = Rc::new(on_new_in_ws);
    let on_resume_acp = Rc::new(on_resume_acp);
    let groups = state.thread_store.grouped_by_workspace(active_workspace);
    let mut list = div()
        .id("agent-threads-sidebar-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .v_flex()
        .gap_2p5()
        .p_2();

    for (ws_idx, (ws_path, threads)) in groups.into_iter().enumerate() {
        let ws_name = ws_path.file_name().map_or_else(
            || ws_path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let cb_new = Rc::clone(&on_new_in_ws);
        let ws_owned = ws_path;
        let thread_count = threads.len();
        let mut group_el = div().w_full().v_flex().gap_0p5().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_1p5()
                .py_0p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(ws_name),
                        )
                        .children((thread_count > 0).then(|| {
                            div()
                                .px_1()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().secondary)
                                .text_size(px(10.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{thread_count}"))
                        })),
                )
                .child(
                    Button::new(ElementId::Name(format!("agent-ws-add-{ws_idx}").into()))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .tooltip("New thread in workspace")
                        .on_click(move |_, win, app| cb_new(ws_owned.clone(), win, app)),
                ),
        );

        if threads.is_empty() {
            group_el = group_el.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_0p5()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("•")
                    .child("No threads yet"),
            );
        } else {
            for (t_idx, thread) in threads.into_iter().enumerate() {
                let selected = active_thread_id == Some(thread.id.as_str());
                let is_running = selected && state.running;
                let row_group: SharedString = format!("thread-row-{ws_idx}-{t_idx}").into();
                let icon_el: AnyElement = match &thread.kind {
                    ThreadKind::FolioAgent => Icon::new(LucideIcon::Sparkles)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element(),
                    ThreadKind::AcpAgent { id, .. } => acp_agent_icon_element(id, 13.0, cx),
                    ThreadKind::Terminal | ThreadKind::ExternalAgent { .. } => {
                        Icon::new(LucideIcon::Terminal)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground)
                            .into_any_element()
                    }
                };
                let cb = Rc::clone(&on_select);
                let cb_del = Rc::clone(&on_delete);
                let tid = thread.id.clone();
                let tid_del = thread.id.clone();
                group_el = group_el.child(
                    div()
                        .id(ElementId::Name(
                            format!("agent-persisted-{ws_idx}-{t_idx}").into(),
                        ))
                        .group(row_group.clone())
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .px_1p5()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .bg(if selected {
                            cx.theme().secondary
                        } else {
                            cx.theme().sidebar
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
                                    div()
                                        .w(px(3.0))
                                        .h(px(14.0))
                                        .rounded_full()
                                        .bg(if selected {
                                            cx.theme().primary
                                        } else {
                                            cx.theme().sidebar
                                        }),
                                )
                                .child(icon_el)
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(if selected {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(thread.title.clone()),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .flex_shrink_0()
                                .children(
                                    is_running.then(|| {
                                        Spinner::new().xsmall().color(cx.theme().primary)
                                    }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format_relative_age(thread.updated_epoch_secs)),
                                )
                                .child(
                                    div()
                                        .opacity(if selected { 1.0 } else { 0.0 })
                                        .group_hover(row_group, |s| s.opacity(1.0))
                                        .child(
                                            Button::new(ElementId::Name(
                                                format!("agent-persisted-del-{ws_idx}-{t_idx}")
                                                    .into(),
                                            ))
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Close)
                                            .tooltip("Delete thread")
                                            .on_click(move |_, win, app| {
                                                cb_del(tid_del.clone(), win, app);
                                            }),
                                        ),
                                ),
                        ),
                );
            }
        }

        list = list.child(group_el);
    }

    if !state.acp_remote_sessions.is_empty() {
        let mut remote_group = div().w_full().v_flex().gap_0p5().child(
            div()
                .px_1p5()
                .pt_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("Remote ACP Sessions"),
        );
        for (idx, session) in state.acp_remote_sessions.iter().take(10).enumerate() {
            let cb = Rc::clone(&on_resume_acp);
            let s_owned = session.clone();
            let title = session
                .title
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(session.session_id.as_str())
                .to_owned();
            remote_group = remote_group.child(
                div()
                    .id(ElementId::Name(format!("agent-acp-remote-{idx}").into()))
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().list_hover))
                    .on_click(move |_, win, app| cb(s_owned.clone(), win, app))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child("Resume"),
                    ),
            );
        }
        list = list.child(remote_group);
    }

    let sidebar_header = div()
        .h(px(38.0))
        .w_full()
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
                    Button::new("agent-threads-back")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::ArrowLeft)
                        .tooltip("Back to thread")
                        .on_click(on_close_view),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child("Threads"),
                ),
        )
        .child(
            Button::new("agent-threads-sidebar-new")
                .ghost()
                .xsmall()
                .icon(IconName::Plus)
                .tooltip("New thread")
                .on_click(on_new_thread),
        );

    div()
        .size_full()
        .v_flex()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(sidebar_header)
        .child(list)
        .into_any_element()
}

pub(super) fn render_empty_agent_state(
    skills: &[AgentSkill],
    on_toggle_skill: &Rc<AgentArgCb<String>>,
    cx: &App,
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

#[expect(clippy::too_many_arguments)]
pub(super) fn render_work_group(
    group_start: usize,
    entries: &[AgentChatEntry],
    expanded: bool,
    running: bool,
    pulse_tick: u64,
    worked_secs: Option<u64>,
    on_toggle_group: &Rc<AgentArgCb<usize>>,
    on_open_diff: &Rc<AgentDiffCb>,
    on_toggle_expand: &Rc<AgentArgCb<usize>>,
    cx: &App,
) -> gpui_kit::AnyElement {
    let active_tool = entries.iter().rev().find_map(|e| match e {
        AgentChatEntry::ToolCall { name, ok: None, .. } => Some(name.as_str()),
        _ => None,
    });
    let dots = match pulse_tick % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };

    let summary_label = if running {
        let sec_suffix = worked_secs
            .filter(|s| *s > 0)
            .map_or_else(String::new, |s| format!(" {s}s"));
        match active_tool {
            Some(tool) => format!("Running {tool}{dots}{sec_suffix}"),
            None => format!("Working{dots}{sec_suffix}"),
        }
    } else if let Some(secs) = worked_secs.filter(|s| *s > 0) {
        format!("Worked for {secs}s")
    } else {
        let count = entries.len();
        if count == 1 {
            "1 step".to_owned()
        } else {
            format!("{count} steps")
        }
    };

    let cb = Rc::clone(on_toggle_group);
    let mut container = div()
        .id(ElementId::Name(
            format!("agent-work-group-{group_start}").into(),
        ))
        .w_full()
        .v_flex()
        .gap_1p5()
        .child(
            div()
                .id(ElementId::Name(
                    format!("agent-work-toggle-{group_start}").into(),
                ))
                .h_flex()
                .items_center()
                .gap_1p5()
                .py_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .cursor_pointer()
                .hover(|s| s.text_color(cx.theme().foreground))
                .on_click(move |_, win, app| cb(group_start, win, app))
                .children(running.then(|| Spinner::new().xsmall().color(cx.theme().primary)))
                .child(summary_label)
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall(),
                ),
        );

    if expanded {
        let mut inner = div()
            .w_full()
            .pl_3()
            .border_l_1()
            .border_color(cx.theme().border)
            .v_flex()
            .gap_1p5();
        for (offset, entry) in entries.iter().enumerate() {
            let entry_idx = group_start + offset;
            inner = inner.child(render_chat_entry(
                entry_idx,
                entry,
                "",
                None,
                on_open_diff,
                on_toggle_expand,
                &Rc::new(Box::new(|_, _, _| {})),
                cx,
            ));
        }
        container = container.child(inner);
    }

    container.into_any_element()
}

