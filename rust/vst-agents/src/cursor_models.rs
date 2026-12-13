//! Cursor CLI model discovery, catalog projection, and ACP decomposition.

use std::path::Path;
use std::time::Duration;

use vst_types::rest::modes::{
    ModelFamily, ModelSettings, ModelTarget, ModelVariant,
};

use crate::context::effective_path;
use crate::plugin::ListModelsResult;

const PROBE_DEADLINE: Duration = Duration::from_secs(15);
const MODELS_HEADER: &str = "Available models";
const FOOTER_PREFIXES: &[&str] = &["Tip:", "tip:"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorModelRow {
    pub id: String,
    pub label: String,
    pub is_default: bool,
}

/// Strip ANSI SGR sequences and normalize CRLF.
pub fn strip_terminal_artifacts(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ch.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

/// Parse `cursor-agent models` stdout into ordered rows.
pub fn parse_cursor_models_output(stdout: &str) -> Vec<CursorModelRow> {
    let clean = strip_terminal_artifacts(stdout);
    let mut rows = Vec::new();
    let mut in_section = false;
    let mut seen_ids = std::collections::HashSet::new();

    for line in clean.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == MODELS_HEADER {
            in_section = true;
            continue;
        }
        if !in_section {
            continue;
        }
        if FOOTER_PREFIXES.iter().any(|p| line.starts_with(p)) {
            break;
        }
        let Some((id, label)) = split_model_line(line) else {
            continue;
        };
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let is_default = label.contains("(default)") || id == "auto";
        rows.push(CursorModelRow {
            id,
            label,
            is_default,
        });
    }
    rows
}

fn split_model_line(line: &str) -> Option<(String, String)> {
    let (id, label) = line.split_once(" - ")?;
    let id = id.trim().to_string();
    let label = label.trim().to_string();
    if id.is_empty() {
        return None;
    }
    Some((id, label))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    NotFound,
    Auth,
    Timeout,
    Parse,
    UnsupportedSubcommand,
    Other(String),
}

impl ProbeError {
    pub fn user_message(&self) -> String {
        match self {
            Self::NotFound => {
                "cursor-agent was not found on PATH. Install the Cursor CLI or add it to PATH."
                    .into()
            }
            Self::Auth => {
                "Cursor CLI is not signed in. Run `cursor-agent login` and try again.".into()
            }
            Self::Timeout => "Timed out listing Cursor models (15s). Try again.".into(),
            Self::Parse => {
                "Could not read any models from the Cursor CLI output. Try again.".into()
            }
            Self::UnsupportedSubcommand => {
                "This Cursor CLI build does not support model listing.".into()
            }
            Self::Other(msg) => msg.clone(),
        }
    }
}

async fn run_models_cmd(path: &str, argv: &[&str]) -> std::io::Result<std::process::Output> {
    tokio::process::Command::new(path)
        .args(argv)
        .env("PATH", effective_path())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
}

/// Bounded probe; `path_override` is the explicit `cursor-agent` binary for tests.
pub async fn probe_models(path_override: Option<&str>) -> Result<Vec<CursorModelRow>, ProbeError> {
    let path = if let Some(p) = path_override {
        p.to_string()
    } else {
        which_cursor_agent().ok_or(ProbeError::NotFound)?
    };

    let attempts: &[&[&str]] = &[&["models"], &["--list-models"]];
    let mut last_auth = false;
    let mut unsupported = false;

    for args in attempts {
        let fut = run_models_cmd(&path, args);
        let output = match tokio::time::timeout(PROBE_DEADLINE, fut).await {
            Ok(Ok(o)) => o,
            Ok(Err(_)) => return Err(ProbeError::NotFound),
            Err(_) => return Err(ProbeError::Timeout),
        };
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let rows = parse_cursor_models_output(&stdout);
            if rows.is_empty() {
                return Err(ProbeError::Parse);
            }
            return Ok(rows);
        }
        let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
        let combined = format!("{stderr} {}", String::from_utf8_lossy(&output.stdout).to_lowercase());
        if combined.contains("login")
            || combined.contains("auth")
            || combined.contains("sign in")
            || combined.contains("not authenticated")
        {
            last_auth = true;
            continue;
        }
        if combined.contains("unknown command")
            || combined.contains("unrecognized")
            || combined.contains("not found")
        {
            unsupported = true;
            continue;
        }
    }

    if last_auth {
        return Err(ProbeError::Auth);
    }
    if unsupported {
        return Err(ProbeError::UnsupportedSubcommand);
    }
    Err(ProbeError::Other(
        "Failed to list models from cursor-agent.".into(),
    ))
}

