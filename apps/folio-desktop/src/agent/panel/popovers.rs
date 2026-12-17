//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use folio_agent::infrastructure::provider::AgentProviderKind;
use folio_agent::infrastructure::skills::AgentSkill;
use folio_extensions::infrastructure::acp_registry::AcpSlashCommand;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::BarChart;
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    Anchor, Context, ElementId,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::types::{AgentArgCb, AgentClickCb, AgentThread};

/// Kind of entry displayed in the `@` mention popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionItemKind {
    /// `@diagnostics` compiler errors & warnings.
    Diagnostics,
    /// `@selection` active editor excerpt.
    Selection,
    /// `@git` working-tree git diff.
    Git,
    /// `@skill:<name>` workspace or built-in skill.
    Skill(String),
    /// Workspace file path.
    File(PathBuf),
}

/// Single-line row entry for the `@` mention popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionItem {
    /// Entry kind for dispatch on click / Enter / Tab.
    pub kind: MentionItemKind,
    /// Group header (`"Browse"`, `"Rules & Skills"`, `"Files"`).
    pub section: &'static str,
    /// Primary bold label.
    pub title: String,
    /// Compact 1-line muted subtitle.
    pub subtitle: String,
}

fn match_rank(text: &str, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(0);
    }
    let lower = text.to_ascii_lowercase();
    if lower == needle {
        Some(0)
    } else if lower.starts_with(needle) {
        Some(1)
    } else if lower.contains(needle) {
        Some(2)
    } else {
        None
    }
}

/// Returns filtered and ranked `@` mention entries so index `0` is the best match.
pub fn filtered_mention_items(
    query: &str,
    workspace_files: &[PathBuf],
    skills: &[AgentSkill],
) -> Vec<MentionItem> {
    let needle = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, u8, MentionItem)> = Vec::new();

    let builtins = [
        (
            "diagnostics",
            "Compiler errors & warnings",
            MentionItemKind::Diagnostics,
        ),
        (
            "selection",
            "Active editor excerpt",
            MentionItemKind::Selection,
        ),
        ("git", "Working-tree git diff", MentionItemKind::Git),
    ];
    for (title, subtitle, kind) in builtins {
        if let Some(rank) = match_rank(title, &needle) {
            ranked.push((
                rank,
                0,
                MentionItem {
                    kind,
                    section: "Browse",
                    title: title.to_owned(),
                    subtitle: subtitle.to_owned(),
                },
            ));
        }
    }

    for skill in skills {
        let rank = match_rank(&skill.name, &needle)
            .or_else(|| match_rank(&skill.description, &needle).map(|r| r.saturating_add(1)));
        if let Some(rank) = rank {
            let one_line = skill
                .description
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_owned();
            ranked.push((
                rank,
                1,
                MentionItem {
                    kind: MentionItemKind::Skill(skill.name.clone()),
                    section: "Rules & Skills",
                    title: skill.name.clone(),
                    subtitle: one_line,
                },
            ));
        }
    }

    let mut file_matches: Vec<(u8, &PathBuf)> = workspace_files
        .iter()
        .filter_map(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            let full = path.to_string_lossy();
            let rank =
                match_rank(&name, &needle).or_else(|| match_rank(&full, &needle).map(|r| r + 1));
            rank.map(|r| (r, path))
        })
        .collect();
    file_matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    for (rank, path) in file_matches.into_iter().take(8) {
        let title = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let subtitle = path.to_string_lossy().into_owned();
        ranked.push((
            rank,
            2,
            MentionItem {
                kind: MentionItemKind::File(path.clone()),
                section: "Files",
                title,
                subtitle,
            },
        ));
    }

    if !needle.is_empty() {
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.title.cmp(&b.2.title))
        });
    }

    ranked.into_iter().map(|(_, _, item)| item).collect()
}

