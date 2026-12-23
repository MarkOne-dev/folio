//! Skill card list builders for local, Folio official, and `skills.sh` tabs.

use super::skill_pill;
use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_agent::infrastructure::skills::{AgentSkill, SkillOrigin, format_installs_count};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_kit::prelude::FluentBuilder as _;

fn installed_badge(cx: &gpui_kit::App) -> gpui_kit::AnyElement {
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
}

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(super) fn render_skills_sh_results_section(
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
            if self.skills_sh_searching {
                let mut skeletons = div().w_full().v_flex().gap_2();
                for _ in 0..3 {
                    skeletons = skeletons.child(
                        div()
                            .w_full()
                            .p_3()
                            .rounded(cx.theme().radius_lg)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .v_flex()
                                    .gap_1p5()
                                    .child(
                                        Skeleton::new()
                                            .w(px(170.0))
                                            .h(px(14.0))
                                            .rounded(cx.theme().radius),
                                    )
                                    .child(
                                        Skeleton::new()
                                            .secondary()
                                            .w_3_4()
                                            .h(px(11.0))
                                            .rounded(cx.theme().radius),
                                    ),
                            )
                            .child(
                                Skeleton::new()
                                    .w(px(64.0))
                                    .h(px(24.0))
                                    .rounded(cx.theme().radius),
                            ),
                    );
                }
                return skeletons.into_any_element();
            }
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
                                installed_badge(cx)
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
                    )
                    .when(is_installing, |el| {
                        let (pct, stage) = self
                            .skills_install_progress
                            .get(&item.id)
                            .cloned()
                            .unwrap_or_else(|| (20.0, format!("Installing {}…", item.name)));
                        el.child(
                            div()
                                .w_full()
                                .v_flex()
                                .gap_1()
                                .child(
                                    Progress::new(ElementId::Name(
                                        format!("skill-progress-{idx}").into(),
                                    ))
                                    .xsmall()
                                    .value(pct)
                                    .color(cx.theme().primary),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(cx.theme().primary)
                                        .child(format!("{stage} ({pct:.0}%)")),
                                ),
                        )
                    }),
            );
        }
        col.into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    pub(super) fn render_local_skill_cards(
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
            if self.skills_sh_searching {
                let mut skeletons = div().w_full().v_flex().gap_2();
                for _ in 0..3 {
                    skeletons = skeletons.child(
                        div()
                            .w_full()
                            .p_3()
                            .rounded(cx.theme().radius_lg)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .v_flex()
                                    .gap_1p5()
                                    .child(
                                        Skeleton::new()
                                            .w(px(170.0))
                                            .h(px(14.0))
                                            .rounded(cx.theme().radius),
                                    )
                                    .child(
                                        Skeleton::new()
                                            .secondary()
                                            .w_3_4()
                                            .h(px(11.0))
                                            .rounded(cx.theme().radius),
                                    ),
                            )
                            .child(
                                Skeleton::new()
                                    .w(px(64.0))
                                    .h(px(24.0))
                                    .rounded(cx.theme().radius),
                            ),
                    );
                }
                return skeletons.into_any_element();
            }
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
                                installed_badge(cx)
                            }),
                    ),
            );
        }
        list.into_any_element()
    }
}
