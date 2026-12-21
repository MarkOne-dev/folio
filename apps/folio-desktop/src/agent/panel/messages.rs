//! Zed-inspired right-docked Agent Panel with threads, tool-call cards, permissions,
//! `@file` context mentions, workspace skills, and checkpoint restore.

use std::rc::Rc;
use std::time::Duration;

use folio_agent::infrastructure::threads::now_epoch_secs;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::bubble::{Bubble, BubbleVariant};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::message::{
    Message, MessageAlignment, MessageContent, MessageFooter, MessageHeader,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, Animation, AnimationExt as _, App, ElementId,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, ease_in_out, px,
};

use super::pickers::model_provider_icon;
use super::types::{AgentChatEntry, AgentDiffCb, AgentArgCb};

#[expect(clippy::too_many_lines)]
fn render_markdown_prose(text: &str, cx: &App) -> impl IntoElement {
    let mono_font = cx.theme().mono_font_family.clone();
    let mut blocks = div().w_full().min_w_0().v_flex().gap_1p5();
    let mut in_code_block = false;
    let mut code_lines: Vec<String> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code_block {
                let code_text = code_lines.join("\n");
                code_lines.clear();
                in_code_block = false;
                blocks = blocks.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .font_family(mono_font.clone())
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(code_text),
                );
            } else {
                in_code_block = true;
            }
            continue;
        }
        if in_code_block {
            code_lines.push(line.to_owned());
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }

        let (heading_level, bullet_prefix, content) = parse_line_structure(trimmed);
        let mut inline_row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x_1()
            .text_size(if heading_level > 0 && heading_level <= 2 {
                px(13.0)
            } else {
                px(12.0)
            })
            .line_height(px(18.0))
            .when(heading_level > 0, |el| el.font_weight(FontWeight::SEMIBOLD))
            .text_color(cx.theme().foreground);

        for token in parse_inline_tokens(content) {
            match token {
                InlineToken::Code(code) => {
                    inline_row = inline_row.child(
                        div()
                            .px_1()
                            .rounded(px(4.0))
                            .bg(cx.theme().secondary)
                            .font_family(mono_font.clone())
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(code),
                    );
                }
                InlineToken::Bold(bold) => {
                    for word in bold.split_whitespace() {
                        inline_row = inline_row.child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(word.to_owned()),
                        );
                    }
                }
                InlineToken::Link { label, url } => {
                    inline_row = inline_row.child(
                        div()
                            .id(ElementId::Name(format!("md-link-{url}").into()))
                            .text_color(cx.theme().primary)
                            .underline()
                            .cursor_pointer()
                            .on_click(move |_, _, app| {
                                app.open_url(&url);
                            })
                            .child(label),
                    );
                }
                InlineToken::Plain(plain) => {
                    for word in plain.split_whitespace() {
                        inline_row = inline_row.child(word.to_owned());
                    }
                }
            }
        }

        if let Some(prefix) = bullet_prefix {
            blocks = blocks.child(
                div()
                    .w_full()
                    .min_w_0()
                    .h_flex()
                    .items_start()
                    .gap_1p5()
                    .pl_1()
                    .child(
                        div()
                            .text_xs()
                            .line_height(px(18.0))
                            .text_color(cx.theme().muted_foreground)
                            .child(prefix),
                    )
                    .child(inline_row),
            );
        } else {
            blocks = blocks.child(
                div()
                    .w_full()
                    .min_w_0()
                    .when(heading_level > 0, gpui_kit::Styled::pt_1)
                    .child(inline_row),
            );
        }
    }

    if in_code_block && !code_lines.is_empty() {
        blocks = blocks.child(
            div()
                .w_full()
                .min_w_0()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .font_family(mono_font)
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(code_lines.join("\n")),
        );
    }

    blocks
}

fn parse_line_structure(trimmed: &str) -> (usize, Option<String>, &str) {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if hashes > 0 && hashes <= 6 && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        return (hashes, None, trimmed[hashes + 1..].trim_start());
    }
    if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
        return (0, Some("•".to_owned()), rest);
    }
    if let Some((num, rest)) = trimmed.split_once(". ")
        && !num.is_empty()
        && num.bytes().all(|b| b.is_ascii_digit())
    {
        return (0, Some(format!("{num}.")), rest);
    }
    (0, None, trimmed)
}

enum InlineToken {
    Plain(String),
    Bold(String),
    Code(String),
    Link { label: String, url: String },
}

