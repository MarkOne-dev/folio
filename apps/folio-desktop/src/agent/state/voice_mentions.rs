//! Presentation/application state for the Agent bounded context.

use crate::agent::panel::{
    AgentChatEntry, MentionItemKind, filtered_mention_items,
    filtered_slash_commands,
};
use crate::shell::FolioShell;
use folio_agent::infrastructure::threads::now_epoch_secs;
use gpui_kit::gpui::{Context, Keystroke, Window};
use std::path::{Path, PathBuf};

impl FolioShell {
    pub(crate) fn toggle_agent_voice_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            let wav_path = recorder.stop_and_save();
            self.agent_panel.voice_recording = false;
            self.agent_panel.voice_started_epoch = None;
            self.agent_panel.voice_levels = [0.15; 7];
            if wav_path.is_file() && !self.agent_panel.attached_files.contains(&wav_path) {
                self.agent_panel.attached_files.push(wav_path);
            }
            cx.notify();
            return;
        }

        let devices = crate::agent::audio::list_input_devices();
        if self.agent_panel.selected_voice_device.is_none()
            && let Some(usb_mic) = devices.iter().find(|d| {
                let l = d.to_ascii_lowercase();
                l.contains("fifine")
                    || l.contains("omkara")
                    || l.contains("yeti")
                    || l.contains("rode")
            })
        {
            self.agent_panel.selected_voice_device = Some(usb_mic.clone());
        }
        self.agent_panel.voice_input_devices = devices;

        let wav_path = std::env::temp_dir().join(format!("folio-voice-{}.wav", now_epoch_secs()));
        match crate::agent::audio::VoiceRecorderHandle::start(
            wav_path,
            self.agent_panel.selected_voice_device.as_deref(),
        ) {
            Ok(recorder) => {
                self.voice_recorder = Some(recorder);
                self.agent_panel.voice_recording = true;
                self.agent_panel.voice_started_epoch = Some(now_epoch_secs());
                self.agent_panel.voice_levels = [0.12; 7];
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(33))
                            .await;
                        let keep_going = this
                            .update(cx, |shell, cx| {
                                let Some(ref rec) = shell.voice_recorder else {
                                    return false;
                                };
                                if !shell.agent_panel.voice_recording {
                                    return false;
                                }
                                let rms = (rec.rms_level() * 5.5).clamp(0.06, 1.0);
                                let prev = shell.agent_panel.voice_levels;
                                for i in 0..6 {
                                    shell.agent_panel.voice_levels[i] =
                                        prev[i] * 0.45 + prev[i + 1] * 0.55;
                                }
                                shell.agent_panel.voice_levels[6] = prev[6] * 0.35 + rms * 0.65;
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.agent_panel
                    .current_thread_mut()
                    .entries
                    .push(AgentChatEntry::Error(format!(
                        "Voice recording unavailable: {err}"
                    )));
            }
        }
        cx.notify();
    }

    pub(crate) fn cycle_agent_voice_device(&mut self, cx: &mut Context<Self>) {
        let devices = crate::agent::audio::list_input_devices();
        if devices.is_empty() {
            return;
        }
        let next = match self.agent_panel.selected_voice_device.as_deref() {
            Some(cur) => {
                let idx = devices.iter().position(|d| d == cur).unwrap_or(0);
                devices[(idx + 1) % devices.len()].clone()
            }
            None => devices[0].clone(),
        };
        self.agent_panel.selected_voice_device = Some(next);
        self.agent_panel.voice_input_devices = devices;
        if let Some(old) = self.voice_recorder.take() {
            old.discard();
            self.agent_panel.voice_recording = false;
            self.toggle_agent_voice_recording(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn discard_agent_voice_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            recorder.discard();
        }
        self.agent_panel.voice_recording = false;
        self.agent_panel.voice_started_epoch = None;
        self.agent_panel.voice_levels = [0.15; 7];
        cx.notify();
    }

    pub(crate) fn toggle_agent_voice_playback(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let was_same = self.agent_panel.playing_audio_path.as_ref() == Some(&path);
        if let Some(player) = self.voice_player.take() {
            player.stop();
        }
        self.agent_panel.playing_audio_path = None;
        if was_same {
            cx.notify();
            return;
        }

        if let Ok(player) = crate::agent::audio::VoicePlayerHandle::play(&path) {
            self.voice_player = Some(player);
            self.agent_panel.playing_audio_path = Some(path);
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(90))
                        .await;
                    let keep_going = this
                        .update(cx, |shell, cx| {
                            if let Some(ref player) = shell.voice_player
                                && !player.is_finished()
                            {
                                shell.agent_panel.voice_anim_tick =
                                    shell.agent_panel.voice_anim_tick.wrapping_add(1);
                                cx.notify();
                                return true;
                            }
                            shell.voice_player = None;
                            shell.agent_panel.playing_audio_path = None;
                            cx.notify();
                            false
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn agent_workspace_files(&self) -> Vec<PathBuf> {
        self.workspace
            .as_ref()
            .map(|ws| {
                ws.entries()
                    .map(|e| e.relative_path().to_path_buf())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn clear_at_mention_suffix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.agent_prompt_input.read(cx).value().to_string();
        if let Some(at_pos) = current.rfind('@') {
            let trimmed = current[..at_pos].to_owned();
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(&trimmed, window, cx);
            });
        }
    }

    pub(crate) fn move_popover_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let step = |cur: usize, len: usize| -> usize {
            let cur = cur.min(len - 1);
            if delta >= 0 {
                (cur + delta.unsigned_abs()) % len
            } else {
                (cur + len - (delta.unsigned_abs() % len)) % len
            }
        };
        if let Some(query) = self.agent_panel.mention_query.as_deref() {
            let files = self.agent_workspace_files();
            let len = filtered_mention_items(query, &files, &self.agent_panel.skills).len();
            if len > 0 {
                self.agent_panel.mention_selected_idx =
                    step(self.agent_panel.mention_selected_idx, len);
                cx.notify();
            }
        } else if let Some(query) = self.agent_panel.slash_query.as_deref() {
            let acp_cmds = self
                .agent_panel
                .current_thread()
                .map_or(&[][..], |t| t.acp_commands.as_slice());
            let len = filtered_slash_commands(query, acp_cmds).len();
            if len > 0 {
                self.agent_panel.slash_selected_idx =
                    step(self.agent_panel.slash_selected_idx, len);
                cx.notify();
            }
        }
    }

    pub(crate) fn confirm_mention_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(query) = self.agent_panel.mention_query.clone() else {
            return false;
        };
        let files = self.agent_workspace_files();
        let items = filtered_mention_items(&query, &files, &self.agent_panel.skills);
        let Some(item) = items
            .get(
                self.agent_panel
                    .mention_selected_idx
                    .min(items.len().saturating_sub(1)),
            )
            .cloned()
        else {
            return false;
        };

        match item.kind {
            MentionItemKind::Diagnostics => {
                self.agent_panel.attach_diagnostics = !self.agent_panel.attach_diagnostics;
            }
            MentionItemKind::Selection => {
                self.agent_panel.attach_selection = !self.agent_panel.attach_selection;
            }
            MentionItemKind::Git => {
                self.agent_panel.attach_git = !self.agent_panel.attach_git;
            }
            MentionItemKind::Skill(name) => {
                self.agent_panel.active_skill =
                    if self.agent_panel.active_skill.as_deref() == Some(name.as_str()) {
                        None
                    } else {
                        Some(name)
                    };
            }
            MentionItemKind::File(path) => {
                if !self.agent_panel.attached_files.contains(&path) {
                    self.agent_panel.attached_files.push(path);
                }
            }
        }
        self.agent_panel.mention_query = None;
        self.agent_panel.mention_selected_idx = 0;
        self.clear_at_mention_suffix(window, cx);
        cx.notify();
        true
    }

    pub(crate) fn confirm_slash_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(query) = self.agent_panel.slash_query.clone() else {
            return false;
        };
        let cmd_name = {
            let acp_cmds = self
                .agent_panel
                .current_thread()
                .map_or(&[][..], |t| t.acp_commands.as_slice());
            let items = filtered_slash_commands(&query, acp_cmds);
            let Some((name, _, _)) = items.get(
                self.agent_panel
                    .slash_selected_idx
                    .min(items.len().saturating_sub(1)),
            ) else {
                return false;
            };
            (*name).to_owned()
        };

        self.agent_panel.slash_query = None;
        self.agent_panel.slash_selected_idx = 0;
        if self.try_handle_local_slash_command(&cmd_name, window, cx) {
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
        } else {
            self.agent_prompt_input.update(cx, |state, cx| {
                state.set_value(format!("/{cmd_name} "), window, cx);
            });
        }
        cx.notify();
        true
    }

    pub(crate) fn try_paste_clipboard_attachments(
        &mut self,
        keystroke: &Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_paste = keystroke.key.eq_ignore_ascii_case("v")
            && (keystroke.modifiers.control || keystroke.modifiers.platform)
            && !keystroke.modifiers.alt;
        if !is_paste {
            return false;
        }
        let mut attached_any = false;
        if let Some(item) = cx.read_from_clipboard() {
            for (idx, entry) in item.entries().iter().enumerate() {
                match entry {
                    gpui_kit::ClipboardEntry::Image(img) => {
                        let ext = match img.format() {
                            gpui_kit::ImageFormat::Jpeg => "jpg",
                            gpui_kit::ImageFormat::Webp => "webp",
                            gpui_kit::ImageFormat::Gif => "gif",
                            _ => "png",
                        };
                        let path = std::env::temp_dir()
                            .join(format!("folio-paste-{}-{idx}.{ext}", now_epoch_secs()));
                        if std::fs::write(&path, img.bytes()).is_ok() {
                            self.agent_panel.attached_files.push(path);
                            attached_any = true;
                        }
                    }
                    gpui_kit::ClipboardEntry::ExternalPaths(ext_paths) => {
                        for p in ext_paths.paths() {
                            if p.is_file() && !self.agent_panel.attached_files.contains(p) {
                                self.agent_panel.attached_files.push(p.clone());
                                attached_any = true;
                            }
                        }
                    }
                    gpui_kit::ClipboardEntry::String(_) => {}
                }
            }
        }
        if !attached_any {
            for path in read_platform_clipboard_attachments() {
                if !self.agent_panel.attached_files.contains(&path) {
                    self.agent_panel.attached_files.push(path);
                    attached_any = true;
                }
            }
        }
        if attached_any {
            cx.notify();
        }
        attached_any
    }

}

