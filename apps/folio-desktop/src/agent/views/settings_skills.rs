//! Settings → Skills management & `skills.sh` directory view.

use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_agent::infrastructure::skills::{SkillOrigin, format_installs_count};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    ClipboardItem, Context, ElementId, FontWeight, IntoElement, ParentElement as _, Styled as _,
    div,
};
use gpui_kit::prelude::FluentBuilder as _;

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_skills_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let install_cmd = "npx skills add MarkOne-dev/folio-skills --all -y";

        let header_card = div()
            .w_full()
            .v_flex()
            .gap_2()
            .p_3p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .gap_0p5()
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
                                            .child("Agent Skills (skills.sh)"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Browse and install skills from skills.sh, MarkOne-dev/folio-skills, or manage workspace skills."),
                            ),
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
                                Button::new("settings-skills-sync")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(LucideIcon::RefreshCw).xsmall())
                                    .label("Sync")
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        Self::refresh_remote_skills_catalog(cx);
                                    })),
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
                            ),
                    ),
            )
            .child(
                div()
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
                                "Search"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.search_skills_sh_catalog(cx);
                            })),
                    ),
            )
            .when_some(self.skills_sh_status.as_ref(), |el, msg| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(msg.clone()),
                )
            });

        div()
            .w_full()
            .v_flex()
            .gap_4()
            .child(header_card)
            .child(self.render_installed_skills_section(cx))
            .when(!self.skills_sh_results.is_empty(), |el| {
                el.child(self.render_skills_sh_results_section(cx))
            })
    }

    #[expect(clippy::too_many_lines)]
    fn render_skills_sh_results_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = div().w_full().v_flex().gap_2().child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child(format!("skills.sh Directory ({})", self.skills_sh_results.len())),
        );

        for (idx, item) in self.skills_sh_results.iter().enumerate() {
            let is_installing = self.skills_sh_installing.contains(&item.id);
            let is_installed = self
                .agent_panel
                .skills
                .iter()
                .any(|s| s.name == item.skill_id && s.origin == SkillOrigin::Workspace);
            let item_clone = item.clone();
            let installs_label = format_installs_count(item.installs);
            let web_url = format!("https://skills.sh/{}", item.id);
            col = col.child(
                div()
                    .w_full()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_2p5()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .child(
                        div()
                            .v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_0p5()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().foreground)
                                            .child(item.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded(cx.theme().radius)
                                            .bg(cx.theme().secondary)
                                            .text_xs()
                                            .text_color(cx.theme().primary)
                                            .child(installs_label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(item.source.clone()),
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
                                    .tooltip("View on skills.sh")
                                    .on_click(move |_, _, cx| {
                                        cx.open_url(&web_url);
                                    }),
                            )
                            .child(if is_installed {
                                Button::new(ElementId::Name(
                                    format!("skills-sh-installed-{idx}").into(),
                                ))
                                .ghost()
                                .xsmall()
                                .label("Installed")
                            } else {
                                Button::new(ElementId::Name(
                                    format!("skills-sh-install-{idx}").into(),
                                ))
                                .outline()
                                .xsmall()
                                .label(if is_installing { "Installing…" } else { "Install" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.install_skills_sh_entry(item_clone.clone(), cx);
                                }))
                            }),
                    ),
            );
        }
        col
    }

    #[expect(clippy::too_many_lines)]
    fn render_installed_skills_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div().w_full().v_flex().gap_2().child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "Workspace, Global & Folio Catalog ({})",
                    self.agent_panel.skills.len()
                )),
        );

        for (idx, skill) in self.agent_panel.skills.iter().enumerate() {
            let scope = skill.origin.label();
            let is_remote = skill.origin == SkillOrigin::RemoteCatalog;
            let is_workspace = skill.origin == SkillOrigin::Workspace;
            let skill_name = skill.name.clone();
            let remove_name = skill.name.clone();
            let folio_skills_url =
                format!("https://skills.sh/markone-dev/folio-skills/{}", skill.name);
            let path_label = skill.path.as_ref().map_or_else(
                || "Remote MarkOne-dev/folio-skills".to_owned(),
                |p| p.display().to_string(),
            );

            list = list.child(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .p_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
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
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().foreground)
                                            .child(skill.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded(cx.theme().radius)
                                            .bg(cx.theme().secondary)
                                            .text_xs()
                                            .text_color(cx.theme().primary)
                                            .child(scope),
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
                                                format!("settings-skill-web-{idx}").into(),
                                            ))
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(FolioIcon::SkillsSh).xsmall())
                                            .tooltip("View on skills.sh")
                                            .on_click(move |_, _, cx| {
                                                cx.open_url(&folio_skills_url);
                                            }),
                                        )
                                    })
                                    .when(is_workspace, |el| {
                                        el.child(
                                            Button::new(ElementId::Name(
                                                format!("settings-skill-rm-{idx}").into(),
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
                                            format!("settings-skill-install-{idx}").into(),
                                        ))
                                        .xsmall()
                                        .outline()
                                        .label("Install")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.install_folio_remote_skill(&skill_name, cx);
                                        }))
                                    } else {
                                        Button::new(ElementId::Name(
                                            format!("settings-skill-installed-{idx}").into(),
                                        ))
                                        .xsmall()
                                        .ghost()
                                        .label("Installed")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(skill.description.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(path_label),
                    ),
            );
        }
        list
    }
}
