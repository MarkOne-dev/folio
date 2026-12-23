//! Workspace-scoped agent tools with pre-edit checkpoints and Typst verification.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use folio_authoring::typst::TypstCliEngine;
use folio_authoring::workspace::Workspace;
use folio_extensions::infrastructure::engine_registry::resolve_active_engine;
use folio_kernel::{DocumentEngine as _, DocumentFormat, DocumentId, DocumentSnapshot, Severity};
use serde_json::{Value, json};

use crate::AgentError;
use crate::application::guardrails::{WritePolicyVerdict, validate_workspace_write};

/// Snapshot of original file contents recorded before an agent turn edits the workspace.
#[derive(Debug, Clone, Default)]
pub struct CheckpointSnapshot {
    entries: Vec<(PathBuf, Option<String>)>,
    seen: HashSet<PathBuf>,
}

impl CheckpointSnapshot {
    /// Returns `true` when at least one file was recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of tracked files in this checkpoint.
    #[must_use]
    pub fn file_count(&self) -> usize {
        self.entries.len()
    }

    /// Returns the original file contents before this turn's edits, if recorded.
    #[must_use]
    pub fn original_content(&self, rel: &Path) -> Option<&str> {
        self.entries
            .iter()
            .find(|(p, _)| p == rel)
            .and_then(|(_, orig)| orig.as_deref())
    }

    fn record_before_edit(&mut self, workspace_root: &Path, rel: &Path) {
        let key = rel.to_path_buf();
        if !self.seen.insert(key.clone()) {
            return;
        }
        let abs = workspace_root.join(&key);
        let original = fs::read_to_string(abs).ok();
        self.entries.push((key, original));
    }
}

/// Restores all files in `snapshot` to their pre-turn state (deleting newly created files).
///
/// # Errors
///
/// Returns [`AgentError::Io`] if restoring or deleting a file fails.
pub fn restore_checkpoint(
    workspace_root: &Path,
    snapshot: &CheckpointSnapshot,
) -> Result<usize, AgentError> {
    let mut restored = 0;
    for (rel, original) in &snapshot.entries {
        let abs = workspace_root.join(rel);
        match original {
            Some(content) => {
                if let Some(parent) = abs.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(abs, content)?;
            }
            None => {
                if abs.exists() {
                    fs::remove_file(abs)?;
                }
            }
        }
        restored += 1;
    }
    Ok(restored)
}

/// Execution permission mode for the native Folio agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AgentMode {
    /// Autonomous mode with full workspace read/write/compile/command tools.
    #[default]
    Write,
    /// Read-only Q&A mode (`list_files`, `read_file`, `search_text`, `compile_typst`).
    Ask,
}

impl AgentMode {
    /// Short display label for the UI mode pill.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Write => "Write",
            Self::Ask => "Ask",
        }
    }
}

/// JSON tool definitions filtered by [`AgentMode`].
#[must_use]
pub fn tool_definitions_for_mode(mode: AgentMode) -> Vec<Value> {
    let all = tool_definitions();
    match mode {
        AgentMode::Write => all,
        AgentMode::Ask => all
            .into_iter()
            .filter(|def| {
                matches!(
                    def.get("name").and_then(Value::as_str),
                    Some("list_files" | "read_file" | "search_text" | "compile_typst")
                )
            })
            .collect(),
    }
}

/// JSON tool definitions shared across LLM providers.
#[must_use]
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_files",
            "description": "List relative file paths inside the workspace.",
            "parameters": {
                "type": "object",
                "properties": {
                    "subdir": { "type": "string", "description": "Optional relative subdirectory." }
                }
            }
        }),
        json!({
            "name": "read_file",
            "description": "Read a UTF-8 text file inside the workspace.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative file path." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "write_file",
            "description": "Create or overwrite a file inside the workspace.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative file path." },
                    "content": { "type": "string", "description": "Full file contents." }
                },
                "required": ["path", "content"]
            }
        }),
        json!({
            "name": "edit_file",
            "description": "Replace an exact text target inside an existing workspace file.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative file path." },
                    "target": { "type": "string", "description": "Exact existing text to replace." },
                    "replacement": { "type": "string", "description": "Replacement text." }
                },
                "required": ["path", "target", "replacement"]
            }
        }),
        json!({
            "name": "search_text",
            "description": "Search case-insensitively for a text query across workspace files.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Text to search for." }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "compile_typst",
            "description": "Compile a Typst file (e.g., main.typ or typst/main.typ) and return page count or diagnostics.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative .typ path." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "run_command",
            "description": "Execute a shell command inside the workspace root (requires user approval).",
            "parameters": {
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "Shell command to run." }
                },
                "required": ["command"]
            }
        }),
    ]
}

