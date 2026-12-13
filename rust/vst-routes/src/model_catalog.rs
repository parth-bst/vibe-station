//! Shared, per-CLI live model catalog.
//!
//! One instance is shared by `ModeRoutes` (`/cli-models`, starter bundles) and
//! `SessionRoutes` (`PATCH /sessions/:id/model`) so a single probe of the CLI's
//! live model list serves them all. There is no static fallback: a failed
//! probe is returned as an error.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;
use vst_agents::plugin::AgentPlugin;
use vst_types::rest::modes::{CliModels, ModelFamily, ModelTarget};
use vst_types::CliId;

pub const MODELS_TTL: Duration = Duration::from_secs(10 * 60);
pub const ERROR_TTL: Duration = Duration::from_secs(3);

#[derive(Default, Clone)]
struct CatalogSnapshot {
    models: Vec<String>,
    accepts_custom_model_id: Option<bool>,
    model_targets: Option<Vec<ModelTarget>>,
    model_families: Option<Vec<ModelFamily>>,
}

#[derive(Default)]
struct Slot {
    snapshot: Option<(CatalogSnapshot, Instant)>,
    error: Option<(String, Instant)>,
}

#[derive(Clone, Default)]
pub struct ModelCatalog {
    slots: Arc<Mutex<HashMap<CliId, Arc<Mutex<Slot>>>>>,
}

impl ModelCatalog {
    pub fn seeded(cli: CliId, models: Vec<String>) -> Self {
        let mut map = HashMap::new();
        map.insert(
            cli,
            Arc::new(Mutex::new(Slot {
                snapshot: Some((
                    CatalogSnapshot {
                        models,
                        ..Default::default()
                    },
                    Instant::now(),
                )),
                error: None,
            })),
        );
        Self {
            slots: Arc::new(Mutex::new(map)),
        }
    }

    pub async fn get(&self, cli: CliId, plugin: &dyn AgentPlugin) -> CliModels {
        let slot = {
            let mut slots = self.slots.lock().await;
            slots.entry(cli).or_default().clone()
        };
        let mut slot = slot.lock_owned().await;

        if let Some((snap, at)) = &slot.snapshot {
            if at.elapsed() < MODELS_TTL {
                return snap.to_cli_models(None);
            }
        }
        if let Some((err, at)) = &slot.error {
            if at.elapsed() < ERROR_TTL {
                return CliModels {
                    models: Vec::new(),
                    error: Some(err.clone()),
                    accepts_custom_model_id: plugin.accepts_custom_model_id().then_some(true),
                    model_targets: None,
                    model_families: None,
                };
            }
        }

        let probe = plugin.list_models();
        let accepts_custom = plugin.accepts_custom_model_id().then_some(true);
        let task = tokio::spawn(async move {
            let mut result = probe.await;
            if result.error.is_none() && result.models.is_empty() {
                result.error = Some("The CLI reported no models. Try again.".to_string());
            }
            match result.error {
                Some(err) => {
                    slot.snapshot = None;
                    slot.error = Some((err.clone(), Instant::now()));
                    CliModels {
                        models: result.models,
                        error: Some(err),
                        accepts_custom_model_id: result
                            .accepts_custom_model_id
                            .or(accepts_custom),
                        model_targets: result.model_targets,
                        model_families: result.model_families,
                    }
                }
                None => {
                    slot.error = None;
                    let snap = CatalogSnapshot {
                        models: result.models.clone(),
                        accepts_custom_model_id: result.accepts_custom_model_id,
                        model_targets: result.model_targets.clone(),
                        model_families: result.model_families.clone(),
                    };
                    slot.snapshot = Some((snap.clone(), Instant::now()));
                    snap.to_cli_models(None)
                }
            }
        });
        task.await.unwrap_or_else(|e| CliModels {
            models: Vec::new(),
            error: Some(format!("model list probe failed: {e}")),
            accepts_custom_model_id: accepts_custom,
            model_targets: None,
            model_families: None,
        })
    }
}

impl CatalogSnapshot {
    fn to_cli_models(&self, error: Option<String>) -> CliModels {
        CliModels {
            models: self.models.clone(),
            error,
            accepts_custom_model_id: self.accepts_custom_model_id,
            model_targets: self.model_targets.clone(),
            model_families: self.model_families.clone(),
        }
    }
}