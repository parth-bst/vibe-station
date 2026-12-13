//! HTTP coverage for `GET /api/cli-models?cli=cursor` with a fake `cursor-agent`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use tempfile::tempdir;
use tower::ServiceExt;
use vst_agents::home::with_home;
use vst_agents::json_agent_registry::JsonAgentRegistry;
use vst_agents::json_agent_session::JsonAgentSession;
use vst_daemon::network::NetworkControl;
use vst_daemon::server::{build_app, BuildServerOptions};
use vst_git::paths::Paths;
use vst_store::StoreHandle;
use vst_types::events::Broadcaster;
use vst_types::rest::modes::CliModels;

fn fake_cursor_agent(dir: &std::path::Path) -> std::path::PathBuf {
    let bin = dir.join("cursor-agent");
    let fixture = include_str!("../../vst-agents/tests/fixtures/cursor/models_live.txt");
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = "models" ]; then
  cat <<'EOF'
{fixture}
EOF
  exit 0
fi
exit 1
"#
    );
    fs::write(&bin, script).unwrap();
    let mut perms = fs::metadata(&bin).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&bin, perms).unwrap();
    bin
}

#[tokio::test]
async fn cursor_cli_models_lists_ids_via_http_route() {
    let tmp = tempdir().unwrap();
    let _home = with_home(tmp.path().to_path_buf());
    let fake = fake_cursor_agent(tmp.path());
    let mut path = std::env::var("PATH").unwrap_or_default();
    path = format!("{}:{}", tmp.path().display(), path);
    // SAFETY: test process only; no other threads read env during this test.
    unsafe { std::env::set_var("PATH", path) };

    let db_path = tmp.path().join("test.db");
    let store = StoreHandle::open(&db_path).unwrap();
    let broadcaster = Broadcaster::new(16);
    let json_registry = Arc::new(JsonAgentRegistry::<JsonAgentSession>::new());
    let paths = Paths::with_home(tmp.path().to_path_buf());
    let router = build_app(BuildServerOptions {
        network: NetworkControl::fixed(false),
        port: 0,
        auth_state: None,
        no_auth: true,
        stop_requested: Arc::new(tokio::sync::Notify::new()),
        dist_path: None,
        persist_epoch: None,
        store,
        broadcaster,
        json_registry,
        tmux: vst_proc::test_support::isolated_tmux(),
        started_at: Instant::now(),
        version: "test".to_string(),
        paths,
        limits: vst_harness_limits::LimitsHandle::inert(
            vst_types::events::Broadcaster::new(16),
            "test".to_string(),
        ),
        update: vst_daemon::update::UpdateService::for_tests(tmp.path()),
    });

    let req = Request::builder()
        .uri("/api/cli-models?cli=cursor")
        .body(Body::empty())
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: CliModels = serde_json::from_slice(&bytes).unwrap();
    assert!(body.error.is_none(), "{:?}", body.error);
    assert!(body.models.iter().any(|m| m == "composer-2.5"));
    assert_eq!(body.accepts_custom_model_id, Some(true));
    let _ = fake;
}