/// Built-in and ACP slash commands filtered and ranked for the `/` popover.
pub fn filtered_slash_commands<'a>(
    query: &str,
    acp_commands: &'a [AcpSlashCommand],
) -> Vec<(&'a str, &'a str, bool)> {
    const BUILTINS: [(&str, &str); 5] = [
        ("compact", "Compact thread history into summary"),
        ("clear", "Clear messages in current thread"),
        ("new", "Start a new conversation thread"),
        ("write", "Switch to Write mode (autonomous edits)"),
        ("ask", "Switch to Ask mode (read-only)"),
    ];
    let needle = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, (&'a str, &'a str, bool))> = Vec::new();
    for cmd in acp_commands {
        if let Some(rank) = match_rank(&cmd.name, &needle) {
            ranked.push((rank, (cmd.name.as_str(), cmd.description.as_str(), true)));
        }
    }
    for (name, desc) in BUILTINS {
        if let Some(rank) = match_rank(name, &needle) {
            ranked.push((rank, (name, desc, false)));
        }
    }
    if !needle.is_empty() {
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.0.cmp(b.1.0)));
    }
    ranked.into_iter().map(|(_, item)| item).collect()
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn render_mention_popover<V: 'static>(
    query: &str,
    selected_idx: usize,
    workspace_files: &[PathBuf],
    skills: &[AgentSkill],
    on_attach: &Rc<AgentArgCb<PathBuf>>,
    on_toggle_diag: &Rc<AgentClickCb>,
    on_toggle_sel: &Rc<AgentClickCb>,
    on_toggle_git: &Rc<AgentClickCb>,
    on_toggle_skill: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let items = filtered_mention_items(query, workspace_files, skills);
    let active_idx = selected_idx.min(items.len().saturating_sub(1));

    let mut box_el = div()
        .id("agent-mention-popover")
        .w_full()
        .max_h(px(260.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md();

    if items.is_empty() {
        return box_el.child(
            div()
                .px_2()
                .py_1p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No matching context, skills, or files"),
        );
    }

    let mut current_section: Option<&'static str> = None;
    for (idx, item) in items.into_iter().enumerate() {
        if current_section != Some(item.section) {
            current_section = Some(item.section);
            box_el = box_el.child(
                div()
                    .px_2()
                    .pt_1()
                    .pb_0p5()
                    .text_color(cx.theme().muted_foreground)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(11.0))
                    .child(item.section),
            );
        }

        let icon = match &item.kind {
            MentionItemKind::Diagnostics => LucideIcon::Bug,
            MentionItemKind::Selection | MentionItemKind::File(_) => LucideIcon::FileText,
            MentionItemKind::Git => LucideIcon::GitBranch,
            MentionItemKind::Skill(_) => LucideIcon::Sparkles,
        };
        let is_selected = idx == active_idx;

        let mut row = div()
            .id(ElementId::Name(format!("agent-mention-item-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(if is_selected {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().popover_foreground)
                    .child(item.title),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(item.subtitle),
            );
        if is_selected {
            row = row.bg(cx.theme().secondary);
        }

        row = match item.kind {
            MentionItemKind::Diagnostics => {
                let cb = Rc::clone(on_toggle_diag);
                row.on_click(move |ev, win, app| cb(ev, win, app))
            }
            MentionItemKind::Selection => {
                let cb = Rc::clone(on_toggle_sel);
                row.on_click(move |ev, win, app| cb(ev, win, app))
            }
            MentionItemKind::Git => {
                let cb = Rc::clone(on_toggle_git);
                row.on_click(move |ev, win, app| cb(ev, win, app))
            }
            MentionItemKind::Skill(name) => {
                let cb = Rc::clone(on_toggle_skill);
                row.on_click(move |_, win, app| cb(name.clone(), win, app))
            }
            MentionItemKind::File(path) => {
                let cb = Rc::clone(on_attach);
                row.on_click(move |_, win, app| cb(path.clone(), win, app))
            }
        };

        box_el = box_el.child(row);
    }
    box_el
}

pub(super) fn render_slash_popover<V: 'static>(
    query: &str,
    selected_idx: usize,
    acp_commands: &[AcpSlashCommand],
    on_run_slash: &Rc<AgentArgCb<String>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let items = filtered_slash_commands(query, acp_commands);
    let active_idx = selected_idx.min(items.len().saturating_sub(1));

    let mut box_el = div()
        .id("agent-slash-popover")
        .w_full()
        .max_h(px(220.0))
        .overflow_y_scrollbar()
        .v_flex()
        .gap_0p5()
        .p_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_md();

    if items.is_empty() {
        return box_el.child(
            div()
                .px_2()
                .py_1p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No matching commands"),
        );
    }

    for (idx, (name, desc, is_acp)) in items.into_iter().enumerate() {
        let cb = Rc::clone(on_run_slash);
        let name_owned = name.to_owned();
        let is_selected = idx == active_idx;
        let icon = if is_acp {
            LucideIcon::Sparkles
        } else {
            match name {
                "compact" => LucideIcon::ListTodo,
                "clear" => LucideIcon::Square,
                "new" => LucideIcon::Bot,
                "write" => LucideIcon::Terminal,
                "ask" => LucideIcon::Info,
                _ => LucideIcon::Activity,
            }
        };
        let mut row = div()
            .id(ElementId::Name(format!("agent-slash-item-{idx}").into()))
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary))
            .on_click(move |_, win, app| cb(name_owned.clone(), win, app))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(if is_selected {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_acp {
                        cx.theme().primary
                    } else {
                        cx.theme().popover_foreground
                    })
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(desc.to_owned()),
            );
        if is_selected {
            row = row.bg(cx.theme().secondary);
        }
        box_el = box_el.child(row);
    }

    box_el
}

