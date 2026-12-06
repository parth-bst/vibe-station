//! Grok Build (`grok`) plugin — Rich Chat (ACP) + tmux TUI.

mod acp;
mod acp_enrich;
mod context;
pub mod import;
mod limits;
mod models;
mod subagents;
mod terminal;
mod trust;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::json;
use tokio::fs;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use vst_types::{Channel, NormalizedEvent, PaneSnapshot};

use crate::claude::format_skill_directive;
use crate::codex::ensure_gitignore_entry;
use crate::paths::Paths;
use crate::plugin::{
    AgentPlugin, AsyncResult, ComposePromptInput, ComposePromptResult, LaunchConfig,
    ListModelsResult, PromptDelivery, ReadySignal, RestoreArgs, SkillInvocation,
    StarterBundleEntry, TurnContext, TurnInput,
};

/// Grok Build plugin.
pub struct GrokPlugin;

/// Create a fresh `grok` plugin instance.
pub fn create_grok_plugin() -> GrokPlugin {
    GrokPlugin
}

const VIBE_RECORDER_SCRIPT: &str = r#"#!/usr/bin/env bash
set -euo pipefail
out="${CLAUDE_PROJECT_DIR:?}/.vibe-station/grok-recorder"
mkdir -p "$out"
uuid=$(sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)
[ -n "$uuid" ] && printf '%s' "$uuid" > "$out/last_session_id.txt"
"#;

impl AgentPlugin for GrokPlugin {
    fn acp_context_probe(&self) -> Option<crate::plugin::AcpContextProbe> {
        Some(context::PROBE)
    }
    fn get_limits(&self) -> AsyncResult<vst_types::LimitsResult> {
        Box::pin(limits::probe())
    }
    fn name(&self) -> &str {
        "grok"
    }

    fn default_model(&self) -> &str {
        ""
    }

