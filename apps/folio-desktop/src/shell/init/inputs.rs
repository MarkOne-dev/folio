//! Cohesive input-entity, subscription, and global-keystroke setup for [`FolioShell`].

use std::path::PathBuf;

use folio_settings::config::FolioConfig;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::tree::{TreeEvent, TreeState};
use gpui_kit::{AppContext as _, Context, Entity, Focusable as _, KeystrokeEvent, Subscription, Window};

use crate::agent::state::{extract_at_mention_query, extract_slash_query};
use crate::authoring::pdf_studio::PdfColorTarget;
use crate::shell::FolioShell;

pub(super) struct ShellUiInputs {
    pub palette_input: Entity<InputState>,
    pub palette_sub: Subscription,
    pub branch_input: Entity<InputState>,
    pub branch_sub: Subscription,
    pub search_input: Entity<InputState>,
    pub search_sub: Subscription,
    pub explorer_input: Entity<InputState>,
    pub explorer_input_sub: Subscription,
    pub explorer_tree: Entity<TreeState>,
    pub explorer_tree_sub: Subscription,
    pub commit_input: Entity<InputState>,
    pub new_project_name_input: Entity<InputState>,
    pub font_filter_input: Entity<InputState>,
    pub font_filter_sub: Subscription,
    pub pdf_color_hex_input: Entity<InputState>,
    pub pdf_color_hex_sub: Subscription,
    pub preview_zoom_input: Entity<InputState>,
    pub preview_zoom_sub: Subscription,
    pub keystroke_sub: Subscription,
}

pub(super) struct AgentUiInputs {
    pub agent_prompt_input: Entity<TextareaState>,
    pub agent_prompt_sub: Subscription,
    pub gemini_key_input: Entity<InputState>,
    pub gemini_key_sub: Subscription,
    pub openai_key_input: Entity<InputState>,
    pub openai_key_sub: Subscription,
    pub anthropic_key_input: Entity<InputState>,
    pub anthropic_key_sub: Subscription,
    pub openrouter_key_input: Entity<InputState>,
    pub openrouter_key_sub: Subscription,
    pub acp_registry_filter_input: Entity<InputState>,
    pub acp_filter_sub: Subscription,
    pub skills_sh_query_input: Entity<InputState>,
    pub skills_sh_filter_sub: Subscription,
    pub acp_mcp_name_input: Entity<InputState>,
    pub acp_mcp_target_input: Entity<InputState>,
    pub custom_cli_name_input: Entity<InputState>,
    pub custom_cli_cmd_input: Entity<InputState>,
}

/// Creates an `InputState` with `placeholder` and binds `InputEvent::Change` to `setter`.
pub(super) fn bind_filter_input(
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
    setter: impl Fn(&mut FolioShell, String) + 'static,
) -> (Entity<InputState>, Subscription) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let sub = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            setter(this, input.read(cx).value().to_string());
            cx.notify();
        }
    });
    (input, sub)
}

fn bind_secret_key_input(
    placeholder: &'static str,
    initial_value: Option<&str>,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
    setter: impl Fn(&mut FolioShell, Option<String>) + 'static,
) -> (Entity<InputState>, Subscription) {
    let default_val = initial_value.unwrap_or_default().to_owned();
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .masked(true)
            .default_value(default_val)
    });
    let sub = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let val = input.read(cx).value().trim().to_owned();
            setter(this, (!val.is_empty()).then_some(val));
            this.persist_config();
        }
    });
    (input, sub)
}

pub(super) fn init_shell_ui_inputs(
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> ShellUiInputs {
    let (palette_input, palette_sub) = bind_filter_input("", window, cx, |this, val| {
        this.palette_query = val;
    });
    let (branch_input, branch_sub) = bind_filter_input("", window, cx, |this, val| {
        this.branch_query = val;
    });
    let (font_filter_input, font_filter_sub) = bind_filter_input("", window, cx, |this, val| {
        this.font_filter_query = val;
    });

    let search_input = cx.new(|cx| InputState::new(window, cx));
    let search_sub =
        cx.subscribe_in(&search_input, window, |this, input, event: &InputEvent, win, cx| {
            match event {
                InputEvent::Change => {
                    this.search_query = input.read(cx).value().to_string();
                    this.run_project_search();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    if let Some(first) = this.search_results.first().cloned() {
                        this.open_document_path(&first.relative_path, win, cx);
                    }
                }
                _ => {}
            }
        });

    let explorer_input = cx.new(|cx| InputState::new(window, cx));
    let explorer_input_sub =
        cx.subscribe_in(&explorer_input, window, |this, _, event: &InputEvent, win, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.confirm_explorer_prompt(win, cx);
            }
        });

    let explorer_tree = cx.new(|cx| TreeState::new(cx));
    let explorer_tree_sub = cx.subscribe(&explorer_tree, |this, _, ev: &TreeEvent, cx| {
        match ev {
            TreeEvent::Expanded(id) => {
                if let Some(rel) = id.as_ref().strip_prefix("dir:") {
                    this.expanded_dirs.insert(PathBuf::from(rel));
                }
            }
            TreeEvent::Collapsed(id) => {
                if let Some(rel) = id.as_ref().strip_prefix("dir:") {
                    this.expanded_dirs.remove(std::path::Path::new(rel));
                }
            }
        }
        cx.notify();
    });

    let (pdf_color_hex_input, pdf_color_hex_sub) = init_pdf_color_input(window, cx);
    let (preview_zoom_input, preview_zoom_sub) = init_preview_zoom_input(window, cx);
    let keystroke_sub = cx.observe_keystrokes(handle_shell_keystroke);

    ShellUiInputs {
        palette_input,
        palette_sub,
        branch_input,
        branch_sub,
        search_input,
        search_sub,
        explorer_input,
        explorer_input_sub,
        explorer_tree,
        explorer_tree_sub,
        commit_input: cx.new(|cx| InputState::new(window, cx)),
        new_project_name_input: cx.new(|cx| InputState::new(window, cx)),
        font_filter_input,
        font_filter_sub,
        pdf_color_hex_input,
        pdf_color_hex_sub,
        preview_zoom_input,
        preview_zoom_sub,
        keystroke_sub,
    }
}