fn parse_inline_tokens(input: &str) -> Vec<InlineToken> {
    let mut tokens = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        let next_code = rest.find('`');
        let next_bold = rest.find("**");
        let next_link = find_markdown_link(rest);

        let earliest = [
            next_code.map(|i| (i, 0usize)),
            next_bold.map(|i| (i, 1usize)),
            next_link.as_ref().map(|(i, _, _, _)| (*i, 2usize)),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|(i, _)| *i);

        match earliest {
            Some((idx, 0)) => {
                if idx > 0 {
                    tokens.push(InlineToken::Plain(rest[..idx].to_owned()));
                }
                let after = &rest[idx + 1..];
                if let Some(end) = after.find('`') {
                    tokens.push(InlineToken::Code(after[..end].to_owned()));
                    rest = &after[end + 1..];
                } else {
                    tokens.push(InlineToken::Plain(rest[idx..].to_owned()));
                    break;
                }
            }
            Some((idx, 1)) => {
                if idx > 0 {
                    tokens.push(InlineToken::Plain(rest[..idx].to_owned()));
                }
                let after = &rest[idx + 2..];
                if let Some(end) = after.find("**") {
                    tokens.push(InlineToken::Bold(after[..end].to_owned()));
                    rest = &after[end + 2..];
                } else {
                    tokens.push(InlineToken::Plain(rest[idx..].to_owned()));
                    break;
                }
            }
            Some((idx, 2)) => {
                if let Some((_, label, url, total_end)) = next_link {
                    if idx > 0 {
                        tokens.push(InlineToken::Plain(rest[..idx].to_owned()));
                    }
                    tokens.push(InlineToken::Link { label, url });
                    rest = &rest[total_end..];
                }
            }
            _ => {
                tokens.push(InlineToken::Plain(rest.to_owned()));
                break;
            }
        }
    }
    tokens
}

fn find_markdown_link(input: &str) -> Option<(usize, String, String, usize)> {
    let start = input.find('[')?;
    let after_bracket = &input[start + 1..];
    let close_bracket = after_bracket.find("](")?;
    let label = &after_bracket[..close_bracket];
    let after_paren = &after_bracket[close_bracket + 2..];
    let close_paren = after_paren.find(')')?;
    let url = &after_paren[..close_paren];
    if label.is_empty() || url.is_empty() {
        return None;
    }
    let total_end = start + 1 + close_bracket + 2 + close_paren + 1;
    Some((start, label.to_owned(), url.to_owned(), total_end))
}

