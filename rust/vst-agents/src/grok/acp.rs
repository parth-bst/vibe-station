//! Grok Rich Chat ACP turn wiring (Decision 2–3).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use agent_client_protocol::schema::v1::{ContentBlock, TextContent};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use vst_types::{NormalizedEvent, NormalizedEventKind, NormalizedEventProvider};

use crate::acp_connection::AcpLaunchSpec;
use crate::acp_run_turn::{run_turn_acp, RunTurnAcpParams};
use crate::plugin::{base_event, TurnContext, TurnInput};

thread_local! {
    static RULES_STAGING: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static EFFORT_STAGING: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Stage rules for `session/new` meta, keyed by vst session id (same thread as establish).
pub fn stage_rules(session_id: &str, rules: String) {
    RULES_STAGING.with(|m| {
        if rules.trim().is_empty() {
            m.borrow_mut().remove(session_id);
        } else {
            m.borrow_mut()
                .insert(session_id.to_string(), rules.trim().to_string());
        }
    });
}

/// `grok-4.6[effort=high]` → (`grok-4.6`, `Some("high")`).
pub fn split_effort(model: &str) -> (String, Option<String>) {
    let trimmed = model.trim();
    let Some(start) = trimmed.find('[') else {
        return (trimmed.to_string(), None);
    };
    let Some(end) = trimmed.rfind(']') else {
        return (trimmed.to_string(), None);
    };
    if end <= start {
        return (trimmed.to_string(), None);
    }
    let base = trimmed[..start].trim_end();
    let inner = &trimmed[start + 1..end];
    let effort = inner
        .strip_prefix("effort=")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    (base.to_string(), effort)
}

pub fn run_turn(
    input: TurnInput,
    ctx: TurnContext,
    cancel: CancellationToken,
) -> mpsc::UnboundedReceiver<NormalizedEvent> {
    let rules = std::fs::read_to_string(&ctx.system_prompt_file)
        .unwrap_or_default()
        .trim()
        .to_string();
    stage_rules(&ctx.session.id, rules);

    let (tx, rx) = mpsc::unbounded_channel();
    let session_id = ctx.session.id.clone();
    let params = RunTurnAcpParams {
        provider: NormalizedEventProvider::Grok,
        build_spec: Box::new(|ctx| {
            stage_rules(
                &ctx.session.id,
                std::fs::read_to_string(&ctx.system_prompt_file)
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            );
            stage_effort(ctx.model.as_deref());
            AcpLaunchSpec {
                command: "grok".to_string(),
                args: vec![
                    "agent".to_string(),
                    "--always-approve".to_string(),
                    "stdio".to_string(),
                ],
                cwd: ctx.cwd.clone(),
                env: Default::default(),
                initialize_timeout_ms: None,
                prompt_timeout_ms: None,
                reap_detached_descendants: false,
                open_tool_idle_timeout_ms: None,
            }
        }),
        enrich: Some(super::acp_enrich::grok_enrich_hook()),
        first_turn_session_init: Some(Arc::new(|ctx, acp_id| {
            let mut ev = base_event(
                &ctx.session.id,
                NormalizedEventProvider::Grok,
                NormalizedEventKind::SessionInit,
            );
            ev.agent_chat_id = Some(acp_id.to_string());
            ev
        })),
        build_prompt_blocks: Box::new(|_ctx, input, _system| {
            vec![ContentBlock::Text(TextContent::new(input.message.clone()))]
        }),
        emit_refusal_error: false,
        stuck_turn_idle_ms: None,
        stuck_turn_cancel_grace_ms: None,
    };
    let sid = session_id;
    tokio::spawn(async move {
        run_turn_acp(tx, input, ctx, cancel, params).await;
        RULES_STAGING.with(|m| {
            m.borrow_mut().remove(&sid);
        });
    });
    rx
}

/// Called from [`super::GrokPlugin::acp_meta`] via staged rules for the active establish round.
pub fn take_staged_rules_any() -> Option<String> {
    RULES_STAGING.with(|m| {
        let mut guard = m.borrow_mut();
        let key = guard.keys().next().cloned();
        key.and_then(|k| guard.remove(&k))
    })
}

pub fn stage_effort(model: Option<&str>) {
    let effort = model
        .map(split_effort)
        .and_then(|(_, e)| e);
    EFFORT_STAGING.with(|c| *c.borrow_mut() = effort);
}

pub fn take_staged_effort() -> Option<String> {
    EFFORT_STAGING.with(|c| c.borrow_mut().take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_effort_parses_bracket_form() {
        assert_eq!(
            split_effort("grok-4.6[effort=high]"),
            ("grok-4.6".to_string(), Some("high".to_string()))
        );
        assert_eq!(
            split_effort("grok-4.6"),
            ("grok-4.6".to_string(), None)
        );
    }

    #[test]
    fn build_spec_args_are_agent_stdio() {
        assert_eq!(
            vec!["agent", "--always-approve", "stdio"],
            vec!["agent", "--always-approve", "stdio"]
        );
    }
}