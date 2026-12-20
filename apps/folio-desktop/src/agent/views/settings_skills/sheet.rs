//! Skill detail `Sheet` rendering with Markdown, guardrail notices, and actions.

use super::skill_pill;
use crate::agent::state::SkillDetailState;
use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_agent::application::guardrails::{PromptLocale, build_adapt_skill_prompt_for_locale};
use folio_agent::infrastructure::skills::{
    SkillOrigin, detect_external_skill_conflicts, format_installs_count, strip_yaml_frontmatter,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, WindowExt as _};
use gpui_kit::gpui::{
    ClipboardItem, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use gpui_kit::prelude::FluentBuilder as _;

fn locale_toggle_btn(
    id: &'static str,
    label: &'static str,
    target: PromptLocale,
    active: PromptLocale,
    shell_entity: Entity<FolioShell>,
) -> impl IntoElement {
    let btn = Button::new(id).xsmall().label(label);
    let btn = if active == target {
        btn.primary()
    } else {
        btn.outline()
    };
    btn.on_click(move |_, window, cx| {
        shell_entity.update(cx, |shell, cx| {
            shell.adapt_prompt_locale = target;
            shell.adapt_prompt_preview_open = true;
            cx.notify();
        });
        window.refresh();
    })
}

fn render_adapt_prompt_body(
    skill_name: &str,
    prompt_text: String,
    shell_entity: Entity<FolioShell>,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let name_for_send = skill_name.to_owned();
    div()
        .v_flex()
        .gap_2()
        .child(
            div()
                .w_full()
                .p_2p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(prompt_text),
        )
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_end()
                .gap_1p5()
                .child(
                    Button::new("adapt-prompt-send")
                        .primary()
                        .xsmall()
                        .icon(Icon::new(LucideIcon::Wrench).xsmall())
                        .label("Send to Agent")
                        .on_click(move |_, window, cx| {
                            let name = name_for_send.clone();
                            window.close_sheet(cx);
                            shell_entity.update(cx, |shell, cx| {
                                shell.adapt_skill_to_folio(&name, window, cx);
                            });
                        }),
                ),
        )
        .into_any_element()
}

fn render_adapt_prompt_collapsible(
    skill_name: &str,
    shell_entity: Entity<FolioShell>,
    this: &FolioShell,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let locale = this.adapt_prompt_locale;
    let is_open = this.adapt_prompt_preview_open;
    let ws_root = this
        .workspace
        .as_ref()
        .map_or_else(std::path::PathBuf::new, |w| w.root().to_path_buf());
    let prompt_text = build_adapt_skill_prompt_for_locale(&ws_root, skill_name, locale);
    let prompt_for_copy = prompt_text.clone();
    let shell_toggle = shell_entity.clone();
    let english_btn = locale_toggle_btn(
        "adapt-prompt-locale-en",
        "EN",
        PromptLocale::En,
        locale,
        shell_entity.clone(),
    );
    let spanish_btn = locale_toggle_btn(
        "adapt-prompt-locale-es",
        "ES",
        PromptLocale::Es,
        locale,
        shell_entity.clone(),
    );
    let shell_send = shell_entity;

    let header = div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .id("adapt-prompt-toggle")
                .h_flex()
                .items_center()
                .gap_1p5()
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    shell_toggle.update(cx, |shell, cx| {
                        shell.adapt_prompt_preview_open = !shell.adapt_prompt_preview_open;
                        cx.notify();
                    });
                    window.refresh();
                })
                .child(
                    Icon::new(if is_open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall(),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child("Adaptation prompt (EN / ES)"),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .child(english_btn)
                .child(spanish_btn)
                .child(
                    Button::new("adapt-prompt-copy-header")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(LucideIcon::Copy).xsmall())
                        .label("Copy")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                prompt_for_copy.clone(),
                            ));
                        }),
                ),
        );

    div()
        .w_full()
        .p_2p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .v_flex()
        .gap_2()
        .child(header)
        .when(is_open, |el| {
            el.child(render_adapt_prompt_body(
                skill_name,
                prompt_text,
                shell_send,
                cx,
            ))
        })
        .into_any_element()
}