#[expect(clippy::too_many_lines)]
pub(super) fn render_chat_entry(
    idx: usize,
    entry: &AgentChatEntry,
    assistant_label: &str,
    on_open_diff: &Rc<AgentDiffCb>,
    on_toggle_expand: &Rc<AgentArgCb<usize>>,
    on_copy: &Rc<AgentArgCb<String>>,
    cx: &App,
) -> gpui_kit::AnyElement {
    match entry {
        AgentChatEntry::User { text, files } => {
            let bubble = Bubble::new()
                .with_variant(BubbleVariant::Secondary)
                .max_w(px(280.0))
                .overflow_hidden()
                .px_3()
                .py_1p5()
                .rounded(px(14.0))
                .children((!files.is_empty()).then(|| {
                    div()
                        .w_full()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().primary)
                        .child(
                            files
                                .iter()
                                .map(|p| {
                                    let name = p
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or_default();
                                    if name.is_empty() {
                                        format!("@{}", p.display())
                                    } else {
                                        format!("@{name}")
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(" "),
                        )
                }))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .child(text.clone()),
                );

            Message::new()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .alignment(MessageAlignment::End)
                .content(MessageContent::new().bubble(bubble))
                .into_any_element()
        }
        AgentChatEntry::Assistant(text) => {
            let cb_copy = Rc::clone(on_copy);
            let text_owned = text.clone();
            let display_model = if assistant_label.trim().is_empty() {
                "Assistant"
            } else {
                assistant_label
            };
            let model_hover_name = display_model.to_owned();
            let model_badge = div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .cursor_default()
                .child(model_provider_icon(display_model, cx))
                .child(div().truncate().child(display_model.to_owned()));
            let model_hover = HoverCard::new(ElementId::Name(
                format!("agent-msg-model-hover-{idx}").into(),
            ))
            .anchor(Anchor::TopLeft)
            .open_delay(Duration::from_millis(350))
            .close_delay(Duration::from_millis(150))
            .trigger(model_badge)
            .content(move |_, _, cx| {
                div()
                    .v_flex()
                    .gap_1()
                    .max_w(px(240.0))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().popover_foreground)
                            .child(model_provider_icon(&model_hover_name, cx))
                            .child(model_hover_name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Assistant response · Use Copy below to copy markdown."),
                    )
            });

            let header = MessageHeader::new()
                .content_inset(false)
                .items_center()
                .child(model_hover);
            let body = Bubble::new()
                .with_variant(BubbleVariant::Ghost)
                .w_full()
                .child(render_markdown_prose(text, cx));
            let footer = MessageFooter::new()
                .content_inset(false)
                .child(
                    Button::new(ElementId::Name(format!("agent-copy-{idx}").into()))
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::Copy)
                        .on_click(move |_, win, app| {
                            cb_copy(text_owned.clone(), win, app);
                        }),
                );

            Message::new()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .alignment(MessageAlignment::Start)
                .py_0p5()
                .header(header)
                .content(MessageContent::new().bubble(body))
                .footer(footer)
                .into_any_element()
        }
        AgentChatEntry::Thought { text, collapsed } => {
            let cb = Rc::clone(on_toggle_expand);
            let line_count = text.lines().count().max(1);
            div()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_1()
                .py_0p5()
                .cursor_pointer()
                .on_click(move |_, win, app| cb(idx, win, app))
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(Icon::new(LucideIcon::Sparkles).xsmall())
                                .child(format!("Thought · {line_count} line(s)")),
                        )
                        .child(
                            Icon::new(if *collapsed {
                                IconName::ChevronRight
                            } else {
                                IconName::ChevronDown
                            })
                            .xsmall()
                            .text_color(cx.theme().muted_foreground),
                        ),
                )
                .children((!*collapsed).then(|| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(text.clone())
                }))
                .into_any_element()
        }
        AgentChatEntry::ToolCall {
            name,
            summary,
            ok,
            output,
            expanded,
            diff,
            ..
        } => {
            let (status_label, status_color) = match ok {
                None => ("Running", cx.theme().primary),
                Some(true) => ("Done", cx.theme().success),
                Some(false) => ("Error", cx.theme().danger),
            };
            let expand_cb = Rc::clone(on_toggle_expand);
            let diff_btn = diff.clone().map(|(rel, before, after)| {
                let cb = Rc::clone(on_open_diff);
                Button::new(ElementId::Name(format!("agent-diff-{idx}").into()))
                    .ghost()
                    .xsmall()
                    .label("Diff")
                    .on_click(move |_, win, app| {
                        cb(rel.clone(), before.clone(), after.clone(), win, app);
                    })
            });
            div()
                .id(ElementId::Name(format!("agent-msg-{idx}").into()))
                .w_full()
                .v_flex()
                .gap_1()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .cursor_pointer()
                .on_click(move |_, win, app| expand_cb(idx, win, app))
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
                                .min_w_0()
                                .flex_1()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(div().size(px(6.0)).rounded_full().bg(status_color))
                                .child(div().truncate().child(if summary.is_empty() {
                                    name.clone()
                                } else {
                                    format!("{name} · {summary}")
                                })),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .children(diff_btn)
                                .child(
                                    div().text_xs().text_color(status_color).child(status_label),
                                ),
                        ),
                )
                .children((*expanded && !output.is_empty()).then(|| {
                    div()
                        .pt_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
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

pub(super) fn render_running_indicator(
    pulse_tick: u64,
    started_epoch: Option<u64>,
    active_tool: Option<&str>,
    cx: &App,
) -> impl IntoElement {
    let dots = match pulse_tick % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };
    let elapsed = started_epoch.map_or(0, |s| now_epoch_secs().saturating_sub(s));
    let label = match active_tool {
        Some(tool) => format!("Running {tool}{dots}"),
        None => format!("Thinking{dots}"),
    };

    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .px_2()
        .py_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child(
                    Icon::new(LucideIcon::Sparkles)
                        .xsmall()
                        .text_color(cx.theme().primary)
                        .with_animation(
                            "agent-thinking-sparkles",
                            Animation::new(Duration::from_secs_f32(1.4))
                                .repeat()
                                .with_easing(ease_in_out),
                            |this, delta| {
                                let pulse = 1.0 - (delta - 0.5).abs() * 1.1;
                                this.opacity(pulse.clamp(0.4, 1.0))
                            },
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(label),
                ),
        )
        .children((elapsed > 0).then(|| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("{elapsed}s"))
        }))
}

