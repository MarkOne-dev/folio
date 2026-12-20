//! Settings → Skills management & `skills.sh` directory view (Master-Detail with rendered Markdown).

use crate::agent::state::{SkillDetailState, SkillsSettingsTab};
use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_agent::infrastructure::skills::{
    AgentSkill, SkillOrigin, detect_external_skill_conflicts, format_installs_count,
    strip_yaml_frontmatter,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::gpui::{
    ClipboardItem, Context, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_kit::prelude::FluentBuilder as _;

fn skill_pill(label: impl Into<String>, primary_tint: bool, cx: &gpui_kit::App) -> impl IntoElement {
    let (bg, fg) = if primary_tint {
        (cx.theme().primary.opacity(0.12), cx.theme().primary)
    } else {
        (cx.theme().background, cx.theme().muted_foreground)
    };
    div()
        .flex_shrink_0()
        .px_1p5()
        .py_0p5()
        .rounded(cx.theme().radius)
        .bg(bg)
        .text_size(px(10.0))
        .text_color(fg)
        .child(label.into())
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
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_skills_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let install_cmd = "npx skills add MarkOne-dev/folio-skills --all -y";
        let installed_skills: Vec<&AgentSkill> = self
            .agent_panel
            .skills
            .iter()
            .filter(|s| s.origin != SkillOrigin::RemoteCatalog)
            .collect();
        let folio_skills: Vec<&AgentSkill> = self
            .agent_panel
            .skills
            .iter()
            .filter(|s| s.origin == SkillOrigin::RemoteCatalog || s.name.starts_with("folio-"))
            .collect();

        let installed_count = installed_skills.len();
        let folio_count = folio_skills.len();
        let remote_count = self.skills_sh_results.len();

        let top_bar = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{installed_count} installed · {folio_count} Folio official · {remote_count} skills.sh"
                    )),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("settings-skills-open-web")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                            .label("skills.sh")
                            .on_click(|_, _, cx| {
                                cx.open_url("https://www.skills.sh/markone-dev/folio-skills");
                            }),
                    )
                    .child(
                        Button::new("settings-skills-copy-cli")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(LucideIcon::Copy).xsmall())
                            .label("Copy CLI")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    install_cmd.to_owned(),
                                ));
                            }),
                    )
                    .child(
                        Button::new("settings-skills-sync")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(LucideIcon::RefreshCw).xsmall())
                            .label("Refresh")
                            .on_click(cx.listener(|_, _, _, cx| {
                                Self::refresh_remote_skills_catalog(cx);
                            })),
                    ),
            );

        let search_row = div()
            .w_full()
            .h_flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.skills_sh_query_input).small()))
            .child(
                Button::new("settings-skills-sh-search-btn")
                    .primary()
                    .small()
                    .icon(Icon::new(LucideIcon::Search).xsmall())
                    .label(if self.skills_sh_searching {
                        "Searching…"
                    } else {
                        "Search skills.sh"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.search_skills_sh_catalog(cx);
                    })),
            );

        let tabs = [
            (
                SkillsSettingsTab::Installed,
                "skills-tab-installed",
                format!("Installed ({installed_count})"),
            ),
            (
                SkillsSettingsTab::FolioOfficial,
                "skills-tab-folio",
                format!("Folio Official ({folio_count})"),
            ),
            (
                SkillsSettingsTab::SkillsSh,
                "skills-tab-sh",
                format!("skills.sh ({remote_count})"),
            ),
        ];
        let mut tab_bar = div().h_flex().items_center().gap_1p5();
        for (tab, id, label) in tabs {
            let active = self.skills_settings_tab == tab;
            let btn = Button::new(id).small().label(label);
            let btn = if active { btn.primary() } else { btn.outline() };
            tab_bar = tab_bar.child(btn.on_click(cx.listener(move |this, _, _, cx| {
                this.skills_settings_tab = tab;
                cx.notify();
            })));
        }

        let needle = self.skills_sh_filter.trim().to_ascii_lowercase();
        let list_body = match self.skills_settings_tab {
            SkillsSettingsTab::Installed => {
                self.render_local_skill_cards("installed", &installed_skills, &needle, cx)
            }
            SkillsSettingsTab::FolioOfficial => {
                self.render_local_skill_cards("folio", &folio_skills, &needle, cx)
            }
            SkillsSettingsTab::SkillsSh => self.render_skills_sh_results_section(&needle, cx),
        };

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(top_bar)
            .when_some(self.skills_sh_status.as_ref(), |el, msg| {
                el.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .px_2p5()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(msg.clone()),
                )
            })
            .child(search_row)
            .child(tab_bar)
            .child(div().w_full().child(list_body))
    }

    #[expect(clippy::too_many_lines)]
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

            let header = div()
                .v_flex()
                .gap_1p5()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(Icon::new(FolioIcon::SkillsSh).small())
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(item.name.clone()),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(skill_pill(format_installs_count(item.installs), true, cx))
                        .child(skill_pill(item.source.clone(), false, cx)),
                );

            let body = div()
                .w_full()
                .v_flex()
                .gap_3()
                .pb_3()
                .when_some(desc, |el, d| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(d),
                    )
                })
                .when(!conflict_warnings.is_empty(), |el| {
                    el.child(render_guardrail_notice(&conflict_warnings, cx))
                })
                .child(render_skill_detail_markdown_area(
                    "skill-sheet-md-view",
                    detail_state,
                    None,
                    web_url,
                    cx,
                ));

            let footer = div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    Button::new("skill-sheet-web")
                        .outline()
                        .small()
                        .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                        .label("View on skills.sh")
                        .on_click(move |_, _, cx| {
                            cx.open_url(&footer_web_url);
                        }),
                )
                .child(if is_installed {
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .when(can_adapt, |el| {
                            el.child(
                                Button::new("skill-sheet-adapt")
                                    .primary()
                                    .small()
                                    .icon(Icon::new(LucideIcon::Wrench).xsmall())
                                    .label("Adapt to Folio")
                                    .on_click(move |_, window, cx| {
                                        let name = adapt_skill_id.clone();
                                        window.close_sheet(cx);
                                        shell_for_adapt.update(cx, |shell, cx| {
                                            shell.adapt_skill_to_folio(&name, window, cx);
                                        });
                                    }),
                            )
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

            return sheet.title(header).child(body).footer(footer);
        }

        let Some(skill) = this.agent_panel.skills.iter().find(|s| {
            selected_key == format!("local:installed:{}", s.name)
                || selected_key == format!("local:folio:{}", s.name)
        }) else {
            return sheet.title("Skill Details");
        };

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

        let header = div()
            .v_flex()
            .gap_1p5()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(Icon::new(LucideIcon::BookOpen).small())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(skill.name.clone()),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(skill_pill(skill.origin.label(), !is_remote, cx))
                    .when_some(skill.path.as_ref(), |el, p| {
                        el.child(skill_pill(p.display().to_string(), false, cx))
                    }),
            );

        let body = div()
            .w_full()
            .v_flex()
            .gap_3()
            .pb_3()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(skill.description.clone()),
            )
            .when(!conflict_warnings.is_empty(), |el| {
                el.child(render_guardrail_notice(&conflict_warnings, cx))
            })
            .child(render_skill_detail_markdown_area(
                "skill-local-sheet-md-view",
                detail_state,
                Some(&skill.body),
                web_url,
                cx,
            ));

        let footer = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div().when(is_remote || skill.name.starts_with("folio-"), |el| {
                    el.child(
                        Button::new("skill-local-sheet-web")
                            .outline()
                            .small()
                            .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                            .label("View on skills.sh")
                            .on_click(move |_, _, cx| {
                                cx.open_url(&footer_web_url);
                            }),
                    )
                }),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .when(can_adapt, |el| {
                        el.child(
                            Button::new("skill-local-sheet-adapt")
                                .primary()
                                .small()
                                .icon(Icon::new(LucideIcon::Wrench).xsmall())
                                .label("Adapt to Folio")
                                .on_click(move |_, window, cx| {
                                    let name = adapt_name.clone();
                                    window.close_sheet(cx);
                                    shell_for_adapt.update(cx, |shell, cx| {
                                        shell.adapt_skill_to_folio(&name, window, cx);
                                    });
                                }),
                        )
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

    #[expect(clippy::too_many_lines)]
    fn render_skills_sh_results_section(
        &self,
        needle: &str,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let filtered: Vec<_> = self
            .skills_sh_results
            .iter()
            .filter(|item| {
                needle.is_empty()
                    || item.name.to_ascii_lowercase().contains(needle)
                    || item.source.to_ascii_lowercase().contains(needle)
                    || self
                        .skills_sh_descriptions
                        .get(&item.id)
                        .and_then(|d| d.as_deref())
                        .is_some_and(|d| d.to_ascii_lowercase().contains(needle))
            })
            .collect();

        if filtered.is_empty() {
            return div()
                .w_full()
                .p_6()
                .rounded(cx.theme().radius_lg)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No matching skills. Click \"Search skills.sh\" to query the public directory.")
                .into_any_element();
        }

        let mut col = div().w_full().v_flex().gap_2();
        for (idx, item) in filtered.into_iter().enumerate() {
            let is_installing = self.skills_sh_installing.contains(&item.id);
            let is_installed = self
                .agent_panel
                .skills
                .iter()
                .any(|s| s.name == item.skill_id && s.origin == SkillOrigin::Workspace);
            let is_expanded = self.expanded_skill_id.as_deref() == Some(item.id.as_str());
            let detail_key = item.id.clone();
            let detail_source = item.source.clone();
            let detail_skill_id = item.skill_id.clone();
            let item_clone = item.clone();
            let installs_label = format_installs_count(item.installs);
            let web_url = format!("https://skills.sh/{}", item.id);
            let subtitle = self
                .skills_sh_descriptions
                .get(&item.id)
                .and_then(|d| d.as_deref())
                .map_or_else(|| item.source.clone(), str::to_owned);
            let (border_color, card_bg) = if is_installing {
                (
                    cx.theme().primary.opacity(0.60),
                    cx.theme().primary.opacity(0.05),
                )
            } else if is_expanded {
                (
                    cx.theme().primary.opacity(0.65),
                    cx.theme().accent.opacity(0.28),
                )
            } else {
                (cx.theme().border, cx.theme().secondary)
            };

            let title_row = div()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(Icon::new(FolioIcon::SkillsSh).small())
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(item.name.clone()),
                )
                .child(skill_pill(installs_label, true, cx));

            col = col.child(
                div()
                    .id(ElementId::Name(format!("skills-sh-card-{idx}").into()))
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(border_color)
                    .bg(card_bg)
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(cx.theme().accent.opacity(0.32))
                            .border_color(cx.theme().primary.opacity(0.45))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_skill_detail(
                            detail_key.clone(),
                            Some(detail_source.clone()),
                            detail_skill_id.clone(),
                            window,
                            cx,
                        );
                    }))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(title_row)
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
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new(ElementId::Name(format!("skills-sh-web-{idx}").into()))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                                    .tooltip(format!("{} · View on skills.sh", item.source))
                                    .on_click(move |_, _, cx| {
                                        cx.open_url(&web_url);
                                    }),
                            )
                            .child(if is_installed {
                                div()
                                    .h_flex()
                                    .items_center()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().success.opacity(0.14))
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().success)
                                    .child("Installed")
                                    .into_any_element()
                            } else {
                                Button::new(ElementId::Name(
                                    format!("skills-sh-install-{idx}").into(),
                                ))
                                .primary()
                                .xsmall()
                                .label(if is_installing { "Installing…" } else { "Install" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.install_skills_sh_entry(item_clone.clone(), cx);
                                }))
                                .into_any_element()
                            }),
                    ),
            );
        }
        col.into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    fn render_local_skill_cards(
        &self,
        prefix: &str,
        skills: &[&AgentSkill],
        needle: &str,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let filtered: Vec<&AgentSkill> = skills
            .iter()
            .copied()
            .filter(|s| {
                needle.is_empty()
                    || s.name.to_ascii_lowercase().contains(needle)
                    || s.description.to_ascii_lowercase().contains(needle)
            })
            .collect();

        if filtered.is_empty() {
            return div()
                .w_full()
                .p_6()
                .rounded(cx.theme().radius_lg)
                .border_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No skills in this view yet. Browse Folio Official or skills.sh to install.")
                .into_any_element();
        }

        let mut list = div().w_full().v_flex().gap_2();
        for (idx, skill) in filtered.into_iter().enumerate() {
            let scope = skill.origin.label();
            let is_remote = skill.origin == SkillOrigin::RemoteCatalog;
            let is_workspace = skill.origin == SkillOrigin::Workspace;
            let skill_name = skill.name.clone();
            let remove_name = skill.name.clone();
            let detail_key = format!("local:{prefix}:{}", skill.name);
            let is_expanded = self.expanded_skill_id.as_deref() == Some(detail_key.as_str());
            let detail_skill_name = skill.name.clone();
            let folio_skills_url =
                format!("https://skills.sh/markone-dev/folio-skills/{}", skill.name);
            let tooltip_path = skill.path.as_ref().map_or_else(
                || "MarkOne-dev/folio-skills · View on skills.sh".to_owned(),
                |p| p.display().to_string(),
            );

            let title_row = div()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(Icon::new(LucideIcon::BookOpen).small())
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(skill.name.clone()),
                )
                .child(skill_pill(scope, !is_remote, cx));

            list = list.child(
                div()
                    .id(ElementId::Name(format!("settings-skill-{prefix}-{idx}").into()))
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if is_expanded {
                        cx.theme().primary.opacity(0.65)
                    } else {
                        cx.theme().border
                    })
                    .bg(if is_expanded {
                        cx.theme().accent.opacity(0.28)
                    } else {
                        cx.theme().secondary
                    })
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(cx.theme().accent.opacity(0.32))
                            .border_color(cx.theme().primary.opacity(0.45))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_skill_detail(
                            detail_key.clone(),
                            None,
                            detail_skill_name.clone(),
                            window,
                            cx,
                        );
                    }))
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(title_row)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(skill.description.clone()),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .when(is_remote || skill.name.starts_with("folio-"), |el| {
                                el.child(
                                    Button::new(ElementId::Name(
                                        format!("settings-skill-web-{prefix}-{idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                                    .tooltip(tooltip_path.clone())
                                    .on_click(move |_, _, cx| {
                                        cx.open_url(&folio_skills_url);
                                    }),
                                )
                            })
                            .when(is_workspace, |el| {
                                el.child(
                                    Button::new(ElementId::Name(
                                        format!("settings-skill-rm-{prefix}-{idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(LucideIcon::Trash).xsmall())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.uninstall_workspace_skill(&remove_name, cx);
                                    })),
                                )
                            })
                            .child(if is_remote {
                                Button::new(ElementId::Name(
                                    format!("settings-skill-install-{prefix}-{idx}").into(),
                                ))
                                .primary()
                                .xsmall()
                                .label("Install")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.install_folio_remote_skill(&skill_name, cx);
                                }))
                                .into_any_element()
                            } else {
                                div()
                                    .h_flex()
                                    .items_center()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().success.opacity(0.14))
                                    .text_size(px(10.0))
                                    .text_color(cx.theme().success)
                                    .child("Installed")
                                    .into_any_element()
                            }),
                    ),
            );
        }
        list.into_any_element()
    }
}