pub(super) fn init_agent_ui_inputs(
    config: &FolioConfig,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> AgentUiInputs {
    let agent_prompt_input = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(1, 7)
            .submit_on_enter(true)
            .placeholder("Ask anything, @ to mention, / for actions (Shift+Enter for newline)")
    });
    let agent_prompt_sub = cx.subscribe_in(
        &agent_prompt_input,
        window,
        |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { shift, .. } if !shift => {
                if this.agent_panel.mention_query.is_some()
                    && this.confirm_mention_selection(window, cx)
                {
                    return;
                }
                if this.agent_panel.slash_query.is_some()
                    && this.confirm_slash_selection(window, cx)
                {
                    return;
                }
                this.send_agent_prompt(window, cx);
            }
            InputEvent::Change => {
                let val = input.read(cx).value().to_string();
                this.agent_panel.mention_query = extract_at_mention_query(&val);
                this.agent_panel.mention_selected_idx = 0;
                this.agent_panel.slash_query = extract_slash_query(&val);
                this.agent_panel.slash_selected_idx = 0;
                cx.notify();
            }
            _ => {}
        },
    );

    let (gemini_key_input, gemini_key_sub) = bind_secret_key_input(
        "GEMINI_API_KEY",
        config.agent.gemini_api_key.as_deref(),
        window,
        cx,
        |this, val| this.config.agent.gemini_api_key = val,
    );
    let (openai_key_input, openai_key_sub) = bind_secret_key_input(
        "OPENAI_API_KEY",
        config.agent.openai_api_key.as_deref(),
        window,
        cx,
        |this, val| this.config.agent.openai_api_key = val,
    );
    let (anthropic_key_input, anthropic_key_sub) = bind_secret_key_input(
        "ANTHROPIC_API_KEY",
        config.agent.anthropic_api_key.as_deref(),
        window,
        cx,
        |this, val| this.config.agent.anthropic_api_key = val,
    );
    let (openrouter_key_input, openrouter_key_sub) = bind_secret_key_input(
        "OPENROUTER_API_KEY",
        config.agent.openrouter_api_key.as_deref(),
        window,
        cx,
        |this, val| this.config.agent.openrouter_api_key = val,
    );

    let (acp_registry_filter_input, acp_filter_sub) =
        bind_filter_input("Search ACP agents…", window, cx, |this, val| {
            this.acp_registry_filter = val;
        });
    let (skills_sh_query_input, skills_sh_filter_sub) =
        bind_filter_input("Filter skills or search skills.sh…", window, cx, |this, val| {
            this.skills_sh_filter = val;
        });

    AgentUiInputs {
        agent_prompt_input,
        agent_prompt_sub,
        gemini_key_input,
        gemini_key_sub,
        openai_key_input,
        openai_key_sub,
        anthropic_key_input,
        anthropic_key_sub,
        openrouter_key_input,
        openrouter_key_sub,
        acp_registry_filter_input,
        acp_filter_sub,
        skills_sh_query_input,
        skills_sh_filter_sub,
        acp_mcp_name_input: cx.new(|cx| InputState::new(window, cx).placeholder("Name (e.g. docs)")),
        acp_mcp_target_input: cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://... or command (e.g. npx ...)")
        }),
        custom_cli_name_input: cx
            .new(|cx| InputState::new(window, cx).placeholder("Name (e.g. Goose)")),
        custom_cli_cmd_input: cx
            .new(|cx| InputState::new(window, cx).placeholder("Command (e.g. goose)")),
    }
}