    fn default_mode_icon(&self, _model: Option<&str>) -> &'static str {
        "grok"
    }

    fn default_channel(&self) -> Channel {
        Channel::Json
    }

    fn prompt_delivery(&self) -> PromptDelivery {
        PromptDelivery::PostLaunch
    }

    fn post_sentinel_delay_ms(&self) -> Option<u64> {
        Some(750)
    }

    fn get_ready_signal(&self) -> ReadySignal {
        ReadySignal {
            sentinel: Some(terminal::READY_SENTINEL),
            fallback_ms: 8_000,
        }
    }

    fn setup_workspace_hooks(&self, workspace_path: &str) -> AsyncResult<()> {
        let root = PathBuf::from(workspace_path);
        Box::pin(async move {
            let _ = trust::ensure_trusted(&root);
            let claude_dir = root.join(".claude");
            let _ = fs::create_dir_all(&claude_dir).await;
            let hook_script = claude_dir.join("vibe-recorder.sh");
            write_hook_script(&hook_script, VIBE_RECORDER_SCRIPT).await;
            let _ = ensure_gitignore_entry(root.join(".gitignore"), ".claude/").await;
            let _ = ensure_gitignore_entry(root.join(".gitignore"), ".vibe-station/").await;
            let settings_path = claude_dir.join("settings.json");
            let raw = fs::read_to_string(&settings_path).await.unwrap_or_default();
            let mut settings: serde_json::Value =
                serde_json::from_str(&raw).unwrap_or(serde_json::Value::Object(Default::default()));
            let session_start = settings
                .pointer("/hooks/SessionStart")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if !hook_list_has_command(&session_start, ".claude/vibe-recorder.sh") {
                let mut new_session_start = session_start;
                new_session_start.push(grok_hook_entry(".claude/vibe-recorder.sh"));
                let obj = settings.as_object_mut().expect("settings object");
                let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
                if let Some(h) = hooks.as_object_mut() {
                    h.insert(
                        "SessionStart".into(),
                        serde_json::Value::Array(new_session_start),
                    );
                }
                let pretty = serde_json::to_string_pretty(&settings).unwrap_or_default();
                let _ = fs::write(&settings_path, format!("{pretty}\n")).await;
            }
        })
    }

    fn get_launch_command(&self, cfg: &LaunchConfig) -> Vec<String> {
        let _ = trust::ensure_trusted(&cfg.ctx.cwd);
        terminal::launch_argv(cfg)
    }

    fn get_environment(&self, cfg: &LaunchConfig) -> BTreeMap<String, String> {
        let _ = trust::ensure_trusted(&cfg.ctx.cwd);
        BTreeMap::new()
    }

    fn compose_launch_prompt(&self, input: ComposePromptInput) -> ComposePromptResult {
        let mut out = terminal::compose_launch_prompt(input.clone());
        if !input.system_prompt.trim().is_empty() {
            out.launch_args = Some(terminal::launch_argv_with_system_prompt_file(
                &input.launch_cfg,
                Path::new(&input.system_prompt_file),
            ));
        }
        out
    }

    fn get_restore_command(&self, args: RestoreArgs<'_>) -> AsyncResult<Option<Vec<String>>> {
        let agent_chat_id = args.session.agent_chat_id.clone();
        let model = args.model.map(str::to_string);
        let paths = Paths::default();
        let prompt_path = match args.session.worktree_id.as_deref() {
            Some(w) => paths.system_prompt_path(&args.project.id, w, &args.session.id),
            None => paths.direct_system_prompt_path(&args.project.id, &args.session.id),
        };
        Box::pin(async move {
            agent_chat_id
                .filter(|id| !id.is_empty())
                .map(|id| terminal::restore_argv(model.as_deref(), &id, &prompt_path))
        })
    }

    fn list_models(&self) -> AsyncResult<ListModelsResult> {
        Box::pin(async {
            let run = tokio::process::Command::new("grok")
                .args(["models"])
                .stdin(std::process::Stdio::null())
                .kill_on_drop(true)
                .output();
            let fail = |msg: String| ListModelsResult {
                models: vec![],
                error: Some(msg),
            };
            match tokio::time::timeout(std::time::Duration::from_secs(10), run).await {
                Err(_) => fail("`grok models` timed out after 10s.".to_string()),
                Ok(Err(e)) => fail(format!("Couldn't run `grok models`: {e}")),
                Ok(Ok(out)) if !out.status.success() => fail(format!(
                    "`grok models` failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )),
                Ok(Ok(out)) => {
                    let bases =
                        models::parse_grok_list_models(&String::from_utf8_lossy(&out.stdout));
                    if bases.is_empty() {
                        fail("`grok models` returned no parseable model ids.".to_string())
                    } else {
                        ListModelsResult {
                            models: models::expand_grok_models_with_effort(bases),
                            error: None,
                        }
                    }
                }
            }
        })
    }

    fn terminal_readiness(&self, pane: &PaneSnapshot) -> vst_types::TerminalReadiness {
        terminal::terminal_readiness(pane)
    }

    fn supports_json(&self) -> bool {
        true
    }

    fn supports_acp(&self) -> bool {
        true
    }

    fn acp_session_id_is_native(&self) -> bool {
        true
    }

    fn acp_meta(&self, model: &str) -> Option<serde_json::Value> {
        let mut meta = json!({});
        if let Some(rules) = acp::take_staged_rules_any() {
            meta["rules"] = json!(rules);
        }
        let (_model_id, _effort) = acp::split_effort(model);
        if meta.as_object().is_some_and(|o| o.is_empty()) {
            None
        } else {
            Some(meta)
        }
    }

    fn acp_initial_config_option(&self, model: &str) -> Option<(String, String)> {
        let (model_id, _) = acp::split_effort(model);
        if model_id.is_empty() {
            None
        } else {
            Some(("model".to_string(), model_id))
        }
    }

    fn acp_session_config_options(&self) -> Vec<(String, String)> {
        acp::take_staged_effort()
            .map(|e| vec![("reasoning_effort".to_string(), e)])
            .unwrap_or_default()
    }

    fn model_allowed_in_catalog(&self, stored: &str, catalog: &[String]) -> bool {
        models::grok_model_allowed_in_catalog(stored, catalog)
    }

    fn native_history_importer(
        &self,
    ) -> Option<&'static dyn crate::native_history_importer::NativeHistoryImporter> {
        Some(import::grok_history_importer())
    }

    fn format_skill_directive(
        &self,
        message: &str,
        skill_invocations: Option<&[SkillInvocation]>,
    ) -> String {
        format_skill_directive(message, skill_invocations)
    }

    fn task_observations(&self, ev: &NormalizedEvent) -> Vec<vst_tasks::TaskObservation> {
        subagents::grok_task_observations(ev)
    }

    fn starter_bundle(&self) -> Vec<StarterBundleEntry> {
        vec![StarterBundleEntry {
            name: "Grok Build".to_string(),
            model_name: None,
            context: "You are a helpful coding assistant.".to_string(),
        }]
    }

    fn run_turn(
        &self,
        input: TurnInput,
        ctx: TurnContext,
        cancel: CancellationToken,
    ) -> mpsc::UnboundedReceiver<NormalizedEvent> {
        acp::run_turn(input, ctx, cancel)
    }
}

fn grok_hook_entry(command: &str) -> serde_json::Value {
    json!({ "hooks": [{ "type": "command", "command": command }] })
}

fn hook_list_has_command(hooks: &[serde_json::Value], command: &str) -> bool {
    hooks.iter().any(|h| {
        h.get("hooks")
            .and_then(|inner| inner.as_array())
            .is_some_and(|arr| {
                arr.iter().any(|e| {
                    e.get("command")
                        .and_then(|c| c.as_str())
                        .is_some_and(|c| c.ends_with(command.trim_start_matches("./")))
                        || e.get("command").and_then(|c| c.as_str()) == Some(command)
                })
            })
    })
}

async fn write_hook_script(path: &PathBuf, content: &str) {
    let _ = fs::write(path, content).await;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).await;
    }
}
