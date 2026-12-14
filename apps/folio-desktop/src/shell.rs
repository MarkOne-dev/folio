//! Minimalist, theme-aware desktop App Shell with workspace explorer, editor, and live preview.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use folio_analyzer::default_analyzer;
use folio_core::{Diagnostic, DocumentFormat, DocumentId, WorkspaceFileResolver};
use folio_engine_typst::TypstEngine;
use folio_i18n::locales::{self, keys};
use folio_i18n::{InMemoryCatalog, LocalizedMessage, Translator};
use folio_runtime::{
    EngineRegistry, FolioRuntimeHandle, RuntimeCommand, RuntimeEvent, SnapshotResolver,
    spawn_runtime,
};
use folio_vcs::{GitCliProvider, VcsProvider};
use folio_workspace::Workspace;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode, TitleBar,
};
use gpui_kit::{
    AppContext as _, ClickEvent, Context, ElementId, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, PathPromptOptions,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};

use crate::command_palette::PaletteCommand;
use crate::diagnostics_panel::{DiagnosticRow, render_diagnostics_panel};
use crate::preview::{PreviewContent, render_preview_pane};

/// Active UI language supported by the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiLocale {
    English,
    Spanish,
}

impl UiLocale {
    const fn toggle(self) -> Self {
        match self {
            Self::English => Self::Spanish,
            Self::Spanish => Self::English,
        }
    }

    const fn short_code(self) -> &'static str {
        match self {
            Self::English => "EN",
            Self::Spanish => "ES",
        }
    }

    fn catalog(self) -> InMemoryCatalog {
        match self {
            Self::English => locales::english(),
            Self::Spanish => locales::spanish(),
        }
    }
}

/// Top-level desktop workspace shell.
// Panel visibility toggles and editor sync guard are independent booleans.
#[expect(clippy::struct_excessive_bools)]
pub struct FolioShell {
    sidebar_open: bool,
    preview_open: bool,
    diagnostics_open: bool,
    palette_open: bool,
    palette_input: Entity<InputState>,
    palette_query: String,
    locale: UiLocale,
    english_catalog: InMemoryCatalog,
    active_catalog: InMemoryCatalog,
    workspace: Option<Workspace>,
    git_branch: Option<String>,
    open_tabs: Vec<DocumentId>,
    active_doc: Option<DocumentId>,
    editor: Entity<EditorState>,
    syncing_editor: bool,
    preview: PreviewContent,
    diagnostics: Vec<Diagnostic>,
    status_error: Option<String>,
    _tokio_runtime: Arc<tokio::runtime::Runtime>,
    runtime_handle: FolioRuntimeHandle,
    _editor_sub: Subscription,
    _palette_sub: Subscription,
}