/// Executes a single workspace tool call, recording edits into `checkpoint`.
///
/// # Errors
///
/// Returns an error string suitable for feeding back to the LLM as a tool observation.
pub fn execute_tool(
    workspace_root: &Path,
    name: &str,
    args: &Value,
    checkpoint: &mut CheckpointSnapshot,
) -> Result<String, String> {
    match name {
        "list_files" => tool_list_files(workspace_root, args),
        "read_file" => tool_read_file(workspace_root, args),
        "write_file" => tool_write_file(workspace_root, args, checkpoint),
        "edit_file" => tool_edit_file(workspace_root, args, checkpoint),
        "search_text" => tool_search_text(workspace_root, args),
        "compile_typst" => tool_compile_typst(workspace_root, args),
        "run_command" => tool_run_command(workspace_root, args),
        other => Err(format!("unknown tool: {other}")),
    }
}

fn resolve_safe_rel_path(workspace_root: &Path, raw: &str) -> Result<(PathBuf, PathBuf), String> {
    let candidate = Path::new(raw.trim());
    if candidate.as_os_str().is_empty() || candidate.is_absolute() {
        return Err("path must be a non-empty workspace-relative path".to_owned());
    }
    let mut clean = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("path escapes workspace root".to_owned());
            }
        }
    }
    Ok((clean.clone(), workspace_root.join(clean)))
}

fn tool_list_files(workspace_root: &Path, args: &Value) -> Result<String, String> {
    let base_rel = args
        .get("subdir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let start_abs = match base_rel {
        Some(sub) => resolve_safe_rel_path(workspace_root, sub)?.1,
        None => workspace_root.to_path_buf(),
    };
    let mut files = Vec::new();
    collect_files_recursive(workspace_root, &start_abs, &mut files, 300);
    files.sort();
    Ok(files.join("\n"))
}

fn collect_files_recursive(root: &Path, dir: &Path, out: &mut Vec<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(
            name_str.as_ref(),
            ".git" | "target" | "node_modules" | "outputs"
        ) {
            continue;
        }
        if path.is_dir() {
            collect_files_recursive(root, &path, out, limit);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn tool_read_file(workspace_root: &Path, args: &Value) -> Result<String, String> {
    let raw = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `path`".to_owned())?;
    let (_, abs) = resolve_safe_rel_path(workspace_root, raw)?;
    let content = fs::read_to_string(&abs).map_err(|err| format!("cannot read {raw}: {err}"))?;
    let mut out = String::new();
    for (idx, line) in content.lines().take(400).enumerate() {
        let _ = writeln!(out, "{}: {line}", idx + 1);
    }
    if content.lines().count() > 400 {
        out.push_str("\n... (truncated after 400 lines)");
    }
    Ok(out)
}

fn tool_write_file(
    workspace_root: &Path,
    args: &Value,
    checkpoint: &mut CheckpointSnapshot,
) -> Result<String, String> {
    let raw = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `path`".to_owned())?;
    let content = args
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `content`".to_owned())?;
    let (rel, abs) = resolve_safe_rel_path(workspace_root, raw)?;
    let warnings = match validate_workspace_write(workspace_root, &rel, content) {
        WritePolicyVerdict::Allow { warnings } => warnings,
        WritePolicyVerdict::Deny(reason) => return Err(reason),
    };
    checkpoint.record_before_edit(workspace_root, &rel);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("mkdir failed: {err}"))?;
    }
    fs::write(&abs, content).map_err(|err| format!("write failed: {err}"))?;
    let mut msg = format!("Wrote {} ({} bytes)", rel.display(), content.len());
    for w in warnings {
        msg.push('\n');
        msg.push_str(&w);
    }
    Ok(msg)
}

fn tool_edit_file(
    workspace_root: &Path,
    args: &Value,
    checkpoint: &mut CheckpointSnapshot,
) -> Result<String, String> {
    let raw = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `path`".to_owned())?;
    let target = args
        .get("target")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `target`".to_owned())?;
    let replacement = args
        .get("replacement")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `replacement`".to_owned())?;
    let (rel, abs) = resolve_safe_rel_path(workspace_root, raw)?;
    let existing = fs::read_to_string(&abs).map_err(|err| format!("read failed: {err}"))?;
    if !existing.contains(target) {
        return Err(format!("target text not found in {}", rel.display()));
    }
    let updated = existing.replacen(target, replacement, 1);
    let warnings = match validate_workspace_write(workspace_root, &rel, &updated) {
        WritePolicyVerdict::Allow { warnings } => warnings,
        WritePolicyVerdict::Deny(reason) => return Err(reason),
    };
    checkpoint.record_before_edit(workspace_root, &rel);
    fs::write(&abs, updated).map_err(|err| format!("write failed: {err}"))?;
    let mut msg = format!("Updated {}", rel.display());
    for w in warnings {
        msg.push('\n');
        msg.push_str(&w);
    }
    Ok(msg)
}

