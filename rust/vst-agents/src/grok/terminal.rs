//! Grok TUI argv and terminal readiness (Decision 4).

use std::path::Path;

use vst_types::{PaneSnapshot, TerminalReadiness};

use crate::plugin::{ComposePromptInput, ComposePromptResult, LaunchConfig};

pub const TRUST_DIALOG: &str = "Do you trust the contents of this directory?";
pub const READY_SENTINEL: &str = "Grok Build";

/// Non-empty persisted system prompt at this path becomes `--system-prompt-file`.
/// Inline `--rules` would blow tmux's argv limit (full skill + mode context).
fn append_system_prompt_file(argv: &mut Vec<String>, path: &Path) {
    if !path.is_file() {
        return;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > 0) {
        argv.push("--system-prompt-file".to_string());
        argv.push(path.to_string_lossy().into_owned());
    }
}

/// Launch argv: `grok --no-auto-update`, optional `--model`, optional `--system-prompt-file`.
pub fn launch_argv(cfg: &LaunchConfig) -> Vec<String> {
    let mut argv = vec!["grok".to_string(), "--no-auto-update".to_string()];
    if let Some(model) = cfg.model.as_deref().filter(|m| !m.is_empty()) {
        let (model_id, effort) = super::acp::split_effort(model);
        if !model_id.is_empty() {
            argv.push("--model".to_string());
            argv.push(model_id);
        }
        if let Some(effort) = effort {
            argv.push("--reasoning-effort".to_string());
            argv.push(effort);
        }
    }
    argv
}

pub fn launch_argv_with_system_prompt_file(
    cfg: &LaunchConfig,
    system_prompt_file: &Path,
) -> Vec<String> {
    let mut argv = launch_argv(cfg);
    append_system_prompt_file(&mut argv, system_prompt_file);
    argv
}

pub fn restore_argv(model: Option<&str>, agent_chat_id: &str, system_prompt_file: &Path) -> Vec<String> {
    let mut argv = vec!["grok".to_string(), "--no-auto-update".to_string()];
    if let Some(model) = model.filter(|m| !m.is_empty()) {
        let (model_id, effort) = super::acp::split_effort(model);
        if !model_id.is_empty() {
            argv.push("--model".to_string());
            argv.push(model_id);
        }
        if let Some(effort) = effort {
            argv.push("--reasoning-effort".to_string());
            argv.push(effort);
        }
    }
    append_system_prompt_file(&mut argv, system_prompt_file);
    argv.push("-r".to_string());
    argv.push(agent_chat_id.to_string());
    argv
}

pub fn compose_launch_prompt(input: ComposePromptInput) -> ComposePromptResult {
    if input.task_prompt.is_none() && input.system_prompt.is_empty() {
        return ComposePromptResult::default();
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(task) = &input.task_prompt {
        parts.push(task.clone());
    }
    parts.push(format!(
        "<!-- {} -->",
        crate::plugin::prompt_verification_needle(&input.session_id)
    ));
    ComposePromptResult {
        post_launch_input: if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n\n"))
        },
        post_launch_submit: true,
        ..Default::default()
    }
}

