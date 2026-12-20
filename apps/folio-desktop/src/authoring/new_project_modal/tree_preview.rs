//! Live directory tree preview and template icon mapping for the New Project modal.

use std::collections::BTreeMap;

use folio_authoring::workspace::DynamicTemplateFile;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

#[derive(Default)]
struct TreeNode {
    dirs: BTreeMap<String, TreeNode>,
    files: Vec<String>,
}

impl TreeNode {
    fn insert(&mut self, path: &str) {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let Some((last, parents)) = parts.split_last() else {
            return;
        };
        let mut cursor = self;
        for dir in parents {
            cursor = cursor.dirs.entry((*dir).to_owned()).or_default();
        }
        if *last != ".gitkeep" && !cursor.files.iter().any(|f| f == last) {
            cursor.files.push((*last).to_owned());
        }
    }

    fn flatten_into(&self, depth: usize, out: &mut Vec<(usize, bool, String)>) {
        for (name, child) in &self.dirs {
            out.push((depth, true, name.clone()));
            child.flatten_into(depth + 1, out);
        }
        let mut sorted_files = self.files.clone();
        sorted_files.sort();
        for name in sorted_files {
            out.push((depth, false, name));
        }
    }
}

pub(super) fn render_template_tree(files: &[DynamicTemplateFile], cx: &App) -> impl IntoElement {
    let mut root = TreeNode::default();
    for file in files {
        root.insert(&file.path);
    }
    let mut rows = Vec::new();
    root.flatten_into(0, &mut rows);

    let mut list = div().w_full().v_flex().gap_0p5();
    for (depth, is_dir, name) in rows {
        #[expect(clippy::cast_precision_loss)]
        let indent = px((depth as f32) * 14.0);
        let icon = if is_dir {
            LucideIcon::Folder
        } else {
            LucideIcon::FileText
        };
        let icon_color = if is_dir {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        };
        list = list.child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .gap_1p5()
                .pl(indent)
                .py_0p5()
                .child(Icon::new(icon).xsmall().text_color(icon_color))
                .child(
                    div()
                        .text_xs()
                        .font_weight(if is_dir {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_dir {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .truncate()
                        .child(SharedString::from(name)),
                ),
        );
    }

    div()
        .id("new-project-tree-preview")
        .w_full()
        .max_h(px(136.0))
        .overflow_y_scroll()
        .p_2p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(list)
}

pub(super) fn template_icon(id: &str) -> LucideIcon {
    match id {
        "typst" => LucideIcon::BookOpen,
        "latex" => LucideIcon::FileCode,
        "dual" => LucideIcon::Layers,
        "hybrid" => LucideIcon::Sparkles,
        _ => LucideIcon::FileText,
    }
}
