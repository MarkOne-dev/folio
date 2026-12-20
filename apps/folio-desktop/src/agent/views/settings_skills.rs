//! Settings → Skills management & `skills.sh` directory view (3-tab Zed-style layout).

use crate::agent::state::SkillsSettingsTab;
use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_agent::infrastructure::skills::{AgentSkill, SkillOrigin, format_installs_count};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    ClipboardItem, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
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
        let body = match self.skills_settings_tab {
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
            .child(body)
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
            let item_clone = item.clone();
            let installs_label = format_installs_count(item.installs);
            let web_url = format!("https://skills.sh/{}", item.id);
            let subtitle = self
                .skills_sh_descriptions
                .get(&item.id)
                .and_then(|d| d.as_deref())
                .map_or_else(|| item.source.clone(), str::to_owned);
            let is_expanded = self.expanded_skill_id.as_deref() == Some(item.id.as_str());
            let detail_key = item.id.clone();
            let detail_source = item.source.clone();
            let detail_skill_id = item.skill_id.clone();
            let full_desc = self
                .skills_sh_descriptions
                .get(&item.id)
                .and_then(|d| d.as_deref())
                .map(str::to_owned);
            let body_preview = self.expanded_skill_bodies.get(&item.id).cloned();

            let (border_color, card_bg) = if is_installing {
                (
                    cx.theme().primary.opacity(0.60),
                    cx.theme().primary.opacity(0.05),
                )
            } else if is_expanded {
                (cx.theme().primary.opacity(0.55), cx.theme().secondary)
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
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_skill_detail(
                            detail_key.clone(),
                            Some(detail_source.clone()),
                            detail_skill_id.clone(),
                            cx,
                        );
                    }))
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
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
                                        Button::new(ElementId::Name(
                                            format!("skills-sh-web-{idx}").into(),
                                        ))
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
                                        .label(if is_installing {
                                            "Installing…"
                                        } else {
                                            "Install"
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.install_skills_sh_entry(item_clone.clone(), cx);
                                        }))
                                        .into_any_element()
                                    }),
                            ),
                    )
                    .when(is_expanded, |el| {
                        let md_text = body_preview
                            .clone()
                            .unwrap_or_else(|| "Loading SKILL.md…".to_owned());
                        el.child(
                            div()
                                .w_full()
                                .pt_2()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .v_flex()
                                .gap_1p5()
                                .when_some(full_desc.clone(), |d, desc| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().foreground)
                                            .child(desc),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("Source: {}", item.source)),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("skills-sh-detail-body-{idx}").into(),
                                        ))
                                        .w_full()
                                        .max_h(px(200.0))
                                        .overflow_y_scroll()
                                        .p_2()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(md_text),
                                ),
                        )
                    }),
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

            let detail_key = format!("local:{prefix}:{}", skill.name);
            let is_expanded = self.expanded_skill_id.as_deref() == Some(detail_key.as_str());
            let detail_skill_name = skill.name.clone();
            let detail_body = if skill.body.trim().is_empty() {
                self.expanded_skill_bodies.get(&detail_key).cloned()
            } else {
                Some(skill.body.clone())
            };

            list = list.child(
                div()
                    .id(ElementId::Name(format!("settings-skill-{prefix}-{idx}").into()))
                    .w_full()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if is_expanded {
                        cx.theme().primary.opacity(0.55)
                    } else {
                        cx.theme().border
                    })
                    .bg(cx.theme().secondary)
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(cx.theme().accent.opacity(0.32))
                            .border_color(cx.theme().primary.opacity(0.45))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_skill_detail(
                            detail_key.clone(),
                            None,
                            detail_skill_name.clone(),
                            cx,
                        );
                    }))
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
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
                    )
                    .when(is_expanded, |el| {
                        let md_text = detail_body
                            .clone()
                            .unwrap_or_else(|| "Loading SKILL.md…".to_owned());
                        el.child(
                            div()
                                .w_full()
                                .pt_2()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().foreground)
                                        .child(skill.description.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(tooltip_path.clone()),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("settings-skill-detail-{prefix}-{idx}").into(),
                                        ))
                                        .w_full()
                                        .max_h(px(200.0))
                                        .overflow_y_scroll()
                                        .p_2()
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().background)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(md_text),
                                ),
                        )
                    }),
            );
        }
        list.into_any_element()
    }
}