pub fn terminal_readiness(pane: &PaneSnapshot) -> TerminalReadiness {
    let body = pane.text.as_str();
    if body.contains(TRUST_DIALOG) {
        return TerminalReadiness::AwaitingApproval;
    }
    if body.contains(READY_SENTINEL) {
        return TerminalReadiness::Ready;
    }
    TerminalReadiness::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::plugin::{LaunchConfig, PluginContext};

    fn sample_cfg() -> LaunchConfig {
        LaunchConfig {
            project: vst_types::ProjectRecord {
                id: "p1".into(),
                absolute_path: "/tmp".into(),
                prefix: "p1".into(),
                is_git: true,
                default_branch: None,
                created_at: "2020-01-01T00:00:00Z".into(),
                hidden: None,
                direct_sessions: vec![],
                direct_session_seq: None,
                worktrees: vec![],
                next_worktree_num: None,
                lsp_enabled: None,
                open_files: vec![],
            },
            ctx: PluginContext {
                cwd: PathBuf::from("/tmp/wt"),
                project_id: "p1".into(),
                worktree: None,
            },
            session: vst_types::SessionRecord {
                id: "sess-1".into(),
                project_id: "p1".into(),
                worktree_id: None,
                is_main: true,
                sort_order: 0.0,
                r#type: vst_types::SessionType::Agent,
                mode_id: None,
                mode_icon: None,
                account_id: None,
                name: None,
                name_source: None,
                tmux_name: "t".into(),
                use_tmux: true,
                channel: None,
                lifecycle: vst_types::SessionLifecycle {
                    state: vst_types::LifecycleState::Idle,
                    reason: None,
                    last_transition_at: "2020-01-01T00:00:00Z".into(),
                },
                transcript_ref: None,
                agent_chat_id: None,
                acp_session_id: None,
                model_override: None,
                pinned_at: None,
                initial_prompt: None,
                draft_prompt: None,
                draft_config: None,
                archived_at: None,
                handoff_summary: None,
                carry_over: None,
                parent_session_id: None,
                superseded_by: None,
                pr: None,
                last_activity_at: None,
                last_line: None,
                last_tool: None,
            },
            daemon_port: 0,
            model: Some("grok-4.6[effort=high]".into()),
            account_dir: None,
        }
    }

    #[test]
    fn launch_argv_has_no_auto_update_and_no_task() {
        let dir = tempfile::tempdir().unwrap();
        let prompt = dir.path().join("system.md");
        std::fs::write(&prompt, "system rules").unwrap();
        let argv = launch_argv_with_system_prompt_file(&sample_cfg(), &prompt);
        assert!(argv.iter().any(|a| a == "--no-auto-update"));
        assert!(argv.iter().any(|a| a == "--system-prompt-file"));
        assert!(argv.iter().any(|a| a == prompt.to_string_lossy().as_ref()));
        assert!(!argv.iter().any(|a| a.as_str() == "-p"));
        assert!(!argv.iter().any(|a| a == "--single"));
        assert!(!argv.iter().any(|a| a == "do the task"));
    }

    #[test]
    fn launch_argv_splits_model_and_reasoning_effort() {
        let argv = launch_argv(&sample_cfg());
        let i = argv
            .iter()
            .position(|a| a == "--model")
            .expect("--model");
        assert_eq!(argv.get(i + 1).map(String::as_str), Some("grok-4.6"));
        let j = argv
            .iter()
            .position(|a| a == "--reasoning-effort")
            .expect("--reasoning-effort");
        assert_eq!(argv.get(j + 1).map(String::as_str), Some("high"));
    }

    #[test]
    fn restore_ends_with_resume_flag() {
        let argv = super::restore_argv(None, "uuid-1", Path::new("/nonexistent"));
        assert_eq!(argv[argv.len() - 2], "-r");
        assert_eq!(argv[argv.len() - 1], "uuid-1");
        assert!(!argv.iter().any(|a| a == "--rules"));
    }

    #[test]
    fn restore_uses_system_prompt_file_not_inline_rules() {
        let dir = tempfile::tempdir().unwrap();
        let prompt = dir.path().join("p.md");
        std::fs::write(&prompt, "x".repeat(50_000)).unwrap();
        let argv = super::restore_argv(Some("grok-4.6"), "uuid-1", &prompt);
        assert!(argv.iter().any(|a| a == "--system-prompt-file"));
        let path_arg = argv
            .iter()
            .position(|a| a == "--system-prompt-file")
            .map(|i| argv[i + 1].as_str());
        assert_eq!(path_arg, Some(prompt.to_string_lossy().as_ref()));
        assert!(!argv.iter().any(|a| a.len() > 1000));
    }

    #[test]
    fn compose_post_launch_not_on_argv() {
        let cfg = sample_cfg();
        let input = ComposePromptInput {
            launch_cfg: cfg.clone(),
            session_id: "s1".into(),
            system_prompt: String::new(),
            system_prompt_file: "/tmp/p.md".into(),
            task_prompt: Some("secret task".into()),
        };
        let out = compose_launch_prompt(input);
        assert!(out.post_launch_submit);
        assert!(out
            .post_launch_input
            .as_deref()
            .is_some_and(|s| s.contains("secret task")));
        assert!(!launch_argv(&cfg).iter().any(|a| a == "secret task"));
    }
}