fn build_sheet_body(
    description: Option<String>,
    conflict_warnings: &[&'static str],
    adapt_prompt: Option<(String, Entity<FolioShell>, &FolioShell)>,
    md_area: gpui_kit::AnyElement,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    div()
        .w_full()
        .v_flex()
        .gap_3()
        .pb_3()
        .when_some(description, |el, d| {
            el.child(div().text_xs().text_color(cx.theme().foreground).child(d))
        })
        .when(!conflict_warnings.is_empty(), |el| {
            el.child(render_guardrail_notice(conflict_warnings, cx))
        })
        .when_some(adapt_prompt, |el, (name, entity, this)| {
            el.child(render_adapt_prompt_collapsible(&name, entity, this, cx))
        })
        .child(md_area)
}

fn build_skills_sh_web_button(id: &'static str, url: String) -> impl IntoElement {
    Button::new(id)
        .outline()
        .small()
        .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
        .label("View on skills.sh")
        .on_click(move |_, _, cx| {
            cx.open_url(&url);
        })
}

fn open_adapt_prompt_dialog(
    name: String,
    shell_for_dialog: Entity<FolioShell>,
    window: &mut gpui_kit::gpui::Window,
    cx: &mut gpui_kit::App,
) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let shell = shell_for_dialog.clone();
        let this = shell.read(cx);
        let locale = this.adapt_prompt_locale;
        let ws_root = this
            .workspace
            .as_ref()
            .map_or_else(std::path::PathBuf::new, |w| w.root().to_path_buf());
        let prompt_text = build_adapt_skill_prompt_for_locale(&ws_root, &name, locale);
        let prompt_copy = prompt_text.clone();
        let name_send = name.clone();
        let shell_send = shell.clone();
        let english_btn = locale_toggle_btn(
            "adapt-dialog-en",
            "EN",
            PromptLocale::En,
            locale,
            shell.clone(),
        );
        let spanish_btn = locale_toggle_btn(
            "adapt-dialog-es",
            "ES",
            PromptLocale::Es,
            locale,
            shell,
        );
        dialog
            .w(gpui_kit::gpui::px(560.0))
            .title(format!("Adapt `{name}` to Folio"))
            .child(
                div()
                    .v_flex()
                    .gap_2p5()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Copy this prompt for your CLI/ACP agent, or send it directly:"),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(english_btn)
                                    .child(spanish_btn),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(gpui_kit::gpui::px(280.0))
                            .overflow_y_scrollbar()
                            .p_3()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(prompt_text),
                    ),
            )
            .footer(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("adapt-dialog-copy")
                            .outline()
                            .small()
                            .icon(Icon::new(LucideIcon::Copy).xsmall())
                            .label("Copy")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    prompt_copy.clone(),
                                ));
                            }),
                    )
                    .child(render_send_to_agent_btn("adapt-dialog-send", name_send, shell_send, true)),
            )
    });
}

fn render_send_to_agent_btn(
    id: &'static str,
    skill_name: String,
    shell_entity: Entity<FolioShell>,
    close_dialogs: bool,
) -> impl IntoElement {
    Button::new(id)
        .primary()
        .small()
        .icon(Icon::new(LucideIcon::Wrench).xsmall())
        .label("Send to Agent")
        .on_click(move |_, window, cx| {
            let skill = skill_name.clone();
            if close_dialogs {
                window.close_all_dialogs(cx);
            }
            window.close_sheet(cx);
            shell_entity.update(cx, |s, cx| {
                s.adapt_skill_to_folio(&skill, window, cx);
            });
        })
}

fn build_adapt_button(
    id: &'static str,
    skill_name: String,
    shell_entity: Entity<FolioShell>,
) -> impl IntoElement {
    Button::new(id)
        .primary()
        .small()
        .icon(Icon::new(LucideIcon::Wrench).xsmall())
        .label("Adapt to Folio")
        .on_click(move |_, window, cx| {
            let name = skill_name.clone();
            let shell_for_dialog = shell_entity.clone();
            shell_entity.update(cx, |shell, cx| {
                shell.adapt_prompt_preview_open = true;
                cx.notify();
            });
            window.refresh();
            open_adapt_prompt_dialog(name, shell_for_dialog, window, cx);
        })
}

fn build_sheet_header(
    icon: impl IntoElement,
    title: String,
    pills: Vec<(String, bool)>,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let mut badges = div().h_flex().flex_wrap().items_center().gap_1p5();
    for (label, tint) in pills {
        badges = badges.child(skill_pill(label, tint, cx));
    }
    div()
        .v_flex()
        .gap_1p5()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(icon)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(title),
                ),
        )
        .child(badges)
        .into_any_element()
}

