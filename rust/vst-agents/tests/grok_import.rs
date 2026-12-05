//! Grok `updates.jsonl` importer contract tests.

use vst_agents::grok::import::{current_cursor, import_updates_jsonl};
use vst_agents::native_history_importer::NativeImportRequest;
use vst_agents::grok::import::grok_history_importer;
use vst_types::{NormalizedEventKind, Role};

const SESSION: &str = "sess-grok-import";
const CHAT_ID: &str = "11111111-1111-4111-8111-111111111111";
const FIXTURE_JSONL: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/grok/tui-session/home/sessions/wt/",
    "11111111-1111-4111-8111-111111111111/updates.jsonl"
);
const FIXTURE_HOME: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/grok/tui-session/home"
);

#[test]
fn fixture_yields_user_and_assistant_turn() {
    let (events, wm) = import_updates_jsonl(
        std::path::Path::new(FIXTURE_JSONL),
        SESSION,
        CHAT_ID,
        None,
    );
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, NormalizedEventKind::User);
    assert_eq!(events[0].role, Some(Role::User));
    assert_eq!(events[1].kind, NormalizedEventKind::Text);
    assert!(wm.parse::<usize>().unwrap() >= 3);
}

#[test]
fn watermark_skips_reimport() {
    let (_, wm1) = import_updates_jsonl(
        std::path::Path::new(FIXTURE_JSONL),
        SESSION,
        CHAT_ID,
        None,
    );
    let (events2, _) =
        import_updates_jsonl(std::path::Path::new(FIXTURE_JSONL), SESSION, CHAT_ID, Some(&wm1));
    assert!(events2.is_empty());
}

#[test]
fn current_cursor_counts_lines() {
    let c = current_cursor(std::path::Path::new(FIXTURE_JSONL));
    assert_eq!(c.as_deref(), Some("3"));
}

#[test]
fn importer_finds_fixture_via_grok_home() {
    let prev = std::env::var_os("GROK_HOME");
    std::env::set_var("GROK_HOME", FIXTURE_HOME);
    let req = NativeImportRequest {
        session_id: SESSION.into(),
        agent_chat_id: CHAT_ID.into(),
        cwd: "/tmp/grok-fixture-proj".into(),
        watermark: None,
        account_dir: None,
    };
    let out = grok_history_importer().import(&req);
    assert_eq!(out.events.len(), 2);
    if let Some(p) = prev {
        std::env::set_var("GROK_HOME", p);
    } else {
        std::env::remove_var("GROK_HOME");
    }
}