pub(crate) fn extract_at_mention_query(input: &str) -> Option<String> {
    let pos = input.rfind('@')?;
    let before_ok = pos == 0 || input.as_bytes()[pos - 1].is_ascii_whitespace();
    if !before_ok {
        return None;
    }
    let query = &input[pos + 1..];
    if query.contains(char::is_whitespace) {
        return None;
    }
    Some(query.to_owned())
}

pub(crate) fn extract_slash_query(input: &str) -> Option<String> {
    let trimmed = input.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    if rest.contains(char::is_whitespace) {
        return None;
    }
    Some(rest.to_owned())
}

pub(crate) fn build_simple_unified_diff(rel: &Path, before: &str, after: &str) -> String {
    use std::fmt::Write as _;

    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    let path_str = rel.to_string_lossy();
    let mut patch = format!(
        "diff --git a/{path_str} b/{path_str}\n--- a/{path_str}\n+++ b/{path_str}\n@@ -1,{} +1,{} @@\n",
        before_lines.len().max(1),
        after_lines.len().max(1)
    );
    for line in before_lines {
        let _ = writeln!(patch, "-{line}");
    }
    for line in after_lines {
        let _ = writeln!(patch, "+{line}");
    }
    patch
}

#[cfg(target_os = "linux")]
pub(crate) fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let types_out = std::process::Command::new("wl-paste")
        .arg("--list-types")
        .output();
    if let Ok(list) = types_out
        && list.status.success()
    {
        let types = String::from_utf8_lossy(&list.stdout);
        for (mime, ext) in [
            ("image/png", "png"),
            ("image/jpeg", "jpg"),
            ("image/webp", "webp"),
            ("image/gif", "gif"),
        ] {
            if types.lines().any(|l| l.trim() == mime)
                && let Ok(img) = std::process::Command::new("wl-paste")
                    .args(["--no-newline", "--type", mime])
                    .output()
                && img.status.success()
                && !img.stdout.is_empty()
            {
                let path =
                    std::env::temp_dir().join(format!("folio-paste-{}.{ext}", now_epoch_secs()));
                if std::fs::write(&path, &img.stdout).is_ok() {
                    out.push(path);
                    return out;
                }
            }
        }
        if types.lines().any(|l| l.trim() == "text/uri-list")
            && let Ok(uris) = std::process::Command::new("wl-paste")
                .args(["--no-newline", "--type", "text/uri-list"])
                .output()
            && uris.status.success()
        {
            for line in String::from_utf8_lossy(&uris.stdout).lines() {
                let trimmed = line.trim();
                if let Some(raw_path) = trimmed.strip_prefix("file://") {
                    let path = PathBuf::from(raw_path);
                    if path.is_file() {
                        out.push(path);
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    // X11 fallback via xclip if Wayland wl-paste wasn't available.
    for (mime, ext) in [("image/png", "png"), ("image/jpeg", "jpg")] {
        if let Ok(img) = std::process::Command::new("xclip")
            .args(["-selection", "clipboard", "-t", mime, "-o"])
            .output()
            && img.status.success()
            && !img.stdout.is_empty()
        {
            let path = std::env::temp_dir().join(format!("folio-paste-{}.{ext}", now_epoch_secs()));
            if std::fs::write(&path, &img.stdout).is_ok() {
                out.push(path);
                return out;
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
pub(crate) fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut out = Vec::new();
    let img_path = std::env::temp_dir().join(format!("folio-paste-{}.png", now_epoch_secs()));
    let escaped_img = img_path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         if ([System.Windows.Forms.Clipboard]::ContainsImage()) {{ \
           $img = [System.Windows.Forms.Clipboard]::GetImage(); \
           $img.Save('{escaped_img}', [System.Drawing.Imaging.ImageFormat]::Png); \
           Write-Output 'IMAGE'; \
         }} elseif ([System.Windows.Forms.Clipboard]::ContainsFileDropList()) {{ \
           foreach ($f in [System.Windows.Forms.Clipboard]::GetFileDropList()) {{ Write-Output $f }} \
         }}"
    );
    if let Ok(output) = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if line == "IMAGE" && img_path.is_file() {
                out.push(img_path.clone());
                return out;
            }
            let p = PathBuf::from(line);
            if p.is_file() {
                out.push(p);
            }
        }
    }
    out
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub(crate) fn read_platform_clipboard_attachments() -> Vec<PathBuf> {
    // macOS populates GPUI's native ClipboardEntry::Image / ExternalPaths directly.
    Vec::new()
}