fn which_cursor_agent() -> Option<String> {
  let path = effective_path();
  for dir in path.split(':') {
      let candidate = Path::new(dir).join("cursor-agent");
      if candidate.is_file() {
          return candidate.to_string_lossy().into_owned().into();
      }
  }
  None
}

pub async fn list_models() -> ListModelsResult {
    match probe_models(None).await {
        Ok(rows) => {
            let models: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            let families = build_model_families(&rows);
            ListModelsResult {
                models,
                error: None,
                accepts_custom_model_id: Some(true),
                model_targets: Some(vec![ModelTarget::Terminal, ModelTarget::RichChat]),
                model_families: Some(families),
                ..Default::default()
            }
        }
        Err(err) => ListModelsResult {
            models: Vec::new(),
            error: Some(err.user_message()),
            accepts_custom_model_id: Some(true),
            model_targets: Some(vec![ModelTarget::Terminal]),
            model_families: None,
            ..Default::default()
        },
    }
}

pub fn build_model_families(rows: &[CursorModelRow]) -> Vec<ModelFamily> {
    let mut families = Vec::new();
    if let Some(composer) = build_composer_family(rows) {
        families.push(composer);
    }
    if let Some(sol) = build_gpt_sol_medium_family(rows) {
        families.push(sol);
    }
    families
}

fn build_composer_family(rows: &[CursorModelRow]) -> Option<ModelFamily> {
    let base = rows.iter().find(|r| r.id == "composer-2.5")?;
    let fast_id = rows.iter().find(|r| r.id == "composer-2.5-fast").map(|r| r.id.clone());
    let mut variants = vec![ModelVariant {
        id: base.id.clone(),
        settings: ModelSettings::default(),
        targets: vec![ModelTarget::Terminal, ModelTarget::RichChat],
    }];
    if let Some(fast_id) = fast_id {
        variants.push(ModelVariant {
            id: fast_id,
            settings: ModelSettings {
                fast: Some(true),
                ..Default::default()
            },
            targets: vec![ModelTarget::Terminal],
        });
    }
    Some(ModelFamily {
        id: "composer-2.5".into(),
        label: base.label.clone(),
        default_id: Some(base.id.clone()),
        variants,
    })
}

fn build_gpt_sol_medium_family(rows: &[CursorModelRow]) -> Option<ModelFamily> {
    let medium = rows.iter().find(|r| r.id == "gpt-6.2-sol-medium")?;
    let fast = rows
        .iter()
        .find(|r| r.id == "gpt-6.2-sol-medium-fast")
        .map(|r| r.id.clone());
    let mut variants = vec![
        ModelVariant {
            id: medium.id.clone(),
            settings: ModelSettings {
                effort: Some("medium".into()),
                ..Default::default()
            },
            targets: vec![ModelTarget::Terminal, ModelTarget::RichChat],
        },
    ];
    if let Some(fast_id) = fast {
        variants.push(ModelVariant {
            id: fast_id,
            settings: ModelSettings {
                effort: Some("medium".into()),
                fast: Some(true),
            },
            targets: vec![ModelTarget::Terminal, ModelTarget::RichChat],
        });
    }
    Some(ModelFamily {
        id: "gpt-6.2-sol".into(),
        label: "GPT-6.2 Sol".into(),
        default_id: Some(medium.id.clone()),
        variants,
    })
}

/// Decompose a persisted full id into an ACP base model id and follow-up options.
pub fn decompose_for_acp(full_id: &str) -> (String, Vec<(String, String)>) {
    let id = full_id.trim();
    if id.is_empty() || id == "auto" {
        return (String::new(), Vec::new());
    }
    if id.ends_with("-fast") {
        let base = id.trim_end_matches("-fast").to_string();
        return (
            base,
            vec![("fast".to_string(), "true".to_string())],
        );
    }
    (id.to_string(), Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_models_parser_keeps_exact_ids() {
        let fixture = include_str!("../tests/fixtures/cursor/models_live.txt");
        let rows = parse_cursor_models_output(fixture);
        assert!(rows.iter().any(|r| r.id == "composer-2.5"));
        assert!(rows.iter().any(|r| r.id == "gpt-6.2-sol-medium-fast"));
        assert!(rows.iter().filter(|r| r.id == "auto").count() == 1);
        let with_crlf = "Available models\r\n\r\nauto - Auto (default)\r\n";
        let crlf_rows = parse_cursor_models_output(with_crlf);
        assert_eq!(crlf_rows.len(), 1);
        let colored = "\u{1b}[32mcomposer-2.5\u{1b}[0m - Composer 2.5";
        let preamble = format!("noise\nAvailable models\n{colored}\nTip: brackets");
        let parsed = parse_cursor_models_output(&preamble);
        assert_eq!(parsed[0].id, "composer-2.5");
    }
}