impl FolioShell {
    /// Creates a new shell initialized in English with explorer and live preview panes open.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let locale = UiLocale::English;
        let editor = cx.new(|cx| EditorState::new(window, cx));
        let editor_sub = cx.subscribe(&editor, |this, editor, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && !this.syncing_editor {
                this.on_editor_changed(editor.read(cx).value().as_ref(), cx);
            }
        });
        let palette_input = cx.new(|cx| InputState::new(window, cx));
        let palette_sub = cx.subscribe(&palette_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.palette_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });

        let tokio_runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap_or_else(|err| panic!("failed to start tokio runtime: {err}")),
        );

        let engines = EngineRegistry::new().with_engine(TypstEngine::new());
        let analyzer = Arc::new(default_analyzer());
        let (runtime_handle, mut event_rx) = {
            let _guard = tokio_runtime.enter();
            spawn_runtime(engines, analyzer, 32)
        };

        cx.spawn_in(window, async move |this, cx| {
            loop {
                let (next_event, returned_rx) = cx
                    .background_executor()
                    .spawn(async move {
                        let event = event_rx.blocking_recv();
                        (event, event_rx)
                    })
                    .await;
                event_rx = returned_rx;

                let Some(event) = next_event else {
                    break;
                };
                if this
                    .update_in(cx, |shell, _, cx| {
                        shell.apply_runtime_event(event, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        Self {
            sidebar_open: true,
            preview_open: true,
            diagnostics_open: false,
            palette_open: false,
            palette_input,
            palette_query: String::new(),
            locale,
            english_catalog: locales::english(),
            active_catalog: locale.catalog(),
            workspace: None,
            git_branch: None,
            open_tabs: Vec::new(),
            active_doc: None,
            editor,
            syncing_editor: false,
            preview: PreviewContent::Empty,
            diagnostics: Vec::new(),
            status_error: None,
            _tokio_runtime: tokio_runtime,
            runtime_handle,
            _editor_sub: editor_sub,
            _palette_sub: palette_sub,
        }
    }

    fn t(&self, message: &LocalizedMessage) -> SharedString {
        let fallback = (self.locale != UiLocale::English).then_some(&self.english_catalog as _);
        Translator::new(&self.active_catalog, fallback)
            .format(message)
            .into()
    }

    fn apply_runtime_event(&mut self, event: RuntimeEvent, cx: &mut Context<Self>) {
        match event {
            RuntimeEvent::DocumentCompiled {
                document_id,
                compiled,
                diagnostics,
                ..
            } => {
                if self.active_doc.as_ref() == Some(&document_id) {
                    self.preview = PreviewContent::from_pages(compiled.pages());
                    self.diagnostics = diagnostics;
                    cx.notify();
                }
            }
            RuntimeEvent::UnsupportedFormat { document_id, .. } => {
                if self.active_doc.as_ref() == Some(&document_id) {
                    self.preview = PreviewContent::Unsupported;
                    cx.notify();
                }
            }
            RuntimeEvent::CompileFailed {
                document_id, error, ..
            } => {
                if self.active_doc.as_ref() == Some(&document_id) {
                    self.status_error = Some(error);
                    cx.notify();
                }
            }
            RuntimeEvent::DocumentClosed { document_id } => {
                if self.active_doc.as_ref() == Some(&document_id) {
                    self.diagnostics.clear();
                    self.preview = PreviewContent::Empty;
                    cx.notify();
                }
            }
        }
    }

    fn refresh_preview_for_active(&mut self) {
        let (Some(workspace), Some(doc_id)) = (&self.workspace, &self.active_doc) else {
            self.preview = PreviewContent::Empty;
            self.diagnostics.clear();
            return;
        };
        let Some(snapshot) = workspace.snapshot(doc_id) else {
            self.preview = PreviewContent::Empty;
            return;
        };

        if snapshot.format() == &DocumentFormat::MARKDOWN {
            self.preview = PreviewContent::Markdown(snapshot.text().to_owned().into());
            self.diagnostics.clear();
            return;
        }

        if snapshot.format() == &DocumentFormat::TYPST {
            self.preview = PreviewContent::Compiling;
            let mut files = BTreeMap::<PathBuf, Vec<u8>>::new();
            for entry in workspace.entries() {
                if let Ok(bytes) = workspace.read_bytes(entry.relative_path()) {
                    files.insert(entry.relative_path().to_path_buf(), bytes);
                }
            }
            let resolver: Arc<dyn WorkspaceFileResolver> = Arc::new(SnapshotResolver::new(files));
            let _ = self.runtime_handle.try_send(RuntimeCommand::Compile {
                document: snapshot,
                resolver,
            });
            return;
        }

        self.preview = PreviewContent::Unsupported;
    }

    fn on_editor_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        if let (Some(workspace), Some(active_id)) = (&mut self.workspace, &self.active_doc)
            && let Some(buffer) = workspace.buffer_mut(active_id)
        {
            buffer.set_text(text);
            self.status_error = None;
            self.refresh_preview_for_active();
            cx.notify();
        }
    }

    fn toggle_sidebar(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    fn toggle_preview(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.preview_open = !self.preview_open;
        cx.notify();
    }

    fn toggle_diagnostics(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.diagnostics_open = !self.diagnostics_open;
        cx.notify();
    }

    fn open_palette(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_PLACEHOLDER));
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_input.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
            state.set_value("", window, cx);
            state.focus_handle(cx).focus(window, cx);
        });
        cx.notify();
    }

    fn close_palette(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        self.palette_query.clear();
        cx.notify();
    }

    fn on_palette_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            self.palette_open = false;
            self.palette_query.clear();
            cx.notify();
        }
    }

    fn execute_command(
        &mut self,
        command: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_query.clear();
        let dummy = ClickEvent::default();
        match command {
            PaletteCommand::OpenFolder => self.prompt_open_folder(&dummy, window, cx),
            PaletteCommand::SaveDocument => self.save_active_document(&dummy, window, cx),
            PaletteCommand::ToggleSidebar => self.toggle_sidebar(&dummy, window, cx),
            PaletteCommand::TogglePreview => self.toggle_preview(&dummy, window, cx),
            PaletteCommand::ToggleDiagnostics => self.toggle_diagnostics(&dummy, window, cx),
            PaletteCommand::ToggleTheme => self.toggle_theme(&dummy, window, cx),
            PaletteCommand::SwitchLocale => self.toggle_locale(&dummy, window, cx),
        }
    }

    fn toggle_locale(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.locale = self.locale.toggle();
        self.active_catalog = self.locale.catalog();
        cx.notify();
    }

    // Required signature for `Context::listener`.
    #[expect(clippy::unused_self)]
    fn toggle_theme(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let next = if cx.theme().mode.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(next, Some(window), cx);
        cx.notify();
    }

    // Required signature for `Context::listener`.
    #[expect(clippy::unused_self)]
    fn prompt_open_folder(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(root) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.load_workspace(&root, window, cx);
            });
        })
        .detach();
    }

    fn load_workspace(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(workspace) = Workspace::open(root) else {
            return;
        };

        self.git_branch = GitCliProvider::new()
            .status(workspace.root())
            .ok()
            .and_then(|status| status.branch().map(ToOwned::to_owned));
        self.open_tabs.clear();
        self.active_doc = None;
        self.diagnostics.clear();
        self.preview = PreviewContent::Empty;
        self.status_error = None;
        self.workspace = Some(workspace);
        self.sidebar_open = true;

        let first_doc = self.workspace.as_ref().and_then(|ws| {
            ws.entries()
                .next()
                .map(|entry| entry.relative_path().to_path_buf())
        });
        if let Some(rel_path) = first_doc {
            self.open_document_path(&rel_path, window, cx);
        }

        cx.notify();
    }

    fn open_document_path(
        &mut self,
        relative_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let Ok(doc_id) = workspace.open_document(relative_path) else {
            return;
        };
        if !self.open_tabs.contains(&doc_id) {
            self.open_tabs.push(doc_id.clone());
        }
        self.activate_document(doc_id, window, cx);
    }

    fn activate_document(
        &mut self,
        doc_id: DocumentId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let Some(buffer) = workspace.buffer(&doc_id) else {
            return;
        };
        let text = buffer.text();
        let format = buffer.format().clone();
        self.active_doc = Some(doc_id);
        self.status_error = None;

        self.syncing_editor = true;
        self.editor.update(cx, |state, cx| {
            let lang = editor_language_for(&format);
            state.set_value(text, window, cx);
            if !lang.is_empty() {
                state.set_highlighter(lang, cx);
            }
        });
        self.syncing_editor = false;

        self.refresh_preview_for_active();
        cx.notify();
    }

    fn close_tab(&mut self, doc_id: &DocumentId, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tabs.retain(|id| id != doc_id);
        if self.active_doc.as_ref() == Some(doc_id) {
            let next = self.open_tabs.last().cloned();
            if let Some(next_id) = next {
                self.activate_document(next_id, window, cx);
            } else {
                self.active_doc = None;
                self.preview = PreviewContent::Empty;
                self.diagnostics.clear();
                self.syncing_editor = true;
                self.editor.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                });
                self.syncing_editor = false;
            }
        }
        cx.notify();
    }

    fn save_active_document(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(workspace), Some(doc_id)) = (&mut self.workspace, &self.active_doc) else {
            return;
        };
        match workspace.save_document(doc_id) {
            Ok(()) => self.status_error = None,
            Err(err) => {
                self.status_error = Some(
                    self.t(&LocalizedMessage::new(keys::EDITOR_SAVE_FAILED)
                        .with_arg("reason", err.to_string()))
                        .to_string(),
                );
            }
        }
        cx.notify();
    }

    fn active_is_dirty(&self) -> bool {
        self.workspace
            .as_ref()
            .zip(self.active_doc.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .is_some_and(folio_workspace::DocumentBuffer::is_dirty)
    }

    fn active_format_label(&self) -> Option<String> {
        self.workspace
            .as_ref()
            .zip(self.active_doc.as_ref())
            .and_then(|(ws, id)| ws.buffer(id))
            .map(|buf| buf.format().as_str().to_owned())
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let app_name = self.t(&LocalizedMessage::new(keys::APP_NAME));
        let workspace_name: Option<SharedString> = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.root().file_name())
            .map(|name| name.to_string_lossy().into_owned().into());
        let sidebar_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_SIDEBAR));
        let preview_tooltip = self.t(&LocalizedMessage::new(keys::PREVIEW_ACTION_TOGGLE));
        let theme_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_TOGGLE_THEME));
        let open_tooltip = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));
        let theme_icon = if cx.theme().mode.is_dark() {
            IconName::Sun
        } else {
            IconName::Moon
        };

        TitleBar::new().child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .px_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("shell-toggle-sidebar")
                                .ghost()
                                .xsmall()
                                .icon(IconName::PanelLeft)
                                .tooltip(sidebar_tooltip)
                                .on_click(cx.listener(Self::toggle_sidebar)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(app_name),
                        )
                        .children(workspace_name.map(|name| {
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(name)
                        })),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("shell-open-commands")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::Search)
                                .tooltip(self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_OPEN)))
                                .on_click(cx.listener(Self::open_palette)),
                        )
                        .child(
                            Button::new("shell-title-open-folder")
                                .ghost()
                                .xsmall()
                                .icon(IconName::FolderOpen)
                                .tooltip(open_tooltip)
                                .on_click(cx.listener(Self::prompt_open_folder)),
                        )
                        .child(
                            Button::new("shell-toggle-preview")
                                .ghost()
                                .xsmall()
                                .icon(LucideIcon::PanelRight)
                                .tooltip(preview_tooltip)
                                .on_click(cx.listener(Self::toggle_preview)),
                        )
                        .child(
                            Button::new("shell-toggle-locale")
                                .ghost()
                                .xsmall()
                                .label(self.locale.short_code())
                                .tooltip(
                                    self.t(&LocalizedMessage::new(
                                        keys::SHELL_ACTION_SWITCH_LOCALE,
                                    )),
                                )
                                .on_click(cx.listener(Self::toggle_locale)),
                        )
                        .child(
                            Button::new("shell-toggle-theme")
                                .ghost()
                                .xsmall()
                                .icon(theme_icon)
                                .tooltip(theme_tooltip)
                                .on_click(cx.listener(Self::toggle_theme)),
                        ),
                ),
        )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_TITLE));
        let content = match &self.workspace {
            None => div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(self.t(&LocalizedMessage::new(keys::SHELL_EXPLORER_EMPTY)))
                .into_any_element(),
            Some(workspace) => {
                let entries: Vec<_> = workspace
                    .entries()
                    .map(|entry| {
                        let id = entry.id().clone();
                        let rel = entry.relative_path().to_path_buf();
                        let label: SharedString = id.as_str().to_owned().into();
                        let is_active = self.active_doc.as_ref() == Some(&id);
                        (id, rel, label, is_active)
                    })
                    .collect();

                if entries.is_empty() {
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.t(&LocalizedMessage::new(keys::EXPLORER_NO_DOCUMENTS)))
                        .into_any_element()
                } else {
                    let mut list = div().v_flex().gap_1().w_full();
                    for (id, rel, label, is_active) in entries {
                        let background_color = if is_active {
                            cx.theme().secondary
                        } else {
                            cx.theme().sidebar
                        };
                        let text_color = if is_active {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        };
                        let element_id = ElementId::Name(format!("explorer-file:{id}").into());
                        list = list.child(
                            div()
                                .id(element_id)
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .bg(background_color)
                                .text_sm()
                                .text_color(text_color)
                                .cursor_pointer()
                                .hover(|style| style.bg(cx.theme().secondary))
                                .child(Icon::new(LucideIcon::FileText).xsmall())
                                .child(div().truncate().child(label))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_document_path(&rel, window, cx);
                                })),
                        );
                    }
                    list.into_any_element()
                }
            }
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
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
    }

    fn render_empty_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_TITLE));
        let description = self.t(&LocalizedMessage::new(keys::SHELL_EMPTY_DESCRIPTION));
        let open_label = self.t(&LocalizedMessage::new(keys::SHELL_ACTION_OPEN_FOLDER));

        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .px_8()
            .child(
                div()
                    .v_flex()
                    .items_center()
                    .max_w(px(440.0))
                    .gap_4()
                    .child(
                        Icon::new(IconName::FolderOpen)
                            .large()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_center()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(description),
                            ),
                    )
                    .child(
                        Button::new("shell-open-folder")
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label(open_label)
                            .on_click(cx.listener(Self::prompt_open_folder)),
                    ),
            )
    }

    fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tab_bar = TabBar::new("editor-tabs");
        for doc_id in &self.open_tabs {
            let label = Path::new(doc_id.as_str()).file_name().map_or_else(
                || doc_id.as_str().to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let is_dirty = self
                .workspace
                .as_ref()
                .and_then(|ws| ws.buffer(doc_id))
                .is_some_and(folio_workspace::DocumentBuffer::is_dirty);
            let display: SharedString = if is_dirty {
                format!("{label} •").into()
            } else {
                label.into()
            };
            let is_active = self.active_doc.as_ref() == Some(doc_id);
            let select_id = doc_id.clone();
            let close_id = doc_id.clone();
            let tab_elem_id = ElementId::Name(format!("tab-close:{doc_id}").into());

            tab_bar = tab_bar.child(
                Tab::new()
                    .label(display)
                    .selected(is_active)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate_document(select_id.clone(), window, cx);
                    }))
                    .suffix(
                        Button::new(tab_elem_id)
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_tab(&close_id, window, cx);
                            })),
                    ),
            );
        }

        let save_label = self.t(&LocalizedMessage::new(keys::EDITOR_ACTION_SAVE));
        let is_dirty = self.active_is_dirty();

        div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(cx.theme().border)
            .pr_2()
            .child(div().flex_1().min_w_0().child(tab_bar))
            .child(
                Button::new("editor-save-button")
                    .ghost()
                    .xsmall()
                    .disabled(!is_dirty)
                    .label(save_label)
                    .on_click(cx.listener(Self::save_active_document)),
            )
    }

    fn render_editor_area(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.workspace.is_none() {
            return self.render_empty_canvas(cx).into_any_element();
        }

        if self.active_doc.is_none() {
            let title = self.t(&LocalizedMessage::new(keys::EDITOR_NO_FILE_OPEN));
            let hint = self.t(&LocalizedMessage::new(keys::EDITOR_SELECT_FILE_HINT));
            return div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_2()
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                )
                .into_any_element();
        }

        let editor_pane = div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .child(self.render_tab_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(Editor::new(&self.editor).bordered(false)),
            );

        if self.preview_open {
            let preview_pane = render_preview_pane(
                &self.preview,
                self.t(&LocalizedMessage::new(keys::PREVIEW_TITLE)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_COMPILING)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_EMPTY)),
                self.t(&LocalizedMessage::new(keys::PREVIEW_UNSUPPORTED)),
                cx,
            );
            h_resizable("editor-preview-split")
                .child(resizable_panel().child(editor_pane))
                .child(
                    resizable_panel()
                        .size_range(px(260.0)..px(960.0))
                        .child(preview_pane),
                )
                .into_any_element()
        } else {
            editor_pane.into_any_element()
        }
    }

    fn render_command_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.palette_query.trim().to_lowercase();
        let empty_label = self.t(&LocalizedMessage::new(keys::COMMAND_PALETTE_EMPTY));

        let matches: Vec<(PaletteCommand, SharedString)> = PaletteCommand::ALL
            .iter()
            .copied()
            .map(|cmd| (cmd, self.t(&LocalizedMessage::new(cmd.label_key()))))
            .filter(|(_, label)| query.is_empty() || label.to_lowercase().contains(&query))
            .collect();

        let mut list = div().v_flex().gap_1().w_full().py_1();
        if matches.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(empty_label),
            );
        } else {
            for (cmd, label) in matches {
                list = list.child(
                    div()
                        .id(ElementId::Name(cmd.id().into()))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .px_3()
                        .py_2()
                        .rounded(cx.theme().radius)
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().secondary))
                        .child(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_command(cmd, window, cx);
                        })),
                );
            }
        }

        div()
            .id("command-palette-backdrop")
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .v_flex()
            .items_center()
            .pt(px(88.0))
            .px_4()
            .bg(cx.theme().background.opacity(0.6))
            .on_key_down(cx.listener(Self::on_palette_key_down))
            .on_click(cx.listener(Self::close_palette))
            .child(
                div()
                    .id("command-palette-surface")
                    .w_full()
                    .max_w(px(520.0))
                    .v_flex()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .overflow_hidden()
                    .p_2()
                    .gap_2()
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.palette_input))
                    .child(list),
            )
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let branch: SharedString = self.git_branch.as_deref().map_or_else(
            || self.t(&LocalizedMessage::new(keys::SHELL_STATUS_NO_BRANCH)),
            |name| SharedString::from(name.to_owned()),
        );
        let state_label = if let Some(err) = &self.status_error {
            SharedString::from(err.clone())
        } else if self.active_doc.is_some() {
            let key = if self.active_is_dirty() {
                keys::EDITOR_UNSAVED
            } else {
                keys::EDITOR_SAVED
            };
            self.t(&LocalizedMessage::new(key))
        } else {
            self.t(&LocalizedMessage::new(keys::SHELL_STATUS_READY))
        };
        let format_label: Option<SharedString> = self.active_format_label().map(Into::into);
        let count = i64::try_from(self.diagnostics.len()).unwrap_or(i64::MAX);
        let diagnostics = self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_SUMMARY)
            .with_arg("count", count)
            .with_plural_count(count));
        let diagnostics_tooltip = self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_ACTION_TOGGLE));

        div()
            .w_full()
            .h(px(26.0))
            .h_flex()
            .items_center()
            .justify_between()
            .px_3()
            .bg(cx.theme().sidebar)
            .border_t_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(LucideIcon::GitBranch).xsmall())
                            .child(branch),
                    )
                    .child(state_label),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .children(format_label)
                    .child(
                        Button::new("status-toggle-diagnostics")
                            .ghost()
                            .xsmall()
                            .label(diagnostics)
                            .tooltip(diagnostics_tooltip)
                            .on_click(cx.listener(Self::toggle_diagnostics)),
                    ),
            )
    }
}

