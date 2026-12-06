//! Grok `updates.jsonl` history importer (Decision 6).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;
use vst_types::{NormalizedEvent, NormalizedEventKind, NormalizedEventProvider, Role};

use crate::native_history_importer::{
    NativeHistoryImporter, NativeImportRequest, NativeImportResult,
};
use crate::plugin::base_event;
use crate::util::{new_uuid_v4, now_iso_8601};

use super::trust::grok_home;

fn uuid_like(id: &str) -> bool {
    id.len() >= 32 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Locate `sessions/**/<id>/updates.jsonl` under `home`.
pub fn find_updates_jsonl(home: &Path, agent_chat_id: &str) -> Option<PathBuf> {
    if !uuid_like(agent_chat_id) {
        return None;
    }
    let sessions = home.join("sessions");
    if !sessions.is_dir() {
        return None;
    }
    find_updates_recursive(&sessions, agent_chat_id)
}

fn find_updates_recursive(dir: &Path, id: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some(id) {
                let candidate = path.join("updates.jsonl");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            if let Some(found) = find_updates_recursive(&path, id) {
                return Some(found);
            }
        }
    }
    None
}

fn load_summary(session_dir: &Path, native_id: &str) -> bool {
    let summary_path = session_dir.join("summary.json");
    let Ok(raw) = std::fs::read_to_string(&summary_path) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let info_id = v.pointer("/info/id").and_then(|x| x.as_str()).unwrap_or("");
    let cwd = v.pointer("/info/cwd").and_then(|x| x.as_str()).unwrap_or("");
    info_id == native_id && cwd.starts_with('/')
}

pub fn import_updates_jsonl(
    path: &Path,
    session_id: &str,
    native_id: &str,
    watermark: Option<&str>,
) -> (Vec<NormalizedEvent>, String) {
    let start_line: usize = watermark
        .and_then(|w| w.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(0);

    let session_dir = path.parent().unwrap_or(path);
    if !load_summary(session_dir, native_id) {
        return (Vec::new(), watermark.unwrap_or("0").to_string());
    }

    let Ok(file) = std::fs::File::open(path) else {
        return (Vec::new(), watermark.unwrap_or("0").to_string());
    };

    let mut events = Vec::new();
    let mut role: Option<Role> = None;
    let mut text = String::new();
    let mut line_no = 0usize;

    let flush = |role: &mut Option<Role>, text: &mut String, events: &mut Vec<NormalizedEvent>| {
        if let Some(r) = role.take() {
            let trimmed = text.trim().to_string();
            text.clear();
            if trimmed.is_empty() {
                return;
            }
            let kind = if r == Role::User {
                NormalizedEventKind::User
            } else {
                NormalizedEventKind::Text
            };
            let mut ev = base_event(session_id, NormalizedEventProvider::Grok, kind);
            ev.id = new_uuid_v4();
            ev.ts = now_iso_8601();
            ev.role = Some(r);
            ev.text = Some(trimmed);
            events.push(ev);
        }
    };

    for line in BufReader::new(file).lines().map_while(Result::ok) {
        line_no += 1;
        if line_no <= start_line {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if event
            .pointer("/params/sessionId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            != native_id
        {
            continue;
        }
        let update = event.pointer("/params/update").unwrap_or(&Value::Null);
        let kind = update
            .get("sessionUpdate")
            .and_then(|k| k.as_str())
            .unwrap_or("");

        if kind == "turn_completed" {
            flush(&mut role, &mut text, &mut events);
            continue;
        }

        let host_turn = update
            .pointer("/_meta/hostTurn")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let method = event.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let next_role = match kind {
            "user_message_chunk" if !host_turn && method != "_x.ai/session/update" => {
                Some(Role::User)
            }
            "agent_message_chunk" => Some(Role::Assistant),
            _ => None,
        };
        let content_type = update
            .pointer("/content/type")
            .and_then(|t| t.as_str())
            .unwrap_or("");
        let chunk = update
            .pointer("/content/text")
            .and_then(|t| t.as_str())
            .unwrap_or("");
        if next_role.is_none() || content_type != "text" || chunk.is_empty() {
            continue;
        }
        let next = next_role.unwrap();
        if role != Some(next) {
            flush(&mut role, &mut text, &mut events);
            role = Some(next);
        }
        text.push_str(chunk);
    }
    flush(&mut role, &mut text, &mut events);
    (events, line_no.to_string())
}

pub fn current_cursor(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let count = BufReader::new(file).lines().count();
    if count == 0 {
        None
    } else {
        Some(count.to_string())
    }
}

pub struct GrokHistoryImporter;

impl NativeHistoryImporter for GrokHistoryImporter {
    fn cli(&self) -> &'static str {
        "grok"
    }

    fn import(&self, req: &NativeImportRequest) -> NativeImportResult {
        let home = grok_home();
        let Some(path) = find_updates_jsonl(&home, &req.agent_chat_id) else {
            return NativeImportResult {
                events: Vec::new(),
                next_watermark: req.watermark.clone().unwrap_or_default(),
            };
        };
        let (events, next_watermark) = import_updates_jsonl(
            &path,
            &req.session_id,
            &req.agent_chat_id,
            req.watermark.as_deref(),
        );
        NativeImportResult {
            events,
            next_watermark,
        }
    }

    fn current_cursor(&self, req: &NativeImportRequest) -> Option<String> {
        let home = grok_home();
        let path = find_updates_jsonl(&home, &req.agent_chat_id)?;
        current_cursor(&path)
    }
}

pub fn grok_history_importer() -> &'static dyn NativeHistoryImporter {
    static IMPORTER: OnceLock<GrokHistoryImporter> = OnceLock::new();
    IMPORTER.get_or_init(|| GrokHistoryImporter)
}