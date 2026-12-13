//! Fake ACP regressions for Cursor turn-boundary model apply.

use std::collections::HashMap;
use std::path::PathBuf;
use agent_client_protocol::schema::v1::{ContentBlock, TextContent};
use vst_agents::acp_connection::{AcpConnection, AcpLaunchSpec};
use vst_agents::acp_transport::AcpTransport;

fn cursor_fake_spec(mode: &str) -> AcpLaunchSpec {
    AcpLaunchSpec {
        command: "node".into(),
        args: vec![fake_agent_path()],
        cwd: PathBuf::from("/tmp"),
        env: HashMap::from([("FAKE_ACP_MODE".into(), mode.into())]),
        initialize_timeout_ms: Some(5_000),
        prompt_timeout_ms: Some(5_000),
        reap_detached_descendants: false,
        open_tool_idle_timeout_ms: None,
    }
}

fn fake_agent_path() -> String {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .join("tests/fixtures/fakeAcpAgent.mjs")
        .to_string_lossy()
        .into_owned()
}

#[tokio::test]
async fn cursor_applies_base_before_options() {
    let conn = AcpConnection::new(cursor_fake_spec("cursor_model_gate"));
    conn.initialize().await.expect("initialize");
    let sid = conn
        .new_session(&PathBuf::from("/tmp"), None)
        .await
        .expect("new")
        .session_id;

    conn.set_config_option("model", "composer-2.5")
        .await
        .expect("set model");
    conn.set_config_option("fast", "false")
        .await
        .expect("set fast off");

    let (models, current) = conn.model_list_from_snapshot();
    assert!(models.iter().any(|m| m == "composer-2.5"));
    assert_eq!(current.as_deref(), Some("composer-2.5"));

    let turn = conn.send_prompt(
        &sid,
        vec![ContentBlock::Text(TextContent::new("hi"))],
    );
    let stop = turn
        .result
        .await
        .expect("result")
        .expect("prompt ok")
        .stop_reason;
    assert_eq!(stop, agent_client_protocol::schema::v1::StopReason::EndTurn);
    conn.dispose().await;
}

#[tokio::test]
async fn cursor_refused_model_never_prompts() {
    let conn = AcpConnection::new(cursor_fake_spec("cursor_refuse_model"));
    conn.initialize().await.expect("initialize");
    let _sid = conn
        .new_session(&PathBuf::from("/tmp"), None)
        .await
        .expect("new")
        .session_id;

    let err = conn
        .set_config_option("model", "composer-2.5-fast")
        .await
        .expect_err("invalid model refused");
    assert!(err.to_string().contains("invalid model"));
    conn.dispose().await;
}

#[tokio::test]
async fn cursor_fast_coercion_surfaces_in_readback() {
    let conn = AcpConnection::new(cursor_fake_spec("cursor_config_coerce_fast"));
    conn.initialize().await.expect("initialize");
    let _sid = conn
        .new_session(&PathBuf::from("/tmp"), None)
        .await
        .expect("new")
        .session_id;
    conn.set_config_option("fast", "true")
        .await
        .expect("rpc ok");
    let options = conn.config_options_snapshot().expect("snapshot");
    let fast = options
        .iter()
        .find(|o| o.id.0.as_ref() == "fast")
        .and_then(|o| {
            if let agent_client_protocol::schema::v1::SessionConfigKind::Select(s) = &o.kind {
                Some(s.current_value.to_string())
            } else {
                None
            }
        })
        .unwrap_or_default();
    assert_eq!(fast, "false");
    conn.dispose().await;
}