fn render_guardrail_notice(warnings: &[&'static str], cx: &gpui_kit::App) -> gpui_kit::AnyElement {
    let mut box_el = div()
        .w_full()
        .p_2p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().warning.opacity(0.45))
        .bg(cx.theme().warning.opacity(0.10))
        .v_flex()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().warning)
                .child("Folio Guardrail Notice (AGENTS.md takes precedence)"),
        );
    for w in warnings {
        box_el = box_el.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("• {w}")),
        );
    }
    box_el.into_any_element()
}

fn render_skill_detail_markdown_area(
    id_prefix: &'static str,
    state: Option<&SkillDetailState>,
    local_body: Option<&str>,
    web_url: String,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let body_content = if let Some(local) = local_body.filter(|b| !b.trim().is_empty()) {
        Ok(strip_yaml_frontmatter(local).to_owned())
    } else {
        match state {
            Some(SkillDetailState::Loaded(raw)) => Ok(strip_yaml_frontmatter(raw).to_owned()),
            Some(SkillDetailState::Unavailable(reason)) => Err(Some(reason.as_str())),
            Some(SkillDetailState::Loading) | None => Err(None),
        }
    };

    match body_content {
        Ok(md) => div()
            .w_full()
            .p_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(TextView::markdown(id_prefix, SharedString::from(md)))
            .into_any_element(),
        Err(Some(reason)) => div()
            .w_full()
            .p_4()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .v_flex()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child("SKILL.md preview unavailable"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{reason}. Open it on skills.sh to inspect the full instructions."
                    )),
            )
            .child(
                div().pt_1().child(
                    Button::new((id_prefix, 1usize))
                        .outline()
                        .xsmall()
                        .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                        .label("Open on skills.sh")
                        .on_click(move |_, _, cx| {
                            cx.open_url(&web_url);
                        }),
                ),
            )
            .into_any_element(),
        Err(None) => div()
            .w_full()
            .p_4()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child("Loading SKILL.md…")
            .into_any_element(),
    }
}

impl FolioShell {
    pub(crate) fn populate_skill_detail_sheet(
        sheet: Sheet,
        shell_entity: &Entity<Self>,
        cx: &gpui_kit::App,
    ) -> Sheet {
        let this = shell_entity.read(cx);
        let Some(selected_key) = this.expanded_skill_id.as_deref() else {
            return sheet.title("Skill Details");
        };

        if let Some(item) = this
            .skills_sh_results
            .iter()
            .find(|it| it.id == selected_key)
        {
            return Self::populate_remote_skill_sheet(sheet, shell_entity, this, item, cx);
        }

        let Some(skill) = this.agent_panel.skills.iter().find(|s| {
            selected_key == format!("local:installed:{}", s.name)
                || selected_key == format!("local:folio:{}", s.name)
        }) else {
            return sheet.title("Skill Details");
        };
        Self::populate_local_skill_sheet(sheet, shell_entity, this, selected_key, skill, cx)
    }

    fn populate_remote_skill_sheet(
        sheet: Sheet,
        shell_entity: &Entity<Self>,
        this: &Self,
        item: &folio_agent::infrastructure::skills::SkillsShSearchItem,
        cx: &gpui_kit::App,
    ) -> Sheet {
        let desc = this
            .skills_sh_descriptions
            .get(&item.id)
            .and_then(|d| d.as_deref())
            .map(str::to_owned);
        let detail_state = this.expanded_skill_bodies.get(&item.id);
        let conflict_warnings = match detail_state {
            Some(SkillDetailState::Loaded(raw)) => detect_external_skill_conflicts(raw),
            _ => Vec::new(),
        };
        let is_installed = this
            .agent_panel
            .skills
            .iter()
            .any(|s| s.name == item.skill_id && s.origin == SkillOrigin::Workspace);
        let is_installing = this.skills_sh_installing.contains(&item.id);
        let item_clone = item.clone();
        let web_url = format!("https://skills.sh/{}", item.id);
        let footer_web_url = web_url.clone();
        let shell_for_install = shell_entity.clone();
        let shell_for_adapt = shell_entity.clone();
        let adapt_skill_id = item.skill_id.clone();
        let can_adapt = is_installed
            && !item.skill_id.starts_with("folio-")
            && !conflict_warnings.is_empty();

        let header = build_sheet_header(
            Icon::new(FolioIcon::SkillsSh).small(),
            item.name.clone(),
            vec![
                (format_installs_count(item.installs), true),
                (item.source.clone(), false),
            ],
            cx,
        );

        let adapt_prompt = can_adapt.then(|| {
            (
                adapt_skill_id.clone(),
                shell_entity.clone(),
                this,
            )
        });
        let body = build_sheet_body(
            desc,
            &conflict_warnings,
            adapt_prompt,
            render_skill_detail_markdown_area(
                "skill-sheet-md-view",
                detail_state,
                None,
                web_url,
                cx,
            ),
            cx,
        );

        let footer = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(build_skills_sh_web_button("skill-sheet-web", footer_web_url))
            .child(if is_installed {
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .when(can_adapt, |el| {
                        el.child(build_adapt_button(
                            "skill-sheet-adapt",
                            adapt_skill_id,
                            shell_for_adapt,
                        ))
                    })
                    .child(skill_pill("Installed", true, cx))
                    .into_any_element()
            } else {
                Button::new("skill-sheet-install")
                    .primary()
                    .small()
                    .label(if is_installing { "Installing…" } else { "Install" })
                    .on_click(move |_, _, cx| {
                        let item_for_update = item_clone.clone();
                        shell_for_install.update(cx, |shell, cx| {
                            shell.install_skills_sh_entry(item_for_update, cx);
                        });
                    })
                    .into_any_element()
            });

        sheet.title(header).child(body).footer(footer)
    }

