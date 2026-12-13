//! Turn-boundary model apply + readback verify for harnesses that opt in
//! ([`AgentPlugin::requires_turn_model_gate`]).

use std::time::Duration;

use agent_client_protocol::schema::v1::{SessionConfigKind, SessionConfigOption};
use tokio_util::sync::CancellationToken;
use vst_types::{
    rest::modes::{ModelFamily, ModelSettings},
    SessionEffectiveModel, SessionModelSelection,
};

use super::JsonAgentSession;
use crate::acp_connection::{model_report_from_config_options, AcpConnection};
use crate::acp_transport::AcpTransport;
use crate::cursor_models::{build_model_families, decompose_for_acp, parse_cursor_models_output};
pub(super) const MODEL_APPLY_DEADLINE: Duration = Duration::from_secs(10);

impl JsonAgentSession {
    /// Apply the wanted full model id on the live connection and verify readback
    /// before `session/prompt`. On failure the caller must not dispatch.
    pub(super) async fn apply_verified_model_at_turn_boundary(
        &self,
        conn: &AcpConnection,
        wanted_full: &str,
        generation_at_start: u64,
        cancel: &CancellationToken,
    ) -> Result<SessionModelSelection, String> {
        if cancel.is_cancelled() {
            return Err("turn cancelled".into());
        }
        let wanted = wanted_full.trim();
        let apply = async {
            if !wanted.is_empty() && wanted != "auto" {
                let (base, post) = decompose_for_acp(wanted);
                if !base.is_empty() {
                    conn.set_config_option("model", &base).await.map_err(|e| {
                        format!("could not set model: {e}")
                    })?;
                }
                for (id, value) in post {
                    conn.set_config_option(&id, &value).await.map_err(|e| {
                        format!("could not set {id}: {e}")
                    })?;
                }
            }
            let options = conn
                .config_options_snapshot()
                .ok_or_else(|| "session did not report configuration options".to_string())?;
            verify_wanted_against_options(wanted, &options)?;
            Ok(build_selection_from_options(
                wanted,
                generation_at_start,
                &options,
                "confirmed",
                None,
            ))
        };
        tokio::select! {
            _ = cancel.cancelled() => Err("turn cancelled".into()),
            res = tokio::time::timeout(MODEL_APPLY_DEADLINE, apply) => {
                match res {
                    Err(_) => Err("model apply timed out".into()),
                    Ok(inner) => inner,
                }
            }
        }
    }

    pub(super) fn desired_full_model_id(&self) -> String {
        let s = self.0.state.lock().unwrap();
        s.requested_model
            .clone()
            .or_else(|| s.session.model_override.clone())
            .unwrap_or_default()
    }

    pub(super) fn store_model_selection(&self, selection: SessionModelSelection) {
        let mut s = self.0.state.lock().unwrap();
        if selection.status == "confirmed" {
            s.verified_model_generation = s.model_generation;
        }
        if let Some(ref eff) = selection.effective {
            s.model = Some(eff.model_id.clone());
        }
        s.model_selection = Some(selection);
    }

    pub(super) fn clear_model_selection_on_disconnect(&self) {
        let mut s = self.0.state.lock().unwrap();
        s.model_selection = Some(SessionModelSelection {
            status: "unknown".into(),
            available_ids: vec![],
            requested_id: s.requested_model.clone(),
            effective: None,
            model_families: None,
            message: None,
        });
    }

    pub(super) async fn fail_turn_for_model_preflight(
        &self,
        turn: super::QueuedTurn,
        message: String,
        cancel: CancellationToken,
    ) {
        cancel.cancel();
        let conn = {
            let mut s = self.0.state.lock().unwrap();
            s.turn_state = vst_types::TurnState::Error;
            s.active_turn = None;
            let requested = s.requested_model.clone();
            s.model_selection = Some(SessionModelSelection {
                status: "failed".into(),
                available_ids: s
                    .model_selection
                    .as_ref()
                    .map(|m| m.available_ids.clone())
                    .unwrap_or_default(),
                requested_id: requested,
                effective: s
                    .model_selection
                    .as_ref()
                    .and_then(|m| m.effective.clone()),
                model_families: s
                    .model_selection
                    .as_ref()
                    .and_then(|m| m.model_families.clone()),
                message: Some(message.clone()),
            });
            s.queue.push_front(turn);
            s.connection.take()
        };
        if let Some(c) = conn {
            c.dispose().await;
        }
        let mut ev = self.new_event(
            vst_types::NormalizedEventKind::Error,
            &mut vst_types::NormalizedEvent {
                text: Some(message),
                ..Default::default()
            },
        );
        self.persist_event(&mut ev);
        self.0.stream.emit_message(&ev);
        self.emit_meta();
    }

}

fn option_select_value(options: &[SessionConfigOption], id: &str) -> Option<String> {
    for opt in options {
        if opt.id.0.as_ref() != id {
            continue;
        }
        if let SessionConfigKind::Select(select) = &opt.kind {
            return Some(select.current_value.to_string());
        }
    }
    None
}

fn effective_from_options(options: &[SessionConfigOption]) -> SessionEffectiveModel {
    let (ids, base) = model_report_from_config_options(options);
    let model_id = base.unwrap_or_default();
    let mut settings = ModelSettings::default();
    if let Some(effort) = option_select_value(options, "effort")
        .or_else(|| option_select_value(options, "reasoning"))
        .or_else(|| option_select_value(options, "reasoning_effort"))
    {
        settings.effort = Some(effort);
    }
    if let Some(fast) = option_select_value(options, "fast") {
        settings.fast = Some(fast == "true");
    }
    SessionEffectiveModel {
        id: ids.first().cloned(),
        model_id,
        settings,
    }
}

fn build_selection_from_options(
    wanted: &str,
    _generation: u64,
    options: &[SessionConfigOption],
    status: &str,
    message: Option<String>,
) -> SessionModelSelection {
    let (available_ids, _) = model_report_from_config_options(options);
    let families = cursor_fixture_families();
    SessionModelSelection {
        status: status.into(),
        available_ids,
        requested_id: if wanted.is_empty() {
            None
        } else {
            Some(wanted.to_string())
        },
        effective: Some(effective_from_options(options)),
        model_families: families,
        message,
    }
}

fn cursor_fixture_families() -> Option<Vec<ModelFamily>> {
    let rows = parse_cursor_models_output(include_str!(
        "../../tests/fixtures/cursor/models_live.txt"
    ));
    if rows.is_empty() {
        None
    } else {
        Some(build_model_families(&rows))
    }
}

pub(super) fn verify_wanted_against_options(
    wanted: &str,
    options: &[SessionConfigOption],
) -> Result<(), String> {
    let wanted = wanted.trim();
    if wanted.is_empty() || wanted == "auto" {
        return Ok(());
    }
    let (base_want, post) = decompose_for_acp(wanted);
    if !base_want.is_empty() {
        let (_, current) = model_report_from_config_options(options);
        let current = current.ok_or_else(|| "model selector did not report a current value".to_string())?;
        if current != base_want {
            return Err(format!(
                "model readback `{current}` does not match requested `{base_want}`"
            ));
        }
    }
    for (id, value) in post {
        let read = option_select_value(options, &id)
            .ok_or_else(|| format!("session did not report option `{id}`"))?;
        if read != value {
            return Err(format!(
                "option `{id}` readback `{read}` does not match requested `{value}`"
            ));
        }
    }
  if !wanted.ends_with("-fast") {
        if let Some(fast) = option_select_value(options, "fast") {
            if fast == "true" {
                return Err("fast is still enabled".into());
            }
        }
    }
    Ok(())
}