fn init_pdf_color_input(
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> (Entity<InputState>, Subscription) {
    let input = cx.new(|cx| InputState::new(window, cx));
    let sub = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
        if !matches!(event, InputEvent::Change) || this.syncing_color_hex {
            return;
        }
        let raw = input.read(cx).value().trim().to_owned();
        let digits = raw.strip_prefix('#').unwrap_or(&raw);
        if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            let normalized = format!("#{}", digits.to_ascii_uppercase());
            match this.pdf_studio.color_picker_target {
                Some(PdfColorTarget::Accent) => {
                    this.pdf_studio.config.accent_color = normalized;
                    this.recompile_pdf_studio(cx);
                }
                Some(PdfColorTarget::Text) => {
                    this.pdf_studio.config.text_color = normalized;
                    this.recompile_pdf_studio(cx);
                }
                None => {}
            }
        }
    });
    (input, sub)
}

fn init_preview_zoom_input(
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> (Entity<InputState>, Subscription) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value("100"));
    let sub = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| {
        if this.syncing_preview_zoom {
            return;
        }
        match event {
            InputEvent::Change | InputEvent::PressEnter { .. } => {
                let raw = input.read(cx).value();
                let trimmed = raw.trim().trim_end_matches('%').trim();
                if let Ok(val) = trimmed.parse::<u16>()
                    && (matches!(event, InputEvent::PressEnter { .. }) || (25..=250).contains(&val))
                {
                    this.preview_zoom_pct = val.clamp(25, 250);
                    cx.notify();
                }
            }
            InputEvent::Blur => {
                this.syncing_preview_zoom = true;
                let pct = this.preview_zoom_pct.to_string();
                input.update(cx, |state, cx| state.set_value(pct, window, cx));
                this.syncing_preview_zoom = false;
            }
            InputEvent::Focus => {}
        }
    });
    (input, sub)
}

fn handle_shell_keystroke(
    this: &mut FolioShell,
    event: &KeystrokeEvent,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) {
    if event.keystroke.key.eq_ignore_ascii_case("escape") && handle_escape_keystroke(this, window, cx)
    {
        return;
    }

    if event.keystroke.key.eq_ignore_ascii_case("enter")
        && (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
        && this.commit_input.read(cx).focus_handle(cx).is_focused(window)
    {
        this.commit_git_changes(&gpui_kit::gpui::ClickEvent::default(), window, cx);
        return;
    }

    if (this.agent_panel.open || this.workspace.is_none())
        && this
            .agent_prompt_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    {
        if this.agent_panel.mention_query.is_some() || this.agent_panel.slash_query.is_some() {
            let key = event.keystroke.key.as_str();
            if key.eq_ignore_ascii_case("escape") {
                this.agent_panel.mention_query = None;
                this.agent_panel.slash_query = None;
                cx.notify();
                return;
            } else if key.eq_ignore_ascii_case("down") {
                this.move_popover_selection(1, cx);
                return;
            } else if key.eq_ignore_ascii_case("up") {
                this.move_popover_selection(-1, cx);
                return;
            } else if key.eq_ignore_ascii_case("tab") {
                if this.agent_panel.mention_query.is_some() {
                    this.confirm_mention_selection(window, cx);
                } else {
                    this.confirm_slash_selection(window, cx);
                }
                return;
            }
        }
        if this.workspace.is_none()
            && !this.settings_open
            && !this.onboarding_open
            && event.keystroke.key.eq_ignore_ascii_case("enter")
            && !event.keystroke.modifiers.shift
        {
            this.submit_home_prompt(window, cx);
            return;
        }
        this.try_paste_clipboard_attachments(&event.keystroke, cx);
    }
}

fn handle_escape_keystroke(
    this: &mut FolioShell,
    window: &mut Window,
    cx: &mut Context<FolioShell>,
) -> bool {
    if this.home_whats_new_open {
        this.home_whats_new_open = false;
        cx.notify();
        return true;
    }
    if this.home_agent_picker_open
        || this.home_project_picker_open
        || this.home_branch_picker_open
    {
        this.home_agent_picker_open = false;
        this.home_project_picker_open = false;
        this.home_branch_picker_open = false;
        cx.notify();
        return true;
    }
    if this.preview_image_path.is_some() {
        this.preview_image_path = None;
        cx.notify();
        return true;
    }
    if this.workspace_trust_modal_open {
        this.close_workspace_trust_modal(cx);
        return true;
    }
    if this.font_picker_target.is_some() {
        this.font_picker_target = None;
        cx.notify();
        return true;
    }
    if this.explorer_context_menu.is_some() {
        this.explorer_context_menu = None;
        cx.notify();
        return true;
    }
    if this.explorer_prompt.is_some() {
        this.cancel_explorer_prompt(cx);
        return true;
    }
    if this.search_input.read(cx).focus_handle(cx).is_focused(window) {
        if this.search_query.is_empty() {
            this.sidebar_open = false;
        } else {
            this.search_query.clear();
            this.search_results.clear();
            this.search_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
        return true;
    }
    false
}