    fn populate_local_skill_sheet(
        sheet: Sheet,
        shell_entity: &Entity<Self>,
        this: &Self,
        selected_key: &str,
        skill: &folio_agent::infrastructure::skills::AgentSkill,
        cx: &gpui_kit::App,
    ) -> Sheet {
        let detail_state = this.expanded_skill_bodies.get(selected_key);
        let conflict_warnings = if skill.name.starts_with("folio-") {
            Vec::new()
        } else {
            detect_external_skill_conflicts(&skill.body)
        };
        let is_remote = skill.origin == SkillOrigin::RemoteCatalog;
        let is_workspace = skill.origin == SkillOrigin::Workspace;
        let can_adapt = is_workspace && !conflict_warnings.is_empty();
        let skill_name = skill.name.clone();
        let remove_name = skill.name.clone();
        let adapt_name = skill.name.clone();
        let web_url = format!("https://skills.sh/markone-dev/folio-skills/{}", skill.name);
        let footer_web_url = web_url.clone();
        let shell_for_rm = shell_entity.clone();
        let shell_for_install = shell_entity.clone();
        let shell_for_adapt = shell_entity.clone();

        let mut pills = vec![(skill.origin.label().to_owned(), !is_remote)];
        if let Some(p) = &skill.path {
            pills.push((p.display().to_string(), false));
        }
        let header = build_sheet_header(
            Icon::new(LucideIcon::BookOpen).small(),
            skill.name.clone(),
            pills,
            cx,
        );

        let adapt_prompt = can_adapt.then(|| (adapt_name.clone(), shell_entity.clone(), this));
        let body = build_sheet_body(
            Some(skill.description.clone()),
            &conflict_warnings,
            adapt_prompt,
            render_skill_detail_markdown_area(
                "skill-local-sheet-md-view",
                detail_state,
                Some(&skill.body),
                web_url,
                cx,
            ),
            cx,
        );

        let footer = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().when(is_remote || skill.name.starts_with("folio-"), |el| {
                el.child(build_skills_sh_web_button(
                    "skill-local-sheet-web",
                    footer_web_url,
                ))
            }))
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .when(can_adapt, |el| {
                        el.child(build_adapt_button(
                            "skill-local-sheet-adapt",
                            adapt_name,
                            shell_for_adapt,
                        ))
                    })
                    .when(is_workspace, |el| {
                        el.child(
                            Button::new("skill-local-sheet-rm")
                                .ghost()
                                .small()
                                .icon(Icon::new(LucideIcon::Trash).xsmall())
                                .label("Remove")
                                .on_click(move |_, _, cx| {
                                    let name = remove_name.clone();
                                    shell_for_rm.update(cx, |shell, cx| {
                                        shell.uninstall_workspace_skill(&name, cx);
                                    });
                                }),
                        )
                    })
                    .when(is_remote, |el| {
                        el.child(
                            Button::new("skill-local-sheet-install")
                                .primary()
                                .small()
                                .label("Install")
                                .on_click(move |_, _, cx| {
                                    let name = skill_name.clone();
                                    shell_for_install.update(cx, |shell, cx| {
                                        shell.install_folio_remote_skill(&name, cx);
                                    });
                                }),
                        )
                    }),
            );

        sheet.title(header).child(body).footer(footer)
    }
}
