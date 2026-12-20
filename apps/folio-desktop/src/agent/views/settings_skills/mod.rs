//! Settings → Skills management & `skills.sh` directory view.

mod cards;
mod sheet;

use crate::agent::state::SkillsSettingsTab;
use crate::icons::FolioIcon;
use crate::shell::FolioShell;
use folio_agent::infrastructure::skills::{AgentSkill, SkillOrigin};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    ClipboardItem, Context, IntoElement, ParentElement as _, Styled as _, div, px,
};
use gpui_kit::prelude::FluentBuilder as _;

pub(super) fn skill_pill(
    label: impl Into<String>,
    primary_tint: bool,
    cx: &gpui_kit::App,
) -> impl IntoElement {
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
                            .loading(self.skills_sh_searching)
                            .icon(Icon::new(LucideIcon::RefreshCw).xsmall())
                            .label(if self.skills_sh_searching {
                                "Refreshing…"
                            } else {
                                "Refresh"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.skills_sh_searching = true;
                                this.ensure_lsp_animation_ticker(cx);
                                Self::refresh_remote_skills_catalog(cx);
                                cx.notify();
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
}
