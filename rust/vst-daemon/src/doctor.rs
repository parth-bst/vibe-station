#![forbid(unsafe_code)]

//! System health checks for `vst doctor`.
//! Ports `daemon/src/services/doctor.ts`:
//! - tmux on PATH
//! - git >= 2.20
//! - supported CLIs (claude, cursor, opencode, agy) on PATH (warn if missing)
//! - cloudflared (located by `vst_lifecycle::cloudflared::locate`, not bundled)
//! - tailscale on PATH
//! - orphan tmux sessions (vr-* whose project/session is not in store)
//! - orphan worktree dirs (in store manifest but missing directory on disk)

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vst_agents::registry::SUPPORTED_CLIS;
use vst_git::paths::Paths;
use vst_proc::tmux::Tmux;
use vst_store::StoreHandle;
use vst_types::rest::doctor::{DoctorAction, DoctorHintDto, DoctorItemDto};
use vst_types::rest::doctor_hints::hint_dto;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheck {
    pub name: String,
    pub status: DoctorStatus,
    pub required: bool,
    pub group: CheckGroup,
    pub message: String,
    pub resolved_path: Option<String>,
    pub install_hint: Option<String>,
    /// Structured hint, filled centrally from `doctor_hints.rs` for non-OK checks.
    pub hint: Option<DoctorHintDto>,
    /// Per-item rows for list-style checks (orphans); empty otherwise.
    pub items: Vec<DoctorItemDto>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DoctorStatus {
    #[default]
    Ok,
    Warn,
    Error,
    Timeout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CheckGroup {
    #[default]
    Required,
    AgentCli,
    Optional,
    Diagnostic,
    Feature,
}

/// Resolve `binary` on the daemon's PATH in-process (no `which` subprocess).
/// The daemon PATH is the effective PATH once boot adopted it
/// (`env_setup::adopt_effective_path`), so this matches what a spawn will find.
fn resolve_bin_path(binary: &str) -> Option<String> {
    vst_proc::path_lookup::which(binary).map(|p| p.display().to_string())
}

/// Whether `path` is a script whose shebang runs under `bun` (the npm/bun-installed
/// `omp`). A native binary or an unreadable file is not.
pub fn script_needs_bun(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 128];
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let n = f.read(&mut head).unwrap_or(0);
    let head = &head[..n];
    head.starts_with(b"#!")
        && head
            .split(|b| *b == b'\n')
            .next()
            .is_some_and(|line| String::from_utf8_lossy(line).contains("bun"))
}

// Every subprocess-backed check goes through this — a hung `tailscale status`
// or CLI `--version` call degrades to Timeout instead of hanging run_doctor
// forever (PRD §1: "a timed-out check can never itself count as a blocking
// required failure").
async fn with_timeout(
    name: &str,
    group: CheckGroup,
    required: bool,
    f: impl FnOnce() -> DoctorCheck + Send + 'static,
) -> DoctorCheck {
    match tokio::time::timeout(Duration::from_secs(3), tokio::task::spawn_blocking(f)).await {
        Ok(Ok(check)) => check,
        _ => DoctorCheck {
            name: name.to_string(),
            status: DoctorStatus::Timeout,
            required,
            group,
            message: format!("{name} timed out after 3s"),
            resolved_path: None,
            ..Default::default()
        },
    }
}

pub fn check_tmux() -> DoctorCheck {
    let resolved_path = resolve_bin_path("tmux");
    if let Some(path) = resolved_path {
        DoctorCheck {
            name: "tmux".to_string(),
            status: DoctorStatus::Ok,
            required: true,
            group: CheckGroup::Required,
            message: "tmux found on PATH".to_string(),
            resolved_path: Some(path),
            ..Default::default()
        }
    } else {
        DoctorCheck {
            name: "tmux".to_string(),
            status: DoctorStatus::Error,
            required: true,
            group: CheckGroup::Required,
            message: tmux_missing_message(
                &std::env::var_os("PATH")
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            resolved_path: None,
            ..Default::default()
        }
    }
}

/// Names the searched PATH so a "not found" from a GUI-launched daemon is
/// self-diagnosing (it is the daemon's PATH, not the user's terminal's).
fn tmux_missing_message(path: &str) -> String {
    format!("tmux not found on PATH (searched: {path})")
}

/// Check git version is >= 2.20.
pub fn check_git_version() -> DoctorCheck {
    let resolved_path = resolve_bin_path("git");
    let output = match Command::new("git").arg("--version").output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => {
            return DoctorCheck {
                name: "git".to_string(),
                status: DoctorStatus::Error,
                required: true,
                group: CheckGroup::Required,
                message: "git not found on PATH".to_string(),
                resolved_path,
                ..Default::default()
            }
        }
    };

    // Expected format: "git version 2.XX.X"
    let parts: Vec<&str> = output.split_whitespace().collect();
    let version_str = parts
        .iter()
        .find(|p| p.contains('.'))
        .copied()
        .unwrap_or("");
    let nums: Vec<u32> = version_str
        .split('.')
        .filter_map(|n| n.parse::<u32>().ok())
        .collect();

    if nums.len() < 2 {
        return DoctorCheck {
            name: "git".to_string(),
            status: DoctorStatus::Warn,
            required: true,
            group: CheckGroup::Required,
            message: "Could not parse git version".to_string(),
            resolved_path,
            ..Default::default()
        };
    }

    let major = nums[0];
    let minor = nums[1];
    if major < 2 || (major == 2 && minor < 20) {
        DoctorCheck {
            name: "git".to_string(),
            status: DoctorStatus::Error,
            required: true,
            group: CheckGroup::Required,
            message: format!("git {major}.{minor} found; git >= 2.20 required"),
            resolved_path,
            ..Default::default()
        }
    } else {
        DoctorCheck {
            name: "git".to_string(),
            status: DoctorStatus::Ok,
            required: true,
            group: CheckGroup::Required,
            message: format!("git {version_str}"),
            resolved_path,
            ..Default::default()
        }
    }
}

pub fn check_daemon_reachable() -> DoctorCheck {
    DoctorCheck {
        name: "daemon-reachable".to_string(),
        status: DoctorStatus::Ok,
        required: true,
        group: CheckGroup::Required,
        message: "Daemon reachable".to_string(),
        resolved_path: None,
        ..Default::default()
    }
}

/// Doctor wording for a located `cloudflared` (pure — the caller awaits the
/// locator, mirroring `check_tailscale_binary`).
pub fn check_cloudflared_binary(
    binary: vst_types::rest::mobile_auth::CloudflaredBinary,
) -> DoctorCheck {
    use vst_types::rest::mobile_auth::CloudflaredBinary as B;
    let mk = |status, message: String, resolved_path| DoctorCheck {
        name: "cloudflared".to_string(),
        status,
        required: false,
        group: CheckGroup::Optional,
        message,
        resolved_path,
        ..Default::default()
    };
    match binary {
        B::Installed { path, version } => mk(
            DoctorStatus::Ok,
            format!("cloudflared {version} at {path}"),
            Some(path),
        ),
        B::NotInstalled => mk(
            DoctorStatus::Warn,
            "cloudflared not installed".to_string(),
            None,
        ),
        B::Unusable { path, error } => mk(
            DoctorStatus::Warn,
            format!("cloudflared at {path} is unusable: {error}"),
            Some(path),
        ),
    }
}

pub fn check_tailscale_binary(
    located: vst_lifecycle::tailscale_serve::locate::Located,
) -> DoctorCheck {
    use vst_lifecycle::tailscale_serve::locate::{self, Located};
    let mk = |status, message: String, resolved_path, install_hint| DoctorCheck {
        name: "tailscale".to_string(),
        status,
        required: false,
        group: CheckGroup::Optional,
        message,
        resolved_path,
        install_hint,
        ..Default::default()
    };
    match located {
        Located::OnPath => mk(
            DoctorStatus::Ok,
            "tailscale found on PATH".to_string(),
            resolve_bin_path("tailscale"),
            None,
        ),
        // Remote Access works off-PATH, so this is informational (Ok), not a warning.
        Located::OffPath(p) => mk(
            DoctorStatus::Ok,
            locate::off_path_message(&p),
            Some(p.to_string_lossy().into_owned()),
            None,
        ),
        Located::Missing => mk(
            DoctorStatus::Warn,
            "tailscale not found on PATH".to_string(),
            None,
            None,
        ),
    }
}

/// tmux sessions named `vr-*` that no stored session references.
pub async fn list_orphan_session_names(store: &StoreHandle, tmux: &Tmux) -> Vec<String> {
    let vr_sessions: Vec<String> = tmux
        .list_sessions()
        .into_iter()
        .filter(|s| s.starts_with("vr-"))
        .collect();

    let projects = store.get_all_projects().await;
    let mut known_tmux_names = HashSet::new();
    for p in projects {
        for w in p.worktrees {
            for s in w.sessions {
                known_tmux_names.insert(s.tmux_name);
            }
        }
        for s in p.direct_sessions {
            known_tmux_names.insert(s.tmux_name);
        }
    }

    vr_sessions
        .into_iter()
        .filter(|s| !known_tmux_names.contains(s))
        .collect()
}

/// Quote `s` for safe pasting into a POSIX shell. Names can originate outside
/// the daemon (tmux session names, ids), so anything beyond a conservative safe
/// set is single-quoted with embedded `'` escaped.
fn shell_quote(s: &str) -> String {
    let safe = !s.is_empty()
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '.' | '/' | ':' | '@' | '+' | '=' | ',')
        });
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Check for orphan tmux sessions (named vr-* whose project is no longer in store).
pub async fn check_orphan_sessions(store: &StoreHandle, tmux: &Tmux) -> DoctorCheck {
    let orphans = list_orphan_session_names(store, tmux).await;

    if !orphans.is_empty() {
        DoctorCheck {
            name: "orphan-sessions".to_string(),
            status: DoctorStatus::Warn,
            required: false,
            group: CheckGroup::Diagnostic,
            message: format!("Found {} orphan tmux session(s)", orphans.len()),
            resolved_path: None,
            items: orphans
                .into_iter()
                .map(|name| DoctorItemDto {
                    command: format!("tmux kill-session -t {}", shell_quote(&format!("={name}"))),
                    id: name.clone(),
                    label: name,
                    path: None,
                    action: DoctorAction::Kill,
                })
                .collect(),
            ..Default::default()
        }
    } else {
        DoctorCheck {
            name: "orphan-sessions".to_string(),
            status: DoctorStatus::Ok,
            required: false,
            group: CheckGroup::Diagnostic,
            message: "No orphan tmux sessions".to_string(),
            resolved_path: None,
            ..Default::default()
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum KillOrphanError {
    /// The name is not (or is no longer) in the freshly computed orphan list.
    NotOrphan,
}

/// Kill one orphan tmux session. The orphan list is recomputed first and any
/// name outside it is refused, so this can never become an arbitrary
/// `tmux kill-session`.
pub async fn kill_orphan_session(
    store: &StoreHandle,
    tmux: &Tmux,
    name: &str,
) -> Result<(), KillOrphanError> {
    if !list_orphan_session_names(store, tmux)
        .await
        .iter()
        .any(|n| n == name)
    {
        return Err(KillOrphanError::NotOrphan);
    }
    let tmux = tmux.clone();
    let name = name.to_string();
    let _ = tokio::task::spawn_blocking(move || tmux.kill_session(&name)).await;
    Ok(())
}

/// Check for orphan worktree directories referenced in store but missing from disk.
pub async fn check_orphan_worktrees(store: &StoreHandle, paths: &Paths) -> DoctorCheck {
    let mut items = Vec::new();
    let projects = store.get_all_projects().await;
    for project in projects {
        for wt in project.worktrees {
            let wt_path = paths.worktree_path(&project.id, &wt.id);
            if !Path::new(&wt_path).exists() {
                items.push(DoctorItemDto {
                    command: format!("vst worktree rm {} --yes", shell_quote(&wt.id)),
                    // The project's display name is its id (see `serialize_project`).
                    label: format!("{} / {}", project.id, wt.id),
                    path: Some(wt_path.display().to_string()),
                    id: wt.id,
                    action: DoctorAction::Forget,
                });
            }
        }
    }

    if !items.is_empty() {
        DoctorCheck {
            name: "orphan-worktrees".to_string(),
            status: DoctorStatus::Warn,
            required: false,
            group: CheckGroup::Diagnostic,
            message: format!("{} worktree(s) missing on disk", items.len()),
            resolved_path: None,
            items,
            ..Default::default()
        }
    } else {
        DoctorCheck {
            name: "orphan-worktrees".to_string(),
            status: DoctorStatus::Ok,
            required: false,
            group: CheckGroup::Diagnostic,
            message: "All worktree directories exist".to_string(),
            resolved_path: None,
            ..Default::default()
        }
    }
}

/// Check that `gh` CLI is installed and >= 2.40.
pub async fn check_github_cli() -> DoctorCheck {
    let output = match tokio::time::timeout(
        Duration::from_secs(5),
        tokio::process::Command::new("gh").arg("--version").output(),
    )
    .await
    {
        Ok(Ok(o)) => o,
        _ => {
            return DoctorCheck {
                name: "github-cli".to_string(),
                status: DoctorStatus::Error,
                required: false,
                group: CheckGroup::Feature,
                message: "gh CLI not installed (requires 2.40+)".to_string(),
                resolved_path: None,
                install_hint: Some("https://cli.github.com".to_string()),
                ..Default::default()
            };
        }
    };

    let text = String::from_utf8_lossy(&output.stdout);
    let re = regex::Regex::new(r"(\d+)\.(\d+)").unwrap();
    let caps = re.captures(&text);

    match caps {
        Some(caps) => {
            let major: u32 = caps[1].parse().unwrap_or(0);
            let minor: u32 = caps[2].parse().unwrap_or(0);
            let version_str = format!("{major}.{minor}");

            if (major, minor) >= (2, 40) {
                DoctorCheck {
                    name: "github-cli".to_string(),
                    status: DoctorStatus::Ok,
                    required: false,
                    group: CheckGroup::Feature,
                    message: format!("gh {version_str}"),
                    resolved_path: None,
                    ..Default::default()
                }
            } else {
                DoctorCheck {
                    name: "github-cli".to_string(),
                    status: DoctorStatus::Error,
                    required: false,
                    group: CheckGroup::Feature,
                    message: format!("gh {version_str} found, requires 2.40+"),
                    resolved_path: None,
                    install_hint: Some("https://cli.github.com".to_string()),
                    ..Default::default()
                }
            }
        }
        None => DoctorCheck {
            name: "github-cli".to_string(),
            status: DoctorStatus::Error,
            required: false,
            group: CheckGroup::Feature,
            message: "gh CLI not installed (requires 2.40+)".to_string(),
            resolved_path: None,
            install_hint: Some("https://cli.github.com".to_string()),
            ..Default::default()
        },
    }
}

/// Check GitHub auth status for PR lookups.
///
/// Priority: `GITHUB_TOKEN`/`GH_TOKEN` env var → `gh auth login` accounts.
pub async fn check_github_auth() -> DoctorCheck {
    // First check env token — this path must NOT depend on gh being installed.
    if vst_lifecycle::github_auth::env_generic_token().is_some() {
        return DoctorCheck {
            name: "github-auth".to_string(),
            status: DoctorStatus::Ok,
            required: false,
            group: CheckGroup::Feature,
            message: "PR status active via GITHUB_TOKEN env var".to_string(),
            resolved_path: None,
            ..Default::default()
        };
    }

    // If no env token, gh CLI is required.
    let cli_check = check_github_cli().await;
    if cli_check.status == DoctorStatus::Error {
        return DoctorCheck {
            name: "github-auth".to_string(),
            status: DoctorStatus::Error,
            required: false,
            group: CheckGroup::Feature,
            message: "requires gh CLI (see github-cli check)".to_string(),
            resolved_path: None,
            ..Default::default()
        };
    }

    // Check accounts. A `gh` timeout / exec error is `Transient`, never
    // "Not logged in" — that false positive is what flipped sessions to
    // `no_credentials` when `gh` was merely slow (Decision 8).
    let outcome = match tokio::time::timeout(
        Duration::from_secs(10),
        vst_lifecycle::github_auth::list_accounts_with(std::path::Path::new("gh"), |key: &str| {
            std::env::var(key).ok()
        }),
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(_) => vst_lifecycle::github_auth::AccountsOutcome::Transient(
            "gh auth status timed out".to_string(),
        ),
    };

    github_auth_check_from_outcome(&outcome)
}

/// Pure mapping from a credential resolution to the doctor's `github-auth`
/// check (Decision 8): a transient `gh` failure must read as "couldn't check",
/// not as "Not logged in".
fn github_auth_check_from_outcome(
    outcome: &vst_lifecycle::github_auth::AccountsOutcome,
) -> DoctorCheck {
    use vst_lifecycle::github_auth::AccountsOutcome;

    let failure = |message: String| DoctorCheck {
        name: "github-auth".to_string(),
        status: DoctorStatus::Error,
        required: false,
        group: CheckGroup::Feature,
        message,
        resolved_path: None,
        ..Default::default()
    };

    match outcome {
        AccountsOutcome::Accounts(accounts) => {
            if !accounts.iter().any(|a| a.token.is_some()) {
                return failure("Not logged in — run gh auth login".to_string());
            }
            let logins: Vec<String> = accounts.iter().map(|a| a.login.clone()).collect();
            DoctorCheck {
                name: "github-auth".to_string(),
                status: DoctorStatus::Ok,
                required: false,
                group: CheckGroup::Feature,
                message: format!("Logged in as {}", logins.join(", ")),
                resolved_path: None,
                ..Default::default()
            }
        }
        AccountsOutcome::NoCredentials => failure("Not logged in — run gh auth login".to_string()),
        AccountsOutcome::Transient(message) => failure(format!("gh auth check failed: {message}")),
    }
}

/// Check that `glab` CLI is installed.
pub async fn check_gitlab_cli() -> DoctorCheck {
    let output = match tokio::time::timeout(
        Duration::from_secs(5),
        tokio::process::Command::new("glab")
            .arg("--version")
            .output(),
    )
    .await
    {
        Ok(Ok(o)) if o.status.success() => o,
        _ => {
            return DoctorCheck {
                name: "gitlab-cli".to_string(),
                status: DoctorStatus::Error,
                required: false,
                group: CheckGroup::Feature,
                message: "glab CLI not installed".to_string(),
                resolved_path: None,
                install_hint: Some("https://gitlab.com/gitlab-org/cli".to_string()),
                ..Default::default()
            };
        }
    };
    let text = String::from_utf8_lossy(&output.stdout);
    DoctorCheck {
        name: "gitlab-cli".to_string(),
        status: DoctorStatus::Ok,
        required: false,
        group: CheckGroup::Feature,
        message: text.lines().next().unwrap_or("glab").trim().to_string(),
        resolved_path: None,
        ..Default::default()
    }
}

/// Check GitLab auth — mirrors `check_github_auth`: env token first, then `glab`.
pub async fn check_gitlab_auth() -> DoctorCheck {
    use vst_scm::gitlab::probe::{default_api_base, probe_gitlab_token, ProbeOutcome};

    if let Some(token) = vst_scm::gitlab::auth::env_token() {
        if matches!(
            probe_gitlab_token(&default_api_base(), &token).await,
            ProbeOutcome::Valid
        ) {
            return DoctorCheck {
                name: "gitlab-auth".to_string(),
                status: DoctorStatus::Ok,
                required: false,
                group: CheckGroup::Feature,
                message: "MR status active via GITLAB_TOKEN env var".to_string(),
                resolved_path: None,
                ..Default::default()
            };
        }
    }

    let cli_check = check_gitlab_cli().await;
    if cli_check.status == DoctorStatus::Error {
        return DoctorCheck {
            name: "gitlab-auth".to_string(),
            status: DoctorStatus::Error,
            required: false,
            group: CheckGroup::Feature,
            message: "requires glab CLI (see gitlab-cli check)".to_string(),
            resolved_path: None,
            ..Default::default()
        };
    }

    let outcome = match tokio::time::timeout(
        Duration::from_secs(10),
        vst_scm::gitlab::auth::list_accounts_with(std::path::Path::new("glab"), None),
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(_) => vst_scm::gitlab::auth::AccountsOutcome::Transient(
            "glab auth status timed out".to_string(),
        ),
    };

    match outcome {
        vst_scm::gitlab::auth::AccountsOutcome::Accounts(accounts)
            if accounts.iter().any(|a| a.token.is_some()) =>
        {
            DoctorCheck {
                name: "gitlab-auth".to_string(),
                status: DoctorStatus::Ok,
                required: false,
                group: CheckGroup::Feature,
                message: "GitLab credentials configured".to_string(),
                resolved_path: None,
                ..Default::default()
            }
        }
        vst_scm::gitlab::auth::AccountsOutcome::NoCredentials => DoctorCheck {
            name: "gitlab-auth".to_string(),
            status: DoctorStatus::Error,
            required: false,
            group: CheckGroup::Feature,
            message: "Not logged in — run glab auth login".to_string(),
            resolved_path: None,
            ..Default::default()
        },
        vst_scm::gitlab::auth::AccountsOutcome::Transient(message) => DoctorCheck {
            name: "gitlab-auth".to_string(),
            status: DoctorStatus::Error,
            required: false,
            group: CheckGroup::Feature,
            message: format!("glab auth check failed: {message}"),
            resolved_path: None,
            ..Default::default()
        },
        vst_scm::gitlab::auth::AccountsOutcome::Accounts(_) => DoctorCheck {
            name: "gitlab-auth".to_string(),
            status: DoctorStatus::Error,
            required: false,
            group: CheckGroup::Feature,
            message: "Not logged in — run glab auth login".to_string(),
            resolved_path: None,
            ..Default::default()
        },
    }
}

pub fn resolve_hostname() -> String {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

// A per-check timeout can NEVER itself count as a blocking required
// failure (PRD §1) — it degrades to a soft warning, not a hard block.
pub fn passes(status: DoctorStatus) -> bool {
    matches!(status, DoctorStatus::Ok | DoctorStatus::Timeout)
}

/// SCM forge checks — only one provider is required for PR/MR status.
const FORGE_CHECK_NAMES: &[&str] = &["github-cli", "github-auth", "gitlab-cli", "gitlab-auth"];

/// When `github-auth` or `gitlab-auth` is OK, downgrade other forge Feature checks
/// from `Error` → `Warn` so Doctor shows yellow Warning, not red Missing.
pub fn relax_forge_checks_when_any_auth_ok(checks: &mut [DoctorCheck]) {
    let any_auth_ok = checks.iter().any(|c| {
        matches!(c.name.as_str(), "github-auth" | "gitlab-auth") && c.status == DoctorStatus::Ok
    });
    if !any_auth_ok {
        return;
    }
    for check in checks.iter_mut() {
        if !FORGE_CHECK_NAMES.contains(&check.name.as_str()) {
            continue;
        }
        if check.status == DoctorStatus::Error {
            check.status = DoctorStatus::Warn;
        }
    }
}

pub fn compute_hard_ok(checks: &[DoctorCheck]) -> bool {
    checks
        .iter()
        .filter(|c| c.group == CheckGroup::Required)
        .all(|c| passes(c.status))
}

pub fn compute_ok(checks: &[DoctorCheck]) -> bool {
    compute_hard_ok(checks)
        && checks
            .iter()
            .any(|c| c.group == CheckGroup::AgentCli && c.status == DoctorStatus::Ok)
}

/// `<bin> --version`, bounded to 3s (first line). `Err` = the binary could not be executed at all
/// (missing exec bit, wrong-OS Mach-O/ELF, ...); `Ok(None)` = it ran but printed nothing usable.
async fn acp_adapter_version(bin: &Path) -> Result<Option<String>, String> {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.arg("--version").kill_on_drop(true);
    let out = match tokio::time::timeout(Duration::from_secs(3), cmd.output()).await {
        Err(_) => return Ok(None),
        Ok(Err(e)) => return Err(e.to_string()),
        Ok(Ok(out)) => out,
    };
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty()))
}

/// First `major.minor.patch` triple in `text`.
///
/// Verified against the real `muse --version` output
/// (`Muse Code 1.4.25 (1.4.25-R9361.1)` → `1.4.25`). Pure and manual — no
/// regex, no panics — so an unrecognized format degrades to `None`
/// ("unknown"), never a fake version.
fn parse_muse_version(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let mut nums: Vec<&str> = Vec::new();
            let mut j = i;
            while nums.len() < 3 && j < bytes.len() {
                let start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if start == j {
                    break;
                }
                nums.push(&text[start..j]);
                if nums.len() < 3 {
                    if j < bytes.len() && bytes[j] == b'.' {
                        j += 1;
                    } else {
                        break;
                    }
                }
            }
            if nums.len() == 3 {
                return Some(nums.join("."));
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

/// Muse subscription state as observed through the `muse` CLI itself — the
/// daemon never reads `~/.config/muse/auth.json` or any keychain (Decision 2).
#[derive(Debug, PartialEq, Eq)]
enum MuseAuth {
    /// `muse usage` exited 0 and printed a `Tier:` line; the tier display
    /// name rides along for the Ok message.
    SignedIn { tier: Option<String> },
    /// The probe explicitly reported "not logged in".
    SignedOut,
    /// Anything else (timeout, exec failure, unrecognized output): the state
    /// is unknown, never assumed. The String is the human reason.
    Unknown(String),
}

/// Pure mapping of a finished `muse usage` probe to [`MuseAuth`].
///
/// Observed shapes (host, 2026-12-07): signed in prints
/// `Tier: <name>` / `Window: …` / `Weekly: …` on stdout with exit 0;
/// signed out prints "muse usage: not logged in: run `muse login` first"
/// on stderr with exit 1. Success without a `Tier:` line is `Unknown`, not
/// signed in — a green exit alone is not proof of auth.
fn muse_auth_from_output(exit_ok: bool, stdout: &str, stderr: &str) -> MuseAuth {
    if exit_ok {
        let tier = stdout
            .lines()
            .next()
            .map(str::trim)
            .filter(|l| l.starts_with("Tier:"))
            .map(|l| l.trim_start_matches("Tier:").trim().to_string())
            .filter(|t| !t.is_empty());
        if stdout.lines().any(|l| l.trim_start().starts_with("Tier:")) {
            return MuseAuth::SignedIn { tier };
        }
        return MuseAuth::Unknown("`muse usage` succeeded but printed no Tier: line".to_string());
    }
    let combined = format!("{stdout}\n{stderr}");
    if combined.to_lowercase().contains("not logged in") {
        MuseAuth::SignedOut
    } else {
        MuseAuth::Unknown(
            stderr
                .lines()
                .next()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .unwrap_or("`muse usage` failed with no message")
                .to_string(),
        )
    }
}

/// Pure rendering of the `plugin-muse` row from its three axes. `timed_out`
/// marks a probe timeout, which (like every timed-out check) reads as
/// `Timeout`, never as signed out.
fn muse_check_from_parts(
    resolved_path: Option<String>,
    version: Option<String>,
    auth: MuseAuth,
    timed_out: bool,
) -> DoctorCheck {
    let missing = || DoctorCheck {
        name: "plugin-muse".to_string(),
        status: DoctorStatus::Warn,
        required: false,
        group: CheckGroup::AgentCli,
        message: "muse not found on PATH (plugin unavailable)".to_string(),
        resolved_path: None,
        ..Default::default()
    };
    let Some(path) = resolved_path else {
        return missing();
    };
    let detected = match version {
        Some(v) => format!("muse {v} detected"),
        None => "muse detected (version unknown)".to_string(),
    };
    let (status, message) = match auth {
        MuseAuth::SignedIn { tier } => (
            DoctorStatus::Ok,
            match tier {
                Some(t) => format!("{detected}, signed in ({t})"),
                None => format!("{detected}, signed in"),
            },
        ),
        MuseAuth::SignedOut => (
            DoctorStatus::Warn,
            format!("{detected}, signed out — run `muse login`"),
        ),
        MuseAuth::Unknown(reason) => (
            if timed_out {
                DoctorStatus::Timeout
            } else {
                DoctorStatus::Warn
            },
            format!("{detected}, auth unknown ({reason})"),
        ),
    };
    DoctorCheck {
        name: "plugin-muse".to_string(),
        status,
        required: false,
        group: CheckGroup::AgentCli,
        message,
        resolved_path: Some(path),
        ..Default::default()
    }
}

/// Bounded `muse` probe: `<bin> <args...>`, stdin null, `MUSE_NO_AUTO_UPDATE=1`
/// (the launcher would otherwise write its update-check file beside the
/// binary). `kill_on_drop` so a timeout never leaves the child behind.
async fn muse_probe(
    bin: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<std::process::Output, String> {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .env("MUSE_NO_AUTO_UPDATE", "1")
        .kill_on_drop(true);
    match tokio::time::timeout(timeout, cmd.output()).await {
        Err(_) => Err("timed out".to_string()),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(out)) => Ok(out),
    }
}

/// `plugin-muse` row: detected (PATH presence) × version (`muse --version`,
/// real `Muse Code 1.4.25 (…)` shape) × auth (`muse usage` exit/output, never
/// a credential file). The unknown, unsupported, and signed-out states stay
/// distinct — a
/// missing version or an indecisive probe reads as "unknown", never a fake
/// `0`/blank, and only an explicit "not logged in" reads as signed out.
async fn check_muse_plugin() -> DoctorCheck {
    let path = resolve_bin_path("muse");
    if path.is_none() {
        return muse_check_from_parts(None, None, MuseAuth::Unknown(String::new()), false);
    }
    let bin = path.clone().unwrap_or_else(|| "muse".to_string());

    let mut timed_out = false;
    let mut exec_error: Option<String> = None;
    let version = match muse_probe(&bin, &["--version"], Duration::from_secs(3)).await {
        Ok(out) => parse_muse_version(&String::from_utf8_lossy(&out.stdout)),
        Err(e) => {
            timed_out = e == "timed out";
            if !timed_out {
                exec_error = Some(e);
            }
            None
        }
    };

    let auth = match muse_probe(&bin, &["usage"], Duration::from_secs(5)).await {
        Ok(out) => muse_auth_from_output(
            out.status.success(),
            &String::from_utf8_lossy(&out.stdout),
            &String::from_utf8_lossy(&out.stderr),
        ),
        Err(e) => {
            timed_out = timed_out || e == "timed out";
            if e != "timed out" && exec_error.is_none() {
                exec_error = Some(e.clone());
            }
            MuseAuth::Unknown(format!("`muse usage` {e}"))
        }
    };

    // Present on PATH but neither probe could even spawn it (wrong-OS binary,
    // missing exec bit, …): unsupported on this host — distinct from a binary
    // that runs but reports signed out or unknown auth. Mirrors the
    // `check_acp_adapter` "present but cannot be executed" wording.
    if version.is_none() && matches!(auth, MuseAuth::Unknown(_)) && !timed_out {
        if let Some(e) = exec_error {
            let shown = path.unwrap_or_else(|| bin.clone());
            return DoctorCheck {
                name: "plugin-muse".to_string(),
                status: DoctorStatus::Warn,
                required: false,
                group: CheckGroup::AgentCli,
                message: format!(
                    "muse present at {shown} but cannot be executed ({e}) — unsupported on this host."
                ),
                resolved_path: Some(shown),
                ..Default::default()
            };
        }
    }

    muse_check_from_parts(path, version, auth, timed_out)
}

/// Doctor row for a Rust ACP adapter binary: Ok with its reported
/// `<crate>+upstream.<npm>` version, or Warn when missing. A binary that is
/// present but won't report a version is still Ok-but-annotated — it is
/// "unknown", not "missing".
async fn check_acp_adapter(
    name: &str,
    label: &str,
    bin: Option<std::path::PathBuf>,
) -> DoctorCheck {
    let Some(bin) = bin else {
        return DoctorCheck {
            name: name.to_string(),
            status: DoctorStatus::Warn,
            required: false,
            group: CheckGroup::Feature,
            message: format!("{name} adapter not found — {label} Rich Chat (ACP) will fail."),
            resolved_path: None,
            // The hint table supplies the VST_*_ACP_BIN text.
            ..Default::default()
        };
    };
    let shown = bin.to_string_lossy().to_string();
    let message = match acp_adapter_version(&bin).await {
        Ok(Some(v)) => format!("{name} adapter found at {shown} ({v})"),
        Ok(None) => format!("{name} adapter found at {shown} (version unknown)"),
        Err(e) => {
            return DoctorCheck {
                name: name.to_string(),
                status: DoctorStatus::Warn,
                required: false,
                group: CheckGroup::Feature,
                message: format!(
                    "{name} adapter present at {shown} but cannot be executed ({e}) — {label} Rich Chat (ACP) will fail."
                ),
                resolved_path: Some(shown),
                ..Default::default()
            };
        }
    };
    DoctorCheck {
        name: name.to_string(),
        status: DoctorStatus::Ok,
        required: false,
        group: CheckGroup::Feature,
        message,
        resolved_path: Some(shown),
        ..Default::default()
    }
}

/// Run all doctor health checks.
pub async fn run_doctor(store: &StoreHandle, tmux: &Tmux, paths: &Paths) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();

    // 1. tmux (Required, true)
    checks.push(with_timeout("tmux", CheckGroup::Required, true, check_tmux).await);

    // 2. git version (Required, true)
    checks.push(with_timeout("git", CheckGroup::Required, true, check_git_version).await);

    // 3. daemon-reachable (Required, true)
    checks.push(check_daemon_reachable());

    // 4. Supported CLIs (AgentCli, false). Muse is last in SUPPORTED_CLIS
    // and gets its own detailed check below (detected/version/auth), which is
    // pushed in the same position to keep check order stable.
    for plugin in SUPPORTED_CLIS {
        if plugin == vst_types::CliId::Muse {
            continue;
        }
        let name = match plugin {
            vst_types::CliId::Claude => "claude",
            vst_types::CliId::Cursor => "cursor",
            vst_types::CliId::Opencode => "opencode",
            vst_types::CliId::Agy => "agy",
            vst_types::CliId::Codex => "codex",
            vst_types::CliId::Pi => "pi",
            vst_types::CliId::Omp => "omp",
            vst_types::CliId::Muse => "muse",
            vst_types::CliId::Grok => "grok",
        };
        let check_name = format!("plugin-{name}");
        let name_str = name.to_string();
        checks.push(
            with_timeout(&check_name, CheckGroup::AgentCli, false, move || {
                let path = resolve_bin_path(&name_str);
                if let Some(path) = path {
                    DoctorCheck {
                        name: format!("plugin-{name_str}"),
                        status: DoctorStatus::Ok,
                        required: false,
                        group: CheckGroup::AgentCli,
                        message: format!("{name_str} found on PATH"),
                        resolved_path: Some(path),
                        ..Default::default()
                    }
                } else {
                    DoctorCheck {
                        name: format!("plugin-{name_str}"),
                        status: DoctorStatus::Warn,
                        required: false,
                        group: CheckGroup::AgentCli,
                        message: format!("{name_str} not found on PATH (plugin unavailable)"),
                        resolved_path: None,
                        ..Default::default()
                    }
                }
            })
            .await,
        );
    }

    // 5. plugin-muse (AgentCli, false): detected/version/auth distinctly.
    // Own async check (bounded probes, kill_on_drop) instead of the generic
    // PATH-presence closure above.
    checks.push(check_muse_plugin().await);

    // 6. cloudflared (Optional, false). Located async (PATH + shell PATH +
    // well-known dirs) and probed with a bounded `--version`; the outer budget is
    // the probe's own timeout + 1s, so a hung binary reports its specific
    // `unusable` message instead of losing to this generic timeout.
    checks.push(
        match tokio::time::timeout(
            vst_lifecycle::cloudflared::locate::PROBE_TIMEOUT + Duration::from_secs(1),
            vst_lifecycle::cloudflared::locate::resolve(),
        )
        .await
        {
            Ok(binary) => check_cloudflared_binary(binary),
            Err(_) => DoctorCheck {
                name: "cloudflared".to_string(),
                status: DoctorStatus::Timeout,
                required: false,
                group: CheckGroup::Optional,
                message: "cloudflared timed out".to_string(),
                resolved_path: None,
                ..Default::default()
            },
        },
    );

    // 7. tailscale (Optional, false). Located async (it may probe the user's shell for
    // an alias); bounded by the same 3s budget as every other check.
    checks.push(
        match tokio::time::timeout(
            Duration::from_secs(3),
            vst_lifecycle::tailscale_serve::locate::locate_async(),
        )
        .await
        {
            Ok(located) => check_tailscale_binary(located),
            Err(_) => DoctorCheck {
                name: "tailscale".to_string(),
                status: DoctorStatus::Timeout,
                required: false,
                group: CheckGroup::Optional,
                message: "tailscale timed out after 3s".to_string(),
                resolved_path: None,
                ..Default::default()
            },
        },
    );

    // 8. Rust ACP adapters (`claude-acp`, `codex-acp`; pinned in
    // vendor/rust-acp/pins.toml). Only checked when the matching CLI is
    // installed, so users without it aren't warned. No bun/node involved.
    if resolve_bin_path("claude").is_some() {
        checks.push(
            check_acp_adapter("claude-acp", "Claude", vst_agents::claude::claude_acp_bin()).await,
        );
    }
    if resolve_bin_path("codex").is_some() {
        checks.push(
            check_acp_adapter("codex-acp", "Codex", vst_agents::codex::codex_acp_bin()).await,
        );
    }

    // 8b. omp-bun: the npm/bun-installed `omp` is a `#!/usr/bin/env bun` script, so
    // omp sessions fail to spawn when `bun` is off the daemon PATH (typical for a
    // GUI-launched daemon). Only checked when omp is installed AND needs bun, so
    // users of a native omp build (brew/curl) aren't warned.
    // Blocking `which` + a file read: off the runtime and bounded like every other
    // subprocess-backed check.
    let omp_bun = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::task::spawn_blocking(|| {
            let omp_path = resolve_bin_path("omp")?;
            if !script_needs_bun(Path::new(&omp_path)) {
                return None;
            }
            let bun = resolve_bin_path("bun");
            Some(DoctorCheck {
                name: "omp-bun".to_string(),
                status: if bun.is_some() {
                    DoctorStatus::Ok
                } else {
                    DoctorStatus::Warn
                },
                required: false,
                group: CheckGroup::Feature,
                message: match &bun {
                    Some(p) => format!("bun found at {p} (omp runs under bun)"),
                    None => "bun not found on PATH — omp sessions will fail to start.".to_string(),
                },
                resolved_path: bun,
                ..Default::default()
            })
        }),
    )
    .await;
    if let Ok(Ok(Some(check))) = omp_bun {
        checks.push(check);
    }

    // 9. orphan-sessions (Diagnostic, false)
    checks.push(check_orphan_sessions(store, tmux).await);

    // 10. orphan-worktrees (Diagnostic, false)
    checks.push(check_orphan_worktrees(store, paths).await);

    // 11. github-cli (Feature, false)
    checks.push(check_github_cli().await);

    // 12. github-auth (Feature, false)
    checks.push(check_github_auth().await);

    // 13. gitlab-cli (Feature, false)
    checks.push(check_gitlab_cli().await);

    // 14. gitlab-auth (Feature, false)
    checks.push(check_gitlab_auth().await);

    relax_forge_checks_when_any_auth_ok(&mut checks);

    // Central hint population for all non-Ok checks: `installHint` (host-OS
    // command, back-compat) and the structured `hint`, both from the one table.
    for check in &mut checks {
        if check.status != DoctorStatus::Ok {
            if let Some(hint) =
                vst_types::rest::doctor_hints::hint_for(&check.name, std::env::consts::OS)
            {
                check.install_hint = Some(hint.to_string());
            }
            check.hint = hint_dto(&check.name);
        }
    }

    checks
}

impl From<DoctorStatus> for vst_types::rest::doctor::DoctorCheckStatus {
    fn from(s: DoctorStatus) -> Self {
        match s {
            DoctorStatus::Ok => vst_types::rest::doctor::DoctorCheckStatus::Ok,
            DoctorStatus::Warn => vst_types::rest::doctor::DoctorCheckStatus::Warn,
            DoctorStatus::Error => vst_types::rest::doctor::DoctorCheckStatus::Error,
            DoctorStatus::Timeout => vst_types::rest::doctor::DoctorCheckStatus::Timeout,
        }
    }
}

impl From<CheckGroup> for vst_types::rest::doctor::CheckGroup {
    fn from(g: CheckGroup) -> Self {
        match g {
            CheckGroup::Required => vst_types::rest::doctor::CheckGroup::Required,
            CheckGroup::AgentCli => vst_types::rest::doctor::CheckGroup::AgentCli,
            CheckGroup::Optional => vst_types::rest::doctor::CheckGroup::Optional,
            CheckGroup::Diagnostic => vst_types::rest::doctor::CheckGroup::Diagnostic,
            CheckGroup::Feature => vst_types::rest::doctor::CheckGroup::Feature,
        }
    }
}

impl From<DoctorCheck> for vst_types::rest::doctor::DoctorCheckDto {
    fn from(c: DoctorCheck) -> Self {
        Self {
            name: c.name,
            status: c.status.into(),
            required: c.required,
            group: c.group.into(),
            message: c.message,
            resolved_path: c.resolved_path,
            install_hint: c.install_hint,
            hint: c.hint,
            items: c.items,
        }
    }
}

pub async fn build_report(
    store: &StoreHandle,
    tmux: &Tmux,
    paths: &Paths,
) -> vst_types::rest::doctor::DoctorReport {
    let checks = run_doctor(store, tmux, paths).await;
    let hard_ok = compute_hard_ok(&checks);
    let ok = compute_ok(&checks);
    let forge_auth_ok = checks.iter().any(|c| {
        matches!(c.name.as_str(), "github-auth" | "gitlab-auth") && c.status == DoctorStatus::Ok
    });
    let feature_ok = if forge_auth_ok {
        true
    } else {
        !checks
            .iter()
            .any(|c| c.group == CheckGroup::Feature && c.status == DoctorStatus::Error)
    };
    let wire_checks = checks.into_iter().map(Into::into).collect();

    vst_types::rest::doctor::DoctorReport {
        hard_ok,
        ok,
        feature_ok,
        host_os: std::env::consts::OS.to_string(),
        hostname: resolve_hostname(),
        checked_at: chrono::Utc::now().to_rfc3339(),
        checks: wire_checks,
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn acp_adapter_present_but_not_executable_warns() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("codex-acp");
        std::fs::write(&bin, b"not an executable").unwrap(); // no exec bit
        let c = check_acp_adapter("codex-acp", "Codex", Some(bin)).await;
        assert_eq!(c.status, DoctorStatus::Warn);
        assert!(c.message.contains("cannot be executed"), "{}", c.message);
        assert!(c.resolved_path.is_some());
    }

    #[tokio::test]
    async fn acp_adapter_missing_warns_without_path() {
        let c = check_acp_adapter("claude-acp", "Claude", None).await;
        assert_eq!(c.status, DoctorStatus::Warn);
        assert!(c.resolved_path.is_none());
    }

    use super::*;

    #[test]
    fn github_auth_check_ok_for_logged_in_account() {
        use vst_lifecycle::github_auth::{AccountsOutcome, GithubAccount};
        let outcome = AccountsOutcome::Accounts(vec![GithubAccount {
            login: "alice".into(),
            token: Some("tok".into()),
        }]);
        let check = github_auth_check_from_outcome(&outcome);
        assert_eq!(check.status, DoctorStatus::Ok);
        assert!(check.message.contains("alice"), "{}", check.message);
    }

    #[test]
    fn github_auth_check_not_logged_in_for_clean_zero_logins() {
        use vst_lifecycle::github_auth::AccountsOutcome;
        let check = github_auth_check_from_outcome(&AccountsOutcome::NoCredentials);
        assert_eq!(check.status, DoctorStatus::Error);
        assert!(check.message.contains("Not logged in"), "{}", check.message);
    }

    #[test]
    fn github_auth_check_not_logged_in_when_every_account_lacks_a_token() {
        use vst_lifecycle::github_auth::{AccountsOutcome, GithubAccount};
        let outcome = AccountsOutcome::Accounts(vec![GithubAccount {
            login: "alice".into(),
            token: None,
        }]);
        let check = github_auth_check_from_outcome(&outcome);
        assert_eq!(check.status, DoctorStatus::Error);
        assert!(check.message.contains("Not logged in"), "{}", check.message);
    }

    #[test]
    fn github_auth_check_transient_gh_is_not_not_logged_in() {
        use vst_lifecycle::github_auth::AccountsOutcome;
        let outcome = AccountsOutcome::Transient("`gh auth status` timed out after 5s".to_string());
        let check = github_auth_check_from_outcome(&outcome);
        assert_eq!(check.status, DoctorStatus::Error);
        assert!(check.message.contains("timed out"), "{}", check.message);
        assert!(
            !check.message.contains("Not logged in"),
            "a slow gh must never read as signed out: {}",
            check.message
        );
    }

    // 3.T1
    #[test]
    fn tmux_missing_message_names_the_searched_path() {
        assert_eq!(
            tmux_missing_message("/usr/bin:/bin"),
            "tmux not found on PATH (searched: /usr/bin:/bin)"
        );
    }

    #[test]
    fn check_daemon_reachable_returns_ok_required() {
        let check = check_daemon_reachable();
        assert_eq!(check.status, DoctorStatus::Ok);
        assert!(check.required);
        assert_eq!(check.group, CheckGroup::Required);
    }

    // 3.T2
    #[tokio::test(flavor = "multi_thread")]
    async fn with_timeout_returns_timeout_within_budget() {
        let start = std::time::Instant::now();
        let check = with_timeout("slow-check", CheckGroup::Optional, false, || {
            std::thread::sleep(Duration::from_secs(5));
            DoctorCheck {
                name: "slow-check".to_string(),
                status: DoctorStatus::Ok,
                required: false,
                group: CheckGroup::Optional,
                message: "completed".to_string(),
                resolved_path: None,
                ..Default::default()
            }
        })
        .await;

        let elapsed = start.elapsed();
        assert_eq!(check.status, DoctorStatus::Timeout);
        assert!(
            elapsed < Duration::from_secs(5),
            "Expected timeout before closure's 5s, took {:?}",
            elapsed
        );
        assert_eq!(check.name, "slow-check");
    }

    // 3.T3
    #[test]
    fn check_cloudflared_installed_reports_path_and_version() {
        let check =
            check_cloudflared_binary(vst_types::rest::mobile_auth::CloudflaredBinary::Installed {
                path: "/opt/homebrew/bin/cloudflared".to_string(),
                version: "2025.1.0".to_string(),
            });
        assert_eq!(check.status, DoctorStatus::Ok);
        assert_eq!(check.name, "cloudflared");
        assert!(!check.required);
        assert_eq!(check.group, CheckGroup::Optional);
        assert_eq!(
            check.message,
            "cloudflared 2025.1.0 at /opt/homebrew/bin/cloudflared"
        );
        assert_eq!(
            check.resolved_path.as_deref(),
            Some("/opt/homebrew/bin/cloudflared")
        );
    }

    // 3.T4
    #[test]
    fn check_cloudflared_not_installed_is_an_optional_warning() {
        let check =
            check_cloudflared_binary(vst_types::rest::mobile_auth::CloudflaredBinary::NotInstalled);
        assert_eq!(check.status, DoctorStatus::Warn);
        assert!(!check.required, "cloudflared is optional");
        assert_eq!(check.group, CheckGroup::Optional);
        assert_eq!(check.resolved_path, None);
    }

    #[test]
    fn check_cloudflared_unusable_warns_with_the_error() {
        let check =
            check_cloudflared_binary(vst_types::rest::mobile_auth::CloudflaredBinary::Unusable {
                path: "/usr/local/bin/cloudflared".to_string(),
                error: "Exec format error".to_string(),
            });
        assert_eq!(check.status, DoctorStatus::Warn);
        assert!(
            check.message.contains("Exec format error"),
            "{}",
            check.message
        );
        assert!(
            check.message.contains("/usr/local/bin/cloudflared"),
            "{}",
            check.message
        );
        assert_eq!(
            check.resolved_path.as_deref(),
            Some("/usr/local/bin/cloudflared")
        );
    }

    // 3.T8
    #[test]
    fn script_needs_bun_only_for_a_bun_shebang() {
        let dir = std::env::temp_dir().join(format!("vst-bun-shebang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        assert!(script_needs_bun(&write(
            "a",
            b"#!/usr/bin/env bun\nconsole.log(1)\n"
        )));
        assert!(!script_needs_bun(&write("b", b"#!/usr/bin/env node\n")));
        assert!(!script_needs_bun(&write("c", b"\x7fELF\x02\x01 bun")));
        assert!(!script_needs_bun(&dir.join("missing")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn relax_forge_checks_downgrades_sibling_errors_when_one_auth_ok() {
        let mut checks = vec![
            DoctorCheck {
                name: "github-auth".to_string(),
                status: DoctorStatus::Ok,
                group: CheckGroup::Feature,
                ..Default::default()
            },
            DoctorCheck {
                name: "gitlab-cli".to_string(),
                status: DoctorStatus::Error,
                group: CheckGroup::Feature,
                message: "glab CLI not installed".to_string(),
                ..Default::default()
            },
            DoctorCheck {
                name: "gitlab-auth".to_string(),
                status: DoctorStatus::Error,
                group: CheckGroup::Feature,
                message: "requires glab CLI".to_string(),
                ..Default::default()
            },
        ];
        relax_forge_checks_when_any_auth_ok(&mut checks);
        assert_eq!(checks[0].status, DoctorStatus::Ok);
        assert_eq!(checks[1].status, DoctorStatus::Warn);
        assert_eq!(checks[2].status, DoctorStatus::Warn);
    }

    #[test]
    fn relax_forge_checks_keeps_errors_when_no_auth_ok() {
        let mut checks = vec![
            DoctorCheck {
                name: "github-auth".to_string(),
                status: DoctorStatus::Error,
                group: CheckGroup::Feature,
                ..Default::default()
            },
            DoctorCheck {
                name: "gitlab-auth".to_string(),
                status: DoctorStatus::Error,
                group: CheckGroup::Feature,
                ..Default::default()
            },
        ];
        relax_forge_checks_when_any_auth_ok(&mut checks);
        assert_eq!(checks[0].status, DoctorStatus::Error);
        assert_eq!(checks[1].status, DoctorStatus::Error);
    }

    #[test]
    fn compute_hard_ok_handles_timeout_vs_error() {
        let checks_with_timeout = vec![
            DoctorCheck {
                name: "tmux".to_string(),
                status: DoctorStatus::Ok,
                required: true,
                group: CheckGroup::Required,
                message: "tmux ok".to_string(),
                resolved_path: None,
                ..Default::default()
            },
            DoctorCheck {
                name: "git".to_string(),
                status: DoctorStatus::Ok,
                required: true,
                group: CheckGroup::Required,
                message: "git ok".to_string(),
                resolved_path: None,
                ..Default::default()
            },
            DoctorCheck {
                name: "daemon-reachable".to_string(),
                status: DoctorStatus::Timeout,
                required: true,
                group: CheckGroup::Required,
                message: "timed out".to_string(),
                resolved_path: None,
                ..Default::default()
            },
        ];
        assert!(
            compute_hard_ok(&checks_with_timeout),
            "A Required check with Timeout must not block hard_ok"
        );

        let checks_with_error = vec![
            DoctorCheck {
                name: "tmux".to_string(),
                status: DoctorStatus::Ok,
                required: true,
                group: CheckGroup::Required,
                message: "tmux ok".to_string(),
                resolved_path: None,
                ..Default::default()
            },
            DoctorCheck {
                name: "git".to_string(),
                status: DoctorStatus::Ok,
                required: true,
                group: CheckGroup::Required,
                message: "git ok".to_string(),
                resolved_path: None,
                ..Default::default()
            },
            DoctorCheck {
                name: "daemon-reachable".to_string(),
                status: DoctorStatus::Error,
                required: true,
                group: CheckGroup::Required,
                message: "failed".to_string(),
                resolved_path: None,
                ..Default::default()
            },
        ];
        assert!(
            !compute_hard_ok(&checks_with_error),
            "A Required check with Error must block hard_ok"
        );
    }

    // 5.T4
    #[tokio::test]
    async fn orphan_worktrees_lists_one_forget_item_per_missing_dir() {
        use vst_types::{ProjectRecord, WorktreeRecord};
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::with_home(tmp.path().to_path_buf());
        let store = StoreHandle::open(tmp.path().join("t.db")).unwrap();
        store
            .add_project(ProjectRecord {
                id: "proj".into(),
                absolute_path: "/fake/proj".into(),
                prefix: "pr".into(),
                is_git: true,
                default_branch: Some("main".into()),
                created_at: "2024-01-01T00:00:00.000Z".into(),
                hidden: None,
                direct_sessions: vec![],
                direct_session_seq: None,
                worktrees: vec![WorktreeRecord {
                    id: "pr-1".into(),
                    name: None,
                    branch: "b".into(),
                    branch_is_placeholder: None,
                    base_branch: "main".into(),
                    base_sha: "a".repeat(40),
                    created_at: "2024-01-01T00:00:00.000Z".into(),
                    pinned_at: None,
                    hidden_at: None,
                    sort_order: 0.0,
                    terminal_seq: Some(0),
                    agent_seq: Some(0),
                    lsp_enabled: None,
                    sessions: vec![],
                    open_files: vec![],
                }],
                next_worktree_num: None,
                lsp_enabled: None,
                open_files: vec![],
            })
            .await
            .unwrap();

        let check = check_orphan_worktrees(&store, &paths).await;
        assert_eq!(check.status, DoctorStatus::Warn);
        assert_eq!(check.message, "1 worktree(s) missing on disk");
        assert_eq!(check.items.len(), 1);
        let item = &check.items[0];
        assert_eq!(item.id, "pr-1");
        assert_eq!(item.command, "vst worktree rm pr-1 --yes");
        assert_eq!(item.action, DoctorAction::Forget);
        assert!(item.path.is_some());
    }

    #[test]
    fn shell_quote_handles_spaces_quotes_and_substitution() {
        assert_eq!(shell_quote("vr-abc_1"), "vr-abc_1");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote("$(rm -rf ~)"), "'$(rm -rf ~)'");
        assert_eq!(shell_quote("`x`;y"), "'`x`;y'");
        assert_eq!(shell_quote(""), "''");
    }

    // 3.1 — Muse detected/version/auth stay distinct, never a fake 0.
    #[test]
    fn parse_muse_version_matches_real_version_output() {
        assert_eq!(
            parse_muse_version("Muse Code 1.4.25 (1.4.25-R9361.1)\n"),
            Some("1.4.25".to_string())
        );
        assert_eq!(parse_muse_version(""), None);
        assert_eq!(parse_muse_version("muse: command not found\n"), None);
        // Not a triple — never a fake version.
        assert_eq!(parse_muse_version("Muse Code dev\n"), None);
    }

    #[test]
    fn muse_auth_signed_in_only_on_tier_line() {
        let out = "Tier: Muse Code High Usage\nWindow: 23% used, resets in 2h 14m\n";
        match muse_auth_from_output(true, out, "") {
            MuseAuth::SignedIn { tier } => {
                assert_eq!(tier.as_deref(), Some("Muse Code High Usage"));
            }
            other => panic!("expected SignedIn, got {other:?}"),
        }
        // Green exit without a Tier: line is unknown, never signed in.
        assert!(matches!(
            muse_auth_from_output(true, "ok\n", ""),
            MuseAuth::Unknown(_)
        ));
    }

    #[test]
    fn muse_auth_signed_out_only_on_explicit_not_logged_in() {
        assert_eq!(
            muse_auth_from_output(
                false,
                "",
                "muse usage: not logged in: run `muse login` first\n"
            ),
            MuseAuth::SignedOut
        );
        // A slow/broken probe is unknown, never signed out.
        let unknown = muse_auth_from_output(false, "", "connection reset\n");
        assert!(matches!(unknown, MuseAuth::Unknown(_)));
        assert!(!format!("{unknown:?}").contains("SignedOut"));
    }

    #[test]
    fn muse_check_renders_each_state_distinctly() {
        let path = Some("/home/vst/.local/bin/muse".to_string());
        let signed_in = muse_check_from_parts(
            path.clone(),
            Some("1.4.25".to_string()),
            MuseAuth::SignedIn {
                tier: Some("Muse Code High Usage".to_string()),
            },
            false,
        );
        assert_eq!(signed_in.status, DoctorStatus::Ok);
        assert_eq!(signed_in.name, "plugin-muse");
        assert_eq!(signed_in.group, CheckGroup::AgentCli);
        assert!(!signed_in.required);
        assert!(
            signed_in.message.contains("1.4.25"),
            "{}",
            signed_in.message
        );
        assert!(
            signed_in.message.contains("signed in"),
            "{}",
            signed_in.message
        );

        let signed_out = muse_check_from_parts(
            path.clone(),
            Some("1.4.25".to_string()),
            MuseAuth::SignedOut,
            false,
        );
        assert_eq!(signed_out.status, DoctorStatus::Warn);
        assert!(
            signed_out.message.contains("signed out"),
            "{}",
            signed_out.message
        );
        assert!(
            !signed_out.message.contains("signed in"),
            "{}",
            signed_out.message
        );

        let unknown = muse_check_from_parts(
            path.clone(),
            None,
            MuseAuth::Unknown("`muse usage` timed out".to_string()),
            true,
        );
        assert_eq!(unknown.status, DoctorStatus::Timeout);
        assert!(
            unknown.message.contains("version unknown"),
            "{}",
            unknown.message
        );
        assert!(
            unknown.message.contains("auth unknown"),
            "{}",
            unknown.message
        );

        let missing = muse_check_from_parts(None, None, MuseAuth::Unknown(String::new()), false);
        assert_eq!(missing.status, DoctorStatus::Warn);
        assert_eq!(missing.resolved_path, None);
        assert!(
            missing.message.contains("not found on PATH"),
            "{}",
            missing.message
        );
    }

    #[test]
    fn wire_conversion_keeps_hint_and_items() {
        let check = DoctorCheck {
            name: "orphan-worktrees".to_string(),
            status: DoctorStatus::Warn,
            required: false,
            group: CheckGroup::Diagnostic,
            message: "1 worktree(s) missing on disk".to_string(),
            resolved_path: None,
            install_hint: None,
            hint: hint_dto("orphan-worktrees"),
            items: vec![DoctorItemDto {
                id: "w1".into(),
                label: "p / w1".into(),
                path: None,
                command: "vst worktree rm w1 --yes".into(),
                action: DoctorAction::Forget,
            }],
        };
        let dto: vst_types::rest::doctor::DoctorCheckDto = check.into();
        assert_eq!(dto.items.len(), 1);
        assert_eq!(dto.hint.unwrap().action, Some(DoctorAction::Forget));
    }
}