impl Render for FolioShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = if self.sidebar_open {
            h_resizable("shell-workspace-split")
                .child(
                    resizable_panel()
                        .size(px(240.0))
                        .size_range(px(180.0)..px(420.0))
                        .child(self.render_sidebar(cx)),
                )
                .child(resizable_panel().child(self.render_editor_area(cx)))
                .into_any_element()
        } else {
            self.render_editor_area(cx).into_any_element()
        };

        let title_bar = self.render_title_bar(cx).into_any_element();
        let status_bar = self.render_status_bar(cx).into_any_element();
        let palette = self
            .palette_open
            .then(|| self.render_command_palette(cx).into_any_element());
        let diagnostics_panel = self.diagnostics_open.then(|| {
            let source_text = self
                .workspace
                .as_ref()
                .zip(self.active_doc.as_ref())
                .and_then(|(ws, id)| ws.buffer(id))
                .map(folio_workspace::DocumentBuffer::text)
                .unwrap_or_default();
            let rows = self
                .diagnostics
                .iter()
                .map(|diag| {
                    DiagnosticRow::from_diagnostic(diag, &source_text, self.t(diag.message()))
                })
                .collect();
            render_diagnostics_panel(
                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_TITLE)),
                self.t(&LocalizedMessage::new(keys::DIAGNOSTICS_EMPTY)),
                rows,
                cx.listener(Self::toggle_diagnostics),
                cx,
            )
            .into_any_element()
        });

        div()
            .size_full()
            .relative()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(title_bar)
            .child(div().flex_1().min_h_0().overflow_hidden().child(workspace))
            .children(diagnostics_panel)
            .child(status_bar)
            .children(palette)
    }
}

fn editor_language_for(format: &DocumentFormat) -> &'static str {
    if format == &DocumentFormat::MARKDOWN {
        "markdown"
    } else if format == &DocumentFormat::TYPST {
        "typst"
    } else {
        ""
    }
}
