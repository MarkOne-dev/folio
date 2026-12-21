//! Presentation views for the Authoring bounded context.

use crate::shell::{ExplorerPromptKind, FolioShell};
use folio_authoring::workspace::is_image_asset_path;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    ClipboardItem, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    div, px,
};
use std::path::PathBuf;

impl FolioShell {

    pub(crate) fn render_search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SEARCH_TITLE));
        let content = if self.search_query.trim().is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SEARCH_EMPTY)))
                .into_any_element()
        } else if self.search_results.is_empty() {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SEARCH_NO_RESULTS)))
                .into_any_element()
        } else {
            let mut list = div().v_flex().gap_1().w_full();
            for item in &self.search_results {
                let rel = item.relative_path.clone();
                let header: SharedString =
                    format!("{}:{}", item.id.as_str(), item.line_number).into();
                let snippet: SharedString = item.snippet.clone().into();
                let row_id =
                    ElementId::Name(format!("search-hit:{}:{}", item.id, item.line_number).into());

                list = list.child(
                    div()
                        .id(row_id)
                        .w_full()
                        .v_flex()
                        .gap_0p5()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_document_path(&rel, window, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .truncate()
                                .child(header),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(snippet),
                        ),
                );
            }
            list.into_any_element()
        };

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_3()
            .gap_3()
            .overflow_hidden()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(title),
            )
            .child(Input::new(&self.search_input))
            .child(
                div()
                    .id("search-results-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content),
            )
    }

    pub(crate) fn render_explorer_prompt_bar(
        &self,
        prompt: &ExplorerPromptKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if let ExplorerPromptKind::DeleteConfirm { target, .. } = prompt {
            let name = target
                .file_name()
                .map_or_else(|| target.display().to_string(), |n| n.to_string_lossy().into_owned());
            return div()
                .w_full()
                .v_flex()
                .gap_1p5()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().danger.opacity(0.6))
                .bg(cx.theme().danger.opacity(0.1))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(format!("Delete \"{name}\"?")),
                )
                .child(
                    div()
                        .h_flex()
                        .justify_end()
                        .gap_1()
                        .child(
                            Button::new("explorer-delete-cancel")
                                .ghost()
                                .xsmall()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_explorer_prompt(cx);
                                })),
                        )
                        .child(
                            Button::new("explorer-delete-confirm")
                                .danger()
                                .xsmall()
                                .label("Delete")
                                .on_click(cx.listener(|this, _, win, cx| {
                                    this.confirm_explorer_prompt(win, cx);
                                })),
                        ),
                )
                .into_any_element();
        }

        let heading = match prompt {
            ExplorerPromptKind::NewFile { parent_dir } => {
                if parent_dir.as_os_str().is_empty() {
                    "New File".to_owned()
                } else {
                    format!("New File in {}/", parent_dir.display())
                }
            }
            ExplorerPromptKind::NewFolder { parent_dir } => {
                if parent_dir.as_os_str().is_empty() {
                    "New Folder".to_owned()
                } else {
                    format!("New Folder in {}/", parent_dir.display())
                }
            }
            ExplorerPromptKind::Rename { target, .. } => {
                format!("Rename {}", target.display())
            }
            ExplorerPromptKind::DeleteConfirm { .. } => unreachable!(),
        };

        div()
            .w_full()
            .v_flex()
            .gap_1()
            .p_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().primary.opacity(0.5))
            .bg(cx.theme().background)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(heading),
                    )
                    .child(
                        Button::new("explorer-prompt-cancel")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_explorer_prompt(cx);
                            })),
                    ),
            )
            .child(Input::new(&self.explorer_input).small())
            .into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    pub(crate) fn render_explorer_context_menu(
        path: PathBuf,
        is_dir: bool,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        type CtxClickCb =
            Box<dyn Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static>;
        let menu_item = |id: &'static str,
                         icon: LucideIcon,
                         label: &'static str,
                         danger: bool,
                         on_click: CtxClickCb| {
            div()
                .id(id)
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2p5()
                .py_1p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .text_color(if danger {
                    cx.theme().danger
                } else {
                    cx.theme().popover_foreground
                })
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().secondary))
                .on_click(on_click)
                .child(Icon::new(icon).xsmall())
                .child(label)
        };

        let mut menu = div()
            .id("explorer-ctx-surface")
            .absolute()
            .left(pos.x)
            .top(pos.y)
            .w(px(200.0))
            .p_1()
            .v_flex()
            .gap_0p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation());

        if is_dir {
            let p1 = path.clone();
            let p2 = path.clone();
            menu = menu
                .child(menu_item(
                    "ctx-new-file",
                    LucideIcon::FilePlus,
                    "New File…",
                    false,
                    Box::new(cx.listener(move |this, _, win, cx| {
                        this.open_explorer_prompt(
                            ExplorerPromptKind::NewFile { parent_dir: p1.clone() },
                            "",
                            "filename.md",
                            win,
                            cx,
                        );
                    })),
                ))
                .child(menu_item(
                    "ctx-new-folder",
                    LucideIcon::FolderPlus,
                    "New Folder…",
                    false,
                    Box::new(cx.listener(move |this, _, win, cx| {
                        this.open_explorer_prompt(
                            ExplorerPromptKind::NewFolder { parent_dir: p2.clone() },
                            "",
                            "folder-name",
                            win,
                            cx,
                        );
                    })),
                ));
        } else {
            let p_open = path.clone();
            let p_dup = path.clone();
            menu = menu
                .child(menu_item(
                    "ctx-open-file",
                    LucideIcon::FileText,
                    "Open",
                    false,
                    Box::new(cx.listener(move |this, _, win, cx| {
                        this.explorer_context_menu = None;
                        if is_image_asset_path(&p_open) {
                            this.open_image_path(&p_open, win, cx);
                        } else {
                            this.open_document_path(&p_open, win, cx);
                        }
                    })),
                ))
                .child(menu_item(
                    "ctx-duplicate-file",
                    LucideIcon::CopyPlus,
                    "Duplicate",
                    false,
                    Box::new(cx.listener(move |this, _, win, cx| {
                        this.duplicate_explorer_file(&p_dup, win, cx);
                    })),
                ));
        }

        let p_ren = path.clone();
        let initial_name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let p_copy = path.clone();
        let p_reveal = path.clone();
        let p_del = path;

        menu = menu
            .child(menu_item(
                "ctx-rename",
                LucideIcon::Pencil,
                "Rename…",
                false,
                Box::new(cx.listener(move |this, _, win, cx| {
                    this.open_explorer_prompt(
                        ExplorerPromptKind::Rename {
                            target: p_ren.clone(),
                            is_dir,
                        },
                        &initial_name,
                        "new-name",
                        win,
                        cx,
                    );
                })),
            ))
            .child(menu_item(
                "ctx-copy-path",
                LucideIcon::Copy,
                "Copy Relative Path",
                false,
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.explorer_context_menu = None;
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        p_copy.to_string_lossy().into_owned(),
                    ));
                    cx.notify();
                })),
            ))
            .child(menu_item(
                "ctx-reveal",
                LucideIcon::FolderOpen,
                "Reveal in File Manager",
                false,
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.reveal_in_file_manager(&p_reveal, cx);
                })),
            ))
            .child(menu_item(
                "ctx-delete",
                LucideIcon::Trash,
                "Delete…",
                true,
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.explorer_context_menu = None;
                    this.explorer_prompt = Some(ExplorerPromptKind::DeleteConfirm {
                        target: p_del.clone(),
                        is_dir,
                    });
                    cx.notify();
                })),
            ));

        div()
            .id("explorer-ctx-backdrop")
            .absolute()
            .inset_0()
            .on_click(cx.listener(|this, _, _, cx| {
                this.explorer_context_menu = None;
                cx.notify();
            }))
            .on_mouse_down(
                gpui_kit::MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.explorer_context_menu = None;
                    cx.notify();
                }),
            )
            .child(menu)
    }

}
