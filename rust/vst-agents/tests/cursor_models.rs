//! Cursor model discovery parser, probe errors, and catalog resolution.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use vst_types::rest::modes::{ModelSelectionPatch, ModelSettings, ModelTarget};

use vst_agents::{
    parse_cursor_models_output, probe_models, resolve_selection, build_model_families, ModelSelectionError, ProbeError,
};

#[test]
fn cursor_variants_resolve_by_exact_tuple() {
    let rows = parse_cursor_models_output(include_str!("fixtures/cursor/models_live.txt"));
    let families = build_model_families(&rows);
    let medium = resolve_selection(
        &families,
        "gpt-6.2-sol-medium",
        &ModelSelectionPatch::default(),
        ModelTarget::RichChat,
    )
    .expect("medium");
    assert_eq!(medium, "gpt-6.2-sol-medium");

    let fast = resolve_selection(
        &families,
        "gpt-6.2-sol-medium-fast",
        &ModelSelectionPatch::default(),
        ModelTarget::RichChat,
    )
    .expect("fast variant");
    assert_eq!(fast, "gpt-6.2-sol-medium-fast");

    let effort_only = resolve_selection(
        &families,
        "gpt-6.2-sol-medium-fast",
        &ModelSelectionPatch {
            settings: ModelSettings {
                effort: Some("medium".into()),
                fast: None,
            },
            ..Default::default()
        },
        ModelTarget::RichChat,
    )
    .expect("effort preserves fast");
    assert_eq!(effort_only, "gpt-6.2-sol-medium-fast");

    let bad = resolve_selection(
        &families,
        "gpt-6.2-sol-medium",
        &ModelSelectionPatch {
            settings: ModelSettings {
                effort: Some("xhigh".into()),
                ..Default::default()
            },
            ..Default::default()
        },
        ModelTarget::RichChat,
    );
    assert!(matches!(bad, Err(ModelSelectionError::UnsupportedCombination(_))));
}

#[tokio::test]
async fn cursor_probe_reports_actionable_failures() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope");
    assert!(matches!(
        probe_models(Some(missing.to_str().unwrap())).await,
        Err(ProbeError::NotFound) | Err(ProbeError::Other(_))
    ));

    let agent_only = dir.path().join("agent");
    fs::write(&agent_only, b"#!/bin/sh\nexit 1\n").unwrap();
    let mut perms = fs::metadata(&agent_only).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&agent_only, perms).unwrap();
    assert!(matches!(
        probe_models(Some(agent_only.to_str().unwrap())).await,
        Err(ProbeError::NotFound) | Err(ProbeError::UnsupportedSubcommand) | Err(ProbeError::Other(_))
    ));
}