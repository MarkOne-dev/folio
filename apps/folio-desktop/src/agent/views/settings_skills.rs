//! Settings → Agent → Skills management view.

use crate::shell::FolioShell;
use folio_agent::infrastructure::skills::{discover_skills, scaffold_builtin_skill};
use folio_authoring::workspace::Workspace;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::gpui::{
    ClipboardItem, Context, ElementId, FontWeight, IntoElement, ParentElement as _, Styled as _,
    div,
};

impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_skills_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws_root = self.workspace.as_ref().map(Workspace::root);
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
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Agent Skills (skills.sh)"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Workspace (.agents/skills), global (~/.agents/skills), and Folio built-in skills."),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1p5()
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
                                    .label("Copy skills.sh CLI")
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
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(install_cmd),
            );

        let mut list = div().w_full().v_flex().gap_2();
        for (idx, skill) in self.agent_panel.skills.iter().enumerate() {
            let scope = match (&skill.path, ws_root) {
                (Some(p), Some(root)) if p.starts_with(root) => "Workspace",
                (Some(_), _) => "Global",
                (None, _) => "Built-in",
            };
            let is_active = self.agent_panel.active_skill.as_deref() == Some(skill.name.as_str());
            let is_builtin = skill.builtin;
            let has_disk_path = skill.path.is_some();
            let skill_name = skill.name.clone();
            let path_label = skill.path.as_ref().map_or_else(
                || "Embedded in Folio (installed on demand)".to_owned(),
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
                    .border_color(if is_active {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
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
                                Button::new(ElementId::Name(
                                    format!("settings-skill-use-{idx}").into(),
                                ))
                                .xsmall()
                                .outline()
                                .label(if is_builtin && !has_disk_path && ws_root.is_some() {
                                    "Install & Use"
                                } else if is_active {
                                    "Active"
                                } else {
                                    "Activate"
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_builtin
                                        && !has_disk_path
                                        && let Some(ws) = &mut this.workspace
                                    {
                                        let _ = scaffold_builtin_skill(ws.root(), &skill_name);
                                        let _ = ws.refresh_index();
                                        this.agent_panel.skills = discover_skills(ws.root());
                                    }
                                    this.agent_panel.active_skill = Some(skill_name.clone());
                                    this.agent_panel.open = true;
                                    cx.notify();
                                })),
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

        div()
            .w_full()
            .v_flex()
            .gap_3()
            .child(header_card)
            .child(list)
    }
}