fn tool_search_text(workspace_root: &Path, args: &Value) -> Result<String, String> {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing `query`".to_owned())?;
    let needle = query.to_ascii_lowercase();
    let mut files = Vec::new();
    collect_files_recursive(workspace_root, workspace_root, &mut files, 300);
    let mut matches = Vec::new();
    for rel in files {
        let Ok(text) = fs::read_to_string(workspace_root.join(&rel)) else {
            continue;
        };
        for (idx, line) in text.lines().enumerate() {
            if line.to_ascii_lowercase().contains(&needle) {
                matches.push(format!("{rel}:{}: {}", idx + 1, line.trim()));
                if matches.len() >= 50 {
                    return Ok(matches.join("\n"));
                }
            }
        }
    }
    if matches.is_empty() {
        Ok("No matches found.".to_owned())
    } else {
        Ok(matches.join("\n"))
    }
}

fn tool_compile_typst(workspace_root: &Path, args: &Value) -> Result<String, String> {
    let raw = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing `path`".to_owned())?;
    let (rel, abs) = resolve_safe_rel_path(workspace_root, raw)?;
    let src = fs::read_to_string(&abs).map_err(|err| format!("cannot read {raw}: {err}"))?;
    let ws = Workspace::open(workspace_root).map_err(|err| format!("workspace error: {err}"))?;
    let snapshot = DocumentSnapshot::new(
        DocumentId::from_path(&rel),
        rel.clone(),
        DocumentFormat::TYPST,
        0,
        src,
    );
    let resolved = resolve_active_engine("typst", None, None).ok_or_else(|| {
        "Typst engine is not installed. Install it in Settings → Engines & LSP.".to_owned()
    })?;
    let compiled = TypstCliEngine::new(resolved.binary_path)
        .compile(&snapshot, &ws)
        .map_err(|err| format!("compilation error: {err}"))?;
    let errors: Vec<String> = compiled
        .diagnostics()
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .map(|d| format!("@{}: {}", d.span().start(), d.message().key().as_str()))
        .collect();
    if errors.is_empty() {
        Ok(format!(
            "Compiled {} successfully ({} pages).",
            rel.display(),
            compiled.pages().len()
        ))
    } else {
        Err(format!("Typst diagnostics:\n{}", errors.join("\n")))
    }
}

fn tool_run_command(workspace_root: &Path, args: &Value) -> Result<String, String> {
    let cmd = args
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing `command`".to_owned())?;
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("cmd")
            .args(["/C", cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .current_dir(workspace_root)
            .output()
            .map_err(|err| format!("failed to spawn command: {err}"))?
    };
    #[cfg(not(windows))]
    let output = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .current_dir(workspace_root)
        .output()
        .map_err(|err| format!("failed to spawn command: {err}"))?;
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    if combined.len() > 8000 {
        combined.truncate(8000);
        combined.push_str("\n... (output truncated)");
    }
    if output.status.success() {
        Ok(if combined.trim().is_empty() {
            "Command succeeded (no output).".to_owned()
        } else {
            combined
        })
    } else {
        Err(format!("Exit code {:?}:\n{combined}", output.status.code()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_edit_and_restore_checkpoint_roundtrips() {
        let root = std::env::temp_dir().join(format!("folio-tools-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert!(fs::create_dir_all(&root).is_ok());
        assert!(fs::write(root.join("doc.typ"), "= Hello").is_ok());

        let mut cp = CheckpointSnapshot::default();
        assert!(
            execute_tool(
                &root,
                "edit_file",
                &json!({"path": "doc.typ", "target": "Hello", "replacement": "World"}),
                &mut cp
            )
            .is_ok()
        );
        assert!(
            execute_tool(
                &root,
                "write_file",
                &json!({"path": "new.typ", "content": "= New"}),
                &mut cp
            )
            .is_ok()
        );
        assert_eq!(
            fs::read_to_string(root.join("doc.typ")).ok().as_deref(),
            Some("= World")
        );
        assert!(root.join("new.typ").is_file());

        let restored = restore_checkpoint(&root, &cp);
        assert_eq!(restored.ok(), Some(2));
        assert_eq!(
            fs::read_to_string(root.join("doc.typ")).ok().as_deref(),
            Some("= Hello")
        );
        assert!(!root.join("new.typ").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