#[derive(Clone)]
struct TokenBucket {
    label: &'static str,
    count: f64,
}

fn render_token_usage_chart(
    input_tokens: u64,
    output_tokens: u64,
    free_tokens: u64,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    #[expect(clippy::cast_precision_loss)]
    let chart_data = vec![
        TokenBucket {
            label: "Input",
            count: input_tokens as f64,
        },
        TokenBucket {
            label: "Output",
            count: output_tokens as f64,
        },
        TokenBucket {
            label: "Free",
            count: free_tokens as f64,
        },
    ];
    let primary_color = cx.theme().primary;
    let info_color = cx.theme().info;
    let muted_color = cx.theme().muted_foreground.opacity(0.35);
    div().w(px(200.0)).h(px(86.0)).child(
        BarChart::new(chart_data)
            .id("agent-context-token-chart")
            .band(|b| b.label)
            .value(|b| b.count)
            .appear(false)
            .grid(false)
            .fill(move |b, _, _, _| match b.label {
                "Input" => primary_color,
                "Output" => info_color,
                _ => muted_color,
            }),
    )
}

pub(super) fn render_context_meter<V: 'static>(
    thread: &AgentThread,
    provider: AgentProviderKind,
    on_compact: AgentClickCb,
    cx: &Context<V>,
) -> impl IntoElement {
    let total = thread.input_tokens + thread.output_tokens;
    let limit = provider.context_window_tokens().max(1);
    #[expect(clippy::cast_precision_loss)]
    let pct = ((total as f32 / limit as f32) * 100.0).clamp(1.0, 100.0);

    let input_tokens = thread.input_tokens;
    let output_tokens = thread.output_tokens;
    let meter_trigger = div()
        .h_flex()
        .items_center()
        .gap_2()
        .cursor_default()
        .child(
            div().w(px(64.0)).child(
                Progress::new("agent-context-progress")
                    .xsmall()
                    .value(pct)
                    .color(if pct > 80.0 {
                        cx.theme().warning
                    } else {
                        cx.theme().primary
                    }),
            ),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "↑{input_tokens} ↓{output_tokens} ({pct:.0}%)"
                )),
        );

    let meter_hover = HoverCard::new("agent-context-meter-hover")
        .anchor(Anchor::TopLeft)
        .open_delay(Duration::from_millis(300))
        .close_delay(Duration::from_millis(150))
        .trigger(meter_trigger)
        .content(move |_, _, cx| {
            let free_tokens = limit.saturating_sub(total);
            div()
                .v_flex()
                .gap_1p5()
                .min_w(px(210.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().popover_foreground)
                        .child("Context Window Usage"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Input: {input_tokens} · Output: {output_tokens}")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Total: {total} / {limit} tokens ({pct:.1}%)")),
                )
                .child(render_token_usage_chart(
                    input_tokens,
                    output_tokens,
                    free_tokens,
                    cx,
                ))
        });

    div()
        .w_full()
        .px_3()
        .py_1()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(div().flex_1().h_flex().items_center().child(meter_hover))
        .child(
            Button::new("agent-compact-thread")
                .ghost()
                .xsmall()
                .label("Compact")
                .on_click(on_compact),
        )
}

