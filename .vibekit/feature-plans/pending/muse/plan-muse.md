---
Issue: muse
Branch: feat/muse
Status: Pending
PRD: none (small feature, plan only)
Parent: none
---

<!--
RULES — read before writing or implementing:
1. FORMAT: Bullets, tables, code, diagrams ONLY — no prose paragraphs
2. REQUIREMENTS: One crisp line each — no verbose descriptions
3. CHECKLIST: Mark items [x] as you complete them — this is your persistent todo list
4. READING TIME: Optimize for fast human scanning — if it's hard to skim, rewrite it
-->

# Plan: Add Muse Code as CliId::Muse AgentPlugin

- Scope: 8th harness plugin + registry + UI wire + dev-sandbox vendor + Limits meters (grok rev-1 R1/R2)
- Sandbox: scripts/dev-sandbox.sh up vibe-station --port 7170, credentials mounted, tests inside docker
- Auth: Muse Code uses subscription (not direct API keys)

**Reference files:**
- Core logic: rust/vst-types/src/domain.rs
- Plugin trait: rust/vst-agents/src/plugin.rs
- Registry: rust/vst-agents/src/registry.rs
- Example plugin: rust/vst-agents/src/claude.rs
- Wire: web-ui/src/api/types.ts
- Sandbox: docker-compose.dev.yml
- Entrypoint: scripts/dev-entrypoint.sh
- Sandbox runner: scripts/dev-sandbox.sh

## Problem & Concept

- vibe-station supports 7 harnesses (claude, cursor, opencode, agy, codex, pi, omp) and no Muse path
- Muse Code subscription login has no plugin surface today, so sessions, models, Rich Chat are all absent
- Success: one AgentPlugin makes Muse a first-class CLI with doctor, modes, sandbox, and in-docker spike tests

## Out of Scope

- No PRD for this small feature (confirmed plan-only)
- No account-switching beyond System login unless Muse plugin proves a folder login exists
- No Rich Chat ACP until substrate (native_acp / muse-acp) is proven by a fixture — LIFTED by Phase 5 (`muse acp` serves ACP v1 over stdio; fixture still required before `supports_json` flips)
- No production daemon changes outside dev-sandbox wiring

## Requirements

| # | Requirement |
|---|-------------|
| R1 | `CliId::Muse` is registered and `get_restore_command` returns `None` for a fresh session |
| R2 | Rich Chat turn shows assistant text and a tool row over the existing chat WebSocket — **moved to R15** (Phase 5 governs; this row is not a separate acceptance) |
| R3 | Terminal launch has no task text on argv; the task is a post-launch paste |
| R4 | json→tty seals the watermark; tty→json imports new native history lines via `native_history_importer` when that store exists — **moved to R16** (Phase 5 governs; this row is not a separate acceptance) |
| R5 | Reload resumes the same UUID via `session/load` (json) and `get_restore_command` resume flag (tmux) |
| R6 | A captured subagent notification shows in the tray; with no fixture the tray stays hidden |
| R7 | Doctor `plugin-muse` is Ok when `muse` is on PATH and Warn when it is not |
| R8 | `docs/PLUGINS.md` and `docs/RICH-CHAT-ACP.md` list muse |
| R9 | Mirror wire change (`domain.rs` + `types.ts`) in same commit |
| R10 | Mount Muse subscription credentials from host via `/seed` so docker needs no login |
| R11 | Seed/keep Muse home persistent via `scripts/dev-entrypoint.sh` so in-sandbox login survives recreate |
| R12 | Execute remaining spike tests inside docker only via `docker exec -u vst` |
| R13 | Show Muse System login plan usage and its provider-supplied reset time in Limits |
| R14 | Show a separate pay-as-you-go meter when Muse reports a positive spend cap |
| R15 | Rich Chat turn runs over `muse acp` (ACP v1 stdio): assistant text + tool rows stream over the existing chat WebSocket |
| R16 | tty→json toggle imports new native history lines via `native_history_importer` (muse `session.jsonl` store is readable) |
| R17 | Rich Chat surfaces provider-reported ACP usage via the existing meter surfaces, fail-soft with no fake meter when absent |
| R18 | Node creation accepts an optional `effort` tier (8 tiers); set tiers reach `muse` argv on tmux (`--reasoning-effort`) and the `muse acp` spec (`-c reasoning_effort`); unset means the flag is omitted and the CLI default applies — never a daemon default |
| R19 | Node creation accepts an optional `contributorMode` (`on`/`off`); set values reach `muse` argv on both channels (`--contributor-mode`); unset means the flag is omitted |
| R20 | Invalid tier, invalid contributor value, or either field on a CLI that does not support it is a 4xx hard error at creation — no silent omission |
| R21 | Node creation UI offers the effort tier and contributor-mode selectors; wire types are hand-mirrored in the same commit |

- Source: `parth-bst/vibe-station@feat/grok-build:.vibekit/feature-plans/wip/grok/plan-grok.md` R1–R8 are regular harness features; Muse R1–R8 mirror them verbatim (Grok→Muse); R9–R12 are Muse sandbox specifics
- R13/R14 mirror grok revision-1 R1/R2 (`feat/grok-build:.vibekit/feature-plans/wip/grok/revision-1-plan.md`); rev-1 robustness (partial readings kept, existing surfaces reused, never fake 0) is folded into D13 + Phase 4 verify, not separate requirements
- R17 mirrors grok revision-1 R4–R6 (`feat/grok-build:.vibekit/feature-plans/wip/grok/revision-1-plan.md`): provider-reported context/usage only, fail-soft, no fake meter; no muse ACP context extension is proven, so 5.1 records standard `usage_update` emission and R17 is N/A beyond that until a fixture shows one
- R1 implementation: `rust/vst-types/src/domain.rs` (`CliId::Muse`, `as_str`, `FromStr`) + `rust/vst-agents/src/muse.rs` (`get_restore_command` → `None`)
- R2 implementation: moved to R15 — `muse.rs` ACP fixture (`muse acp` over stdio) streams assistant text + tool row; tmux-only until fixture passes

## Change Map

```
rust/vst-types/src/
  domain.rs              ~ CliId::Muse wire
rust/vst-agents/src/
  muse.rs                + plugin (create_muse_plugin)
  muse_limits.rs         + limits probe (Phase 4)
  registry.rs            ~ resolve_plugin + SUPPORTED_CLIS
  lib.rs                 ~ pub mod muse, muse_limits
rust/vst-routes/src/
  modes.rs               ~ consume CliId parse
rust/vst-daemon/src/
  doctor.rs              ~ plugin-muse arm
web-ui/src/api/
  types.ts               ~ CliId wire union
web-ui/src/lib/
  cliNames.ts            ~ label for muse
  modeIcon.ts            ~ icon for muse
web-ui/src/components/limits/
  limitsModel.ts         ~ muse provider label
docs/
  PLUGINS.md             ~ muse harness row
  RICH-CHAT-ACP.md       ~ tmux-only identity row
dev.Dockerfile           ~ BLOCKED: Meta-internal launcher, Linux host-bin only
docker-compose.dev.yml   ~ /seed/muse-config + /seed/muse-data mounts
scripts/
  dev-entrypoint.sh      ~ persistent Muse home seeding
  dev-sandbox.sh         ~ host-bin overlay + token read
```

| Today | After this plan |
|-------|-----------------|
| CliId has 7 variants, no Muse | CliId has 8 variants including Muse |
| resolve_plugin panics on Muse | resolve_plugin returns Muse plugin via trait object |
| Muse has no daemon plugin | muse.rs owns launch, env, prompt, ready-signal for Muse |
| UI has no Muse mode/label | UI shows Muse in mode + model pickers with icon |
| Dev image has no Muse binary | Linux host-bin provides `muse`; public Dockerfile pin blocked (Meta-internal) |
| Muse login must happen inside docker | Host Muse subscription mounted read-only and seeded writable |
| Tests run on host only | Spike tests run as vst inside container via docker exec |

## Research

- rust/vst-types/src/domain.rs:50 — CliId enum has 7 variants and `as_str`/`FromStr` mirrors wire strings; matches hand-inverse in web-ui/src/api/types.ts per AGENTS.md wire rule
- rust/vst-agents/src/registry.rs:65 — SUPPORTED_CLIS is fixed [CliId; 7] and resolve_plugin matches exhaustively; ingest is one `SUPPORTED_CLIS + match` site
- rust/vst-agents/src/plugin.rs:1 — AgentPlugin is the single extension point; calling code never branches on CliId after resolve_plugin
- rust/vst-agents/src/claude.rs:1 — Required methods (`get_launch_command`, `get_environment`, `get_ready_signal`, `compose_launch_prompt`, `list_models`, `default_channel`); optionals default, so Muse ships minimal first
- docker-compose.dev.yml:154 — Credentials arrive via read-only /seed/* mounts and are seeded writable by dev-entrypoint.sh; no binary is mounted from host on macOS
- dev.Dockerfile:56 — Harnesses are pinned Linux TARGETARCH builds in-image; host binaries overlay only on Linux via dev-sandbox.sh generated overlay
- scripts/dev-entrypoint.sh:106 — Persistent homes keep in-sandbox logins across --force-recreate; Muse needs the same treatment as codex cursor opencode
- scripts/dev-sandbox.sh:296 — Rust binaries build inside rust:*-bookworm; glibc note forbids host cargo output for sandbox mounts
- .vibekit/config.yaml:11 — reviewer gate is llm with max_iterations 2; chain end always stops regardless of gate
- `muse usage --json` shape proven in docker 2026-12-07: `{allowance:{asOfMs,tier,weekly:{resetsAtMs,usedPercent},window:{resetsAtMs,usedPercent}},hint,reason,schemaVersion:1}` — weekly + window windows with provider reset times; NO spend/pay-as-you-go field in schemaVersion 1 (host `usage refresh failed (transient)` was transient)
- rust/vst-agents/src/claude_limits.rs:1 — per-harness probe pattern: vendor-binary probe, tolerant `Value` navigation, failures folded into `LimitsResult.status`, never a fake 0; plugin hook is `get_limits()` (rust/vst-agents/src/plugin.rs:317, default Unsupported)
- web-ui/src/components/limits/limitsModel.ts — shared provider-label owner for meters; LimitsBar/Popup are reused surfaces, never duplicated per harness
- Root cause: Muse absence is not a UI gap, it is a missing CliId + plugin + vendor + credential path; all four must land together

## Spike Findings (performed)

- Host binary: `/home/parth/.local/bin/muse` — bash launcher, `Muse Code 1.4.25 (1.4.25-R9361.1)`, `MUSE_RELEASE_INFO` points at `lookaside.facebook.com` (Meta internal, not a public pinned artifact)
- Subcommands observed: `muse acp` (ACP v1 over stdio), `muse exec` (headless + `--list-models`/`--json`), `muse auth`, `muse usage`, `muse schema`, `muse login/logout`
- Credential: `~/.config/muse/auth.json` (`schema_version`, `providers`) + `settings.json` (`provider: meta`, `model: muse-ember-1.0`); launcher honours `MUSE_AUTH_PATH` else `$HOME/.config/muse/auth.json`; no API key, subscription only
- Models verified on host: `muse exec --list-models` returns `muse-wonder-1.0`, `muse-ember-1.0`, `muse-spark-1.3`, `muse-spark-1.2` with no login prompt
- Bulk state sized: `~/.local/share/muse` 27M (sessions/runtime excluded from seed), `~/.config/muse` 16K (seeded in full)
- Sandbox state: `vibe-station-1-vst-dev-1` (7190) reused for spikes; `vibe-station` 7170 rebuild KILLED (bookworm cargo build done 21:53, then `up --build` stuck rebuilding the 7.5GB dev image — COPY layer invalidated; wrong tool for test spikes, see below)
- Docker test path: `scripts/ci-local.sh` (`Dockerfile.ci`, no COPY, bind-mount + cached volumes, incremental) is the documented docker test route — not `dev-sandbox.sh up --build`, which is interactive-sandbox only
- Fast spike method: `docker cp` launcher + `muse-bin-*` + `.muse-version` + auth into the RUNNING container (no rebuild); launcher resolves payload via `.muse-version` beside itself
- In-docker results (`vibe-station-1-vst-dev-1`, as vst): `muse --version` → `Muse Code 1.4.25`; `exec --list-models` → 4 models (wonder/ember/spark-1.3/spark-1.2), no login prompt; `resume --help` takes UUID/`--last`; `acp --help` serves ACP v1 over stdio; `vst doctor` unchanged (7 harnesses, daemon running)
- Noise: launcher tries to write `.muse-update-checked-at` beside itself (`/usr/local/bin`, root-owned) → set `MUSE_NO_AUTO_UPDATE=1` for clean spike output
- Usage fixture (docker, as vst, 2026-12-07): text `Tier: Muse Code Everyday Usage / Window: 58% used, resets in 2h 48m / Weekly: 22% used, resets in 6d 2h`; JSON `{"allowance":{"asOfMs":1796680556894,"source":"mint","tier":"Muse Code Everyday Usage","weekly":{"resetsAtMs":1797206400000,"usedPercent":22},"window":{"resetsAtMs":1796690669000,"usedPercent":58}},"hint":null,"reason":null,"schemaVersion":1}` — R13 windows + reset times confirmed; R14 spend cap absent (meter stays hidden until a future shape reports one)
- Grok R1/R2: sourced from `parth-bst/vibe-station@feat/grok-build:.vibekit/feature-plans/wip/grok/plan-grok.md` R1 (`CliId::Grok` + `get_restore_command` None) and R2 (Rich Chat assistant text + tool row); consolidated plan reuses that shape as Muse R1/R2, defers `supports_json`/ACP until fixture-proven, with `muse acp` as the Rich Chat candidate to fixture next
- ACP fixture (host, 2026-12-08, notes `/tmp/muse-acp-spike-ember.md`): `muse acp` initialize → `protocolVersion: 1`, `agentCapabilities.loadSession: true`; session/new → UUIDv7 id, on-disk `sessions/<yyyy>/<mm>/<dd>/<uuid>/session.jsonl` same layout as TUI, same `session-index.db` row shape the `muse resume` picker reads; session/load same-connection AND fresh-process both replay history; tool-forcing prompt (read known file) → `tool_call` (kind read, `read_file`, `locations [{path}]`) + `tool_call_update` completed with `rawOutput`, EndTurn; zero `session/request_permission` under default `allowAll` mode; `usage_update` ×4 (`used`/`size` + `_meta.dev.muse.pressure`), no context-style events; run/task `runtime.session` retained frames carry `payload: null` (assistant text/tool results NOT inlined there — importer maps `tool_batch.effect.*` + `runtime.user_intent.*` markers instead); spawn env `MUSE_NO_AUTO_UPDATE=1`, never `--no-session-log` (disables load/resume/list)
- D16 verdict (from the fixture above): IDENTICAL — implement `acp_session_id_is_native() -> true` + `first_turn_session_init` storing the id in `agent_chat_id`; no `capture_native_chat_id`, no `supports_json_to_terminal_resume() -> false`

## Architecture Diagram

```mermaid
flowchart LR
    subgraph Client
        UI[Web UI types.ts] -->|POST /api/modes { cli: "muse" }| API
    end
    subgraph Daemon
        API[routes/modes.rs] -->|resolve_plugin| REG[registry.rs]
        REG --> MUSE[muse.rs plugin]
        MUSE -->|argv+env| PROC[vst-proc spawn]
        MUSE -->|capabilities| UI
    end
    subgraph Sandbox
        C[host ~/.local/bin/muse] -- overlay ro ro -- D[docker-compose.dev.yml /seed/muse-config + /seed/muse-data]
        D --> E[dev-entrypoint.sh persistent cli-home/muse-config + cli-home/muse-data]
    end
```

- Single-module escape does not apply (types + agents + UI + docker)
- No new REST endpoint; existing modes/sessions paths accept `cli: "muse"` after wire mirror

## Design Details

### System Boundaries

| Boundary | Fields + types | Errors | Source of truth |
|----------|----------------|--------|-----------------|
| UI ↔ Daemon modes | `GET /api/modes -> { modes: Mode[], supported_clis: CliId[] }`; `POST /api/modes { cli: "muse" }` | 400 INVALID_CLI for unknown cli; doctor names missing binary | Daemon `SUPPORTED_CLIS` + `resolve_plugin` |
| Daemon ↔ Agent CLI process | `LaunchConfig { cwd: PathBuf, model: Option<String> } -> (argv, env)` | Spawn fails closed when binary missing; no silent fallback | `muse.rs` AgentPlugin methods |
| Sandbox host ↔ Container | `/seed/muse-config -> /home/vst/.config/muse` and `/seed/muse-data -> /home/vst/.local/share/muse` read-only seeds; persistent stores at `cli-home/muse-config`, `cli-home/muse-data` | Missing seed skipped; in-sandbox login fallback; never read Keychain | docker-compose.dev.yml + dev-entrypoint.sh |
| UI ↔ Wire types | `CliId` string union in types.ts mirrors domain.rs | Unknown cli rejected at parse; build fails on mismatch | `rust/vst-types/src/domain.rs` (hand-inverse) |

### Critical User Journeys (CUJs)

#### CUJ 1 — Create Muse session in sandbox

```
User opens New mode dialog in http://localhost:7170
  → Picks Muse Code
  → System calls POST /api/modes { cli: "muse" }
  → Daemon resolves muse plugin, validates binary on PATH
  → User starts session, sees terminal prompt
  → Muse runs with mounted subscription, no login prompt
```

- **Error path:** missing binary → daemon 400 and doctor hint names pinned vendor install; never fake detected
- **Edge case:** expired subscription → signed_out visible state, not silent blank; re-login is in-sandbox or host remount

#### CUJ 2 — Run spike tests inside docker

```
Developer runs docker exec -u vst vibe-station-vst-dev-1 vst doctor
  → Doctor checks Muse binary, auth file, adapters
  → Developer runs docker exec -u vst vibe-station-vst-dev-1 cargo test -p vst-agents
  → Spike probes (list-models, launch, ready-signal) run as vst
  → Results read back on host via docker exec output
```

- **Error path:** root exec uses different tmux socket so tmux ls misses sessions; always `-u vst`
- **Edge case:** port 7170 busy → pick next in 7100-7199; per-worktree volumes isolate state

#### CUJ 3 — Limits meters

```
User opens Limits popup
  → Sees Muse plan window with used percent + provider reset time
  → Sees separate pay-as-you-go meter only when vendor reports a positive spend cap
  → Otherwise no spend meter (failures fold into `LimitsResult.status`, never 0)
```

- **Error path:** usage probe fails → Muse window reads error/unknown, other harnesses unaffected
- **Edge case:** transient failure → last-known reading kept, not blanked

### Data Model

| Entity | Field | Type | Constraints | Notes |
|--------|-------|------|-------------|-------|
| `SessionRecord` | `cli` via mode | `CliId` (existing) | Existing Zod/serde validation | New wire value `muse` only; no new column |
| `ModeRecord` | `cli` | `CliId` (existing) | Existing uniqueness per mode id | Muse modes reuse existing table |
| Container fs | `/home/vst/.config/muse` and `/home/vst/.local/share/muse` | symlinks to cli-home/muse-config, cli-home/muse-data | Persistent volume `vst-dev-data-vibe-station` | Seeded from `/seed/muse-config`, `/seed/muse-data` on each start, then writable |

- **Relationships:** `Mode 1→N SessionRecord` unchanged
- **Migration:** N — no persisted field added or renamed; serde(default) unaffected

### API Contracts

```
GET /api/supported-clis
  Response: { clis: ["claude","cursor","opencode","agy","codex","pi","omp","muse"] }
  Errors: none

POST /api/modes
  Request: { cli: "muse", name: string, context: string, model?: string }
  Response: { mode: ModeRecord }
  Errors: 400 INVALID_CLI, 400 BINARY_NOT_FOUND, 422 on missing context

GET /api/doctor or vst doctor
  Response: plugin-muse Ok when muse on PATH (detected, version, auth) / Warn when not
  Errors: none — unknown/unsupported/signed_out stay distinct
```

### Key Decisions

#### Decision 1: Minimal plugin first, Rich Chat last

- **Decision:** Ship the six required methods (`get_launch_command`, `get_environment`, `get_ready_signal`, `compose_launch_prompt`, `list_models`, `default_channel` = tmux) plus ONLY these optional hooks by exact name: `get_restore_command` (→ `None`), `supports_accounts` (false) + `accounts_unsupported_reason`, `capture_chat_id` + `refresh_chat_id_on_toggle` + `chat_established` (per omp.rs), `get_limits`, `native_history_importer` (`None` + why-not comment); `terminal_delivery` stays default `None`; defer `supports_json`, ACP session methods, `extract_file_effects` override (default stands)
- **Rationale:** Smallest removable Muse slice that proves spawn + doctor + UI before substrate work
- **Where:** `rust/vst-agents/src/muse.rs`, `rust/vst-agents/src/registry.rs`

#### Decision 2: Subscription file, never API key

- **Decision:** Treat Muse auth as subscription login at `~/.config/muse/auth.json` seeded from `/seed/muse-config` (+ `~/.local/share/muse` from `/seed/muse-data`); daemon plugin never reads credential files/keychains — only the `muse` launcher opens them; never inject API key env
- **Rationale:** Muse Code uses subscription; sandbox seed matches dev-sandbox rule and keeps token out of argv/logs
- **Where:** `docker-compose.dev.yml`, `scripts/dev-entrypoint.sh`, `rust/vst-agents/src/muse.rs`

#### Decision 3: Linux host-bin only (Dockerfile pin blocked)

- **Decision:** Linux host binary via generated overlay only when file exists; Dockerfile pinned install stays BLOCKED (Meta-internal launcher); macOS mounts nothing and runs signed-out until vendor ships a public artifact
- **Rationale:** Avoids Mach-O ENOEXEC on macOS and empty-dir shadowing on missing host path; no public checksum to pin
- **Where:** `scripts/dev-sandbox.sh`, `scripts/dev-entrypoint.sh`

#### Decision 6: Regular terminal paste, bounded and silent

- **Decision:** R3 paste goes through stdin buffer only, exact `=name:` target, sanitized 32KB body, only after two consecutive `Ready` reads via `TerminalDeliveryHandle`; `terminal_delivery: None` until the readiness fixture proves it
- **Rationale:** Never answers approvals/trust, one FIFO per session, outcome fires once — see AGENTS.md terminal-delivery safety
- **Where:** `rust/vst-agents/src/muse.rs` (plugin caps only; `delivery.rs` untouched)

#### Decision 7: System login only

- **Decision:** `supports_accounts: false` with `accounts_unsupported_reason` set; no `account_env`, no API-key env, no `merge_account_env` path for muse; System login only
- **Rationale:** Keeps `vst-accounts` single-writer clean and avoids tmux argv key leak
- **Where:** `rust/vst-agents/src/muse.rs`

#### Decision 4: Persistent home for in-sandbox login

- **Decision:** Muse home is persistent (seed_persistent_home) not one-shot container-fs seed
- **Rationale:** Survives --force-recreate that every `dev-sandbox.sh up` does; matches codex/cursor/opencode pattern
- **Where:** `scripts/dev-entrypoint.sh`

#### Decision 5: Wire and display mirrors in same commit

- **Decision:** domain.rs, types.ts, cliNames.ts, modeIcon.ts change together; per AGENTS.md hand-mirrored wire rule
- **Rationale:** Prevents UI/daemon drift that 404s at root instead of 401 on /api
- **Where:** `rust/vst-types/src/domain.rs`, `web-ui/src/api/types.ts`

#### Decision 8: No thread-local staging (grok review #1)

- **Decision:** Effort via `build_spec` args; rules via first prompt block; no `thread_local!` maps (`LaunchConfig` carries no effort field today — launch passes `--model` only; no `-m` short flag exists)
- **Rationale:** Per-session isolation under cached connections and retries — see [review #1](https://github.com/parth-bst/vibe-station/pull/8)
- **Where:** `rust/vst-agents/src/muse.rs`

#### Decision 9: Terminal-started chat id (grok review #2)

- **Decision:** Implement `capture_chat_id`, `refresh_chat_id_on_toggle`, `chat_established` like `omp.rs`; mint id up front if flag exists
- **Rationale:** Restore and tty→json import depend on it — see [review #2](https://github.com/parth-bst/vibe-station/pull/8)
- **Where:** `rust/vst-agents/src/muse.rs`

#### Decision 10: Never edit user config (grok review #4)

- **Decision:** Never rewrite `~/.config/muse/*`; handle trust via flag or dialog, atomically via library if file write is unavoidable
- **Rationale:** AGENTS.md Vendors rule — see [review #4](https://github.com/parth-bst/vibe-station/pull/8)
- **Where:** `rust/vst-agents/src/muse.rs`

#### Decision 11: Hook namespace (grok review #5)

- **Decision:** No shared `.claude/vibe-recorder.sh`; muse-owned hook name or none; guard non-object JSON
- **Rationale:** Prevents clobbering claude recorder — see [review #5](https://github.com/parth-bst/vibe-station/pull/8)
- **Where:** `rust/vst-agents/src/muse.rs`

#### Decision 12: Channel parity (grok reviews #6–#9)

- **Decision:** System-prompt semantics identical across channels; isolation flag if shared mode exists; importer tail-line safe; docs + `vst-cli` doctor binary list updated
- **Rationale:** Avoids grok review 6–9 repeats — see [review #6](https://github.com/parth-bst/vibe-station/pull/8)
- **Where:** `rust/vst-agents/src/muse.rs`, `docs/PLUGINS.md`, `docs/RICH-CHAT-ACP.md`

#### Decision 13: Limits via get_limits probe (grok rev-1 R1/R2)

- **Decision:** Implement `get_limits()` for Muse backed by a `muse usage --json` probe parsed in a new `muse_limits.rs` as `interpret_muse_response(Value) -> LimitsResult` (pure, tolerant `Value` navigation; failures fold into `LimitsResult.status`, never a fake 0); reuse the existing scheduler + `LimitsBar`/`LimitsPopup` via `limitsModel.ts` provider label; pay-as-you-go window only on a positive reported cap (absent in schemaVersion 1 — parser tolerates its future appearance)
- **Rationale:** Mirrors grok rev-1 R1/R2 plus its robustness (partial readings kept, surfaces reused); shape proven in docker (weekly+window windows, no spend field), so Phase 4 converts the recorded fixture into the parser
- **Where:** `rust/vst-agents/src/muse_limits.rs` (new), `rust/vst-agents/src/muse.rs`, `web-ui/src/components/limits/limitsModel.ts`

#### Decision 14: Native `muse acp`, no adapter crate

- **Decision:** Drive Rich Chat by spawning `muse acp` directly (omp precedent: `omp.rs:589` builds `AcpLaunchSpec { command: "omp", args: ["acp", ...] }`), NOT a new `vst-*-acp` leaf crate — claude/codex need Rust-port adapters only because their CLIs do not speak ACP; muse does
- **Rationale:** One owner (`muse.rs` build_spec closure), zero new crates, zero new `vst-agents` dep edges — see AGENTS.md arch invariant
- **Where:** `rust/vst-agents/src/muse.rs` (`run_turn`, `muse_acp_spec`)

#### Decision 15: Fixture-gated `supports_json`, default channel stays Tmux

- **Decision:** `supports_json()` flips to `true` only with a passing live `muse acp` fixture (initialize → session/new → prompt → EndTurn, `#[ignore]` + `VST_MUSE_LIVE=1`-gated per 5.5); `default_channel()` stays `Tmux` (agy precedent: agy defaults Tmux while `supports_json` is true); UI needs no change (`supported-clis` already advertises per-plugin `supports_json`, `modes.rs:477`)
- **Rationale:** Terminal paste path is proven, ACP is new — new modes default to the proven channel; toggle offers Rich Chat once the fixture passes
- **Where:** `rust/vst-agents/src/muse.rs`, `rust/vst-agents/tests/muse_acp_live.rs` (new ignored test) or docker spike log; existing `rust/vst-agents/tests/acp_live.rs` is a transport-only gating precedent (`#[ignore]` + `VST_ACP_LIVE_TESTS`), not a `run_turn` pattern

#### Decision 16: Identity strategy decided by fixture, not by choice

- **Decision:** Run the fixture, compare the ACP `session/new` id against `muse resume <uuid>` ids: equal ⇒ `identical` — implement `acp_session_id_is_native() -> true` AND `first_turn_session_init` storing that id in `agent_chat_id` (omp/agy precedent: in this branch the ACP id *is* the native id, so storing it is required); divergent ⇒ `unavailable` — implement `capture_native_chat_id` (cursor precedent) + `supports_json_to_terminal_resume() -> false`, and never store an ACP id in `agentChatId` as the native id when the two diverge
- **Rationale:** AGENTS.md two-identities model — the coincidence is a per-CLI fact proven by fixture, never assumed
- **Where:** `rust/vst-agents/src/muse.rs`, `docs/RICH-CHAT-ACP.md` (muse row updated from "fixture pending")

#### Decision 17: Skills + steering off until proven — RESOLVED 2026-12-21: unsupported

- **Outcome:** live Docker probe (`live_muse_acp_mid_turn_steering_probe`, `muse` 1.5.1) finds `muse acp` neither advertises `_meta.steering.supported` nor honors a forced mid-turn `_session/steering` (`Unsupported`, steered token absent from final text). The daemon correctly queues mid-turn follow-ups; `supports_mid_turn_steering()` stays default `false` and the §7 table gains the muse "Not supported" row. No further fixture needed unless a newer CLI advertises it.

- **Decision:** Implement `format_skill_directive` (claude export reused, omp precedent `omp.rs:572`) so skill invocations format; leave `supports_mid_turn_steering` default `false`, `task_observations`/`acp_ext_notification_event` default (tray stays hidden), `extract_file_effects` default (ACP-generic + shell parser stand) until a fixture proves otherwise
- **Rationale:** Smallest Rich Chat slice — tray/steering are separate fixtures, not this phase
- **Where:** `rust/vst-agents/src/muse.rs`

#### Decision 18: History importer from the proven session store

- **Decision:** Implement `native_history_importer` over `~/.local/share/muse/sessions/**/<uuid>/session.jsonl` (same user-turn markers `muse.rs` already parses: `top_level_turn.run_origin`, `runtime.user_intent.*`), so tty→json toggle reports `historyImported: true` when new lines import — and `historyImported: false` when the file is missing/corrupt or holds nothing new (5.4)
- **Rationale:** AGENTS.md prefers importing history for every harness; user-turn markers are proven readable by `capture_chat_id` — assistant/tool payload mapping is proven separately by the 5.1 fixture before 5.4 relies on it
- **Where:** `rust/vst-agents/src/muse_import.rs` (new, omp `omp_import.rs` precedent), `rust/vst-agents/src/muse.rs`

#### Decision 19: Effort reaches the ACP host via `-c reasoning_effort`, never a daemon default

- **Decision:** tmux launch appends `--reasoning-effort <tier>`; ACP spec appends `-c reasoning_effort="<tier>"` (host-level setting, fixture-proven: unknown keys refuse the run, `reasoning_effort` runs; `session/new` configOptions carry only `mode`/`model`, so no per-session knob exists); unset omits the flag entirely and the CLI default applies — the daemon never substitutes a tier
- **Rationale:** `-c` is the only ACP-side effort surface; omitting is the documented "configured default" and is not a fallback
- **Where:** `rust/vst-agents/src/muse.rs` (`get_launch_command`, `muse_acp_spec`)

#### Decision 20: Create-only fields; unsupported CLI or bad value is a 4xx

- **Decision:** `effort`/`contributorMode` are `POST /modes` create fields (no `PUT` surface in this phase); validation at creation: tier ∈ 8, contributor ∈ `on|off`, and either field on a non-muse CLI ⇒ `ModeRouteError::validation` (4xx); stored on `Mode` as `Option` + serde default (AGENTS.md persisted rule)
- **Rationale:** No silent omission on unsupported CLIs (AGENTS.md: "unknown/unsupported/signed out are distinct visible states"); create-only keeps the surface minimal
- **Where:** `rust/vst-types/src/rest/{shared,modes}.rs`, `rust/vst-routes/src/modes.rs`

#### Decision 21: `contributorMode` rides argv on both channels (no ACP knob gap)

- **Decision:** `muse acp` accepts `--contributor-mode` natively (fixture-checked help), so both channels take `--contributor-mode <on|off>`; the `on` discount/data-sharing semantics are the vendor's, shown verbatim in the UI
- **Rationale:** Only effort has an ACP knob gap (D19); contributor mode has none
- **Where:** `rust/vst-agents/src/muse.rs`, `web-ui` selector copy

## Review (implementation, separate reviewer subagent)

- VERDICT: CLEAN — all invariants checked against the built code (argv hygiene, no credential/config access, no guessed sentinel, System-only accounts, mirrored wire strings, fail-closed model list, validated chat ids only, NoData-never-0 limits, exhaustive CliId matches); one non-blocking nit (no brand SVG yet, `◈` fallback documented in test)

## Risks / Open Questions

| # | Question | Notes |
|---|----------|-------|
| 1 | Exact Muse binary name and Linux artifact URL? | **Answered:** `~/.local/bin/muse` bash launcher, version 1.4.25; `lookaside.facebook.com` is Meta-internal — Linux host-bin mount only, no public Dockerfile pin |
| 2 | Where does Muse subscription live on Linux host? | **Answered:** `~/.config/muse/auth.json` (+ `settings.json`, `trust.json`); launcher honours `MUSE_AUTH_PATH` |
| 3 | Does Muse speak ACP or stream-json for Rich Chat? | **Answered:** `muse acp` serves ACP v1 over stdio; start tmux-only, fixture `acp` before enabling json; `exec --list-models` verified (4 models) |
| 4 | Does Muse need tmux_key_safe launch for key file? | **Answered:** No — file auth needs no env; keep env empty unless docker spike proves otherwise |

## Implementation Phases

### Phase 1 — Spikes and sandbox standup (docker only)

- [x] **1.1** Discover Muse binary/auth on host (Meta-internal launcher, no public pin — Linux host-bin only)
- [x] **1.2** Mount host Muse subscription read-only at `/seed/muse-config` + `/seed/muse-data`; persistent homes in `scripts/dev-entrypoint.sh`
- [x] **1.3** Add Linux host-bin overlay for Muse in `scripts/dev-sandbox.sh` when host binary exists
- [x] **1.4** Spikes run in existing `vibe-station-1-vst-dev-1` (7190) via `docker cp` seeding — no rebuild; 7170 rebuild killed (wrong tool for spikes)
- [x] **1.5** Docker-only spikes in `vibe-station-1-vst-dev-1`: `muse --version` (1.4.25), `muse --help`, `muse resume --help` (UUID/`--last`), `muse exec --list-models` (4 models), `muse acp --help` (ACP v1), auth-presence probe

**Verify phase 1:**
- [x] **1.T1** Integration — `vibe-station-1-vst-dev-1` up 46h on 7190; daemon healthy per `vst doctor`
- [x] **1.T2** Integration — `/home/vst/.config/muse` holds `auth.json`/`settings.json`/`trust.json` (vst-owned); `muse --version` + `exec --list-models` need no login prompt
- [x] **1.T3** Regression — `vst doctor` lists claude/cursor/opencode/agy/codex/pi/omp unchanged, daemon running

### Phase 2 — Daemon plugin + wire

- [x] **2.1** Add `CliId::Muse` in rust/vst-types/src/domain.rs (`as_str`, `FromStr`); bump SUPPORTED_CLIS to 8 in rust/vst-agents/src/registry.rs (+ `NormalizedEventProvider::Muse` arms in the four exhaustive provider matches)
- [x] **2.2** Create rust/vst-agents/src/muse.rs with required methods; register in lib.rs and resolve_plugin
- [x] **2.3** Mirror wire in web-ui/src/api/types.ts (`NormalizedEventProvider` union += `'muse'` — `CliId` is a dynamic string from `/supported-clis`, no static union); add label in web-ui/src/lib/cliNames.ts and icon in web-ui/src/lib/modeIcon.ts
- [x] **2.4** Add muse plugin tests in rust/vst-agents/tests/registry_plugins.rs (json-default invariant, parse, resolve) + modes route tests in modes_and_open.rs

**Verify phase 2:**
- [x] **2.T1** Unit — `rust/vst-agents/tests/registry_plugins.rs::muse_*`: `resolve_plugin(Muse)` non-panicking; `CliId::from_str("muse")` round-trips; json-default invariant holds (106 passed, orchestrator re-ran)
- [x] **2.T2** Unit — `registry_plugins.rs::muse_*`: `get_launch_command` argv carries no task text; `get_environment` empty for a temp cwd (orchestrator re-ran)
- [x] **2.T3** Integration — `rust/vst-routes/tests/modes_and_open.rs::muse_*`: `POST /api/modes { cli: "muse" }` 200; `GET /api/supported-clis` contains muse (22 passed, orchestrator re-ran; `cargo check --workspace --all-targets` clean incl. new `doctor.rs` arm)

### Phase 3 — In-docker spike tests + doctor + UI check

- [x] **3.1** Extend doctor to report Muse detected/version/auth distinctly (unknown/unsupported/signed_out) without fake 0 (unit-verified; in-docker `vst doctor` E2E in 3.T1 pending sandbox rebuild)
- [x] **3.2** Run full spike suite inside docker only: `docker exec -u vst ... cargo test -p vst-agents -p vst-types`, `docker exec -u vst ... vst doctor` — verified 2026-12-21: full `vst-agents`/`vst-types`/`vst-routes` suites green in CI Docker image (equivalent env; dev container has no repo mount so it cannot run cargo); `vst doctor` run in dev sandbox (`vibe-station-vst-dev-1`): all CLIs on PATH incl. muse, daemon running
- [x] **3.3** Drive one tmux Muse session end-to-end in http://localhost:7170 and verify ready-signal/prompt appears — verified 2026-12-21 in dev sandbox: bare `muse --model muse-spark-1.3` in tmux renders the TUI input prompt (`❯`, footer `muse-spark-1.3 · medium · /app · YOLO`). FINDING: first launch in a workspace stops at a "Do you trust this workspace?" gate — the post-launch task paste would land in that dialog, not the prompt; sibling AO passes `--trust-workspace` (per-run, no config write, D10-compliant). Recommend a follow-up decision: add `--trust-workspace` to muse launch/restore argv.
- [ ] **3.4** Screenshot Muse mode picker + session at .vibekit/feature-plans/pending/muse/screenshots/
- [x] **3.5** web-ui leftovers: `web-ui/src/api/mock.ts` `getSupportedClis`/model-list muse entries (+ `mockAccounts.ts` CAPABILITIES, agy precedent); `ModeIcon.tsx` fallback glyph pinned by test (ICONS/brand SVG still missing — no asset invented); daemon icon-acceptance test (modes create with icon `muse` green)

**Verify phase 3:**
- [x] **3.T1** Integration — `vst doctor` (`rust/vst-daemon/src/doctor.rs` `plugin-muse` arm): Muse detected with real version and auth state — verified 2026-12-21 in sandbox web UI (Settings → Doctor, All filter): `plugin-muse | muse 1.5.1 detected, signed in (Muse Code High Usage) | /usr/local/bin/muse`, Ok. (Panel defaults to Needs-attention filter, which hides the Ok row — switch to All 20.)
- [ ] **3.T2** Integration (manual, New mode dialog) — Muse session: prompt renders; no double-input or ghost stream after fullscreen toggle
- [ ] **3.T3** Regression (manual) — claude flow: existing claude session still launches and Rich Chat path unchanged
- [x] **3.T4** Unit — mock/model-list tests pass (vitest 140 incl. mock 82 + ModeIcon; modes 22 green, orchestrator re-ran); fallback glyph pinned by test

### Phase 4 — Limits meters (grok rev-1 R1/R2)

- 4.1 gates 4.2/4.3 — no parser or meter contract is fixed before the shape fixture exists; D13/CUJ 3 meter fields stay conditional until 4.1 lands
- [x] **4.1** Spike `muse usage` output shape (flags? `--json`?) + spend-cap presence + reset-time field, in docker as vst; record fixture or document transient-failure cause
- [x] **4.2** New `rust/vst-agents/src/muse_limits.rs`: pure tolerant parser → plan window + reset time (weekly `weekly`, window `window`, cadence None + absolute resetsAt); wire `get_limits()` in `muse.rs`; export in `lib.rs`
- [x] **4.3** `limitsModel.ts` provider label for muse (`harnessLabel` → "Muse Code" + test); pay-as-you-go window only on positive reported cap; reuse LimitsBar/Popup, no new surfaces

**Verify phase 4:**
- [x] **4.T1** Spike — usage shape captured as fixture (or transient cause documented); spend-cap presence boolean recorded
- [x] **4.T2** Unit — `rust/vst-agents/tests/limits_probes.rs::muse_*`: plan window + reset time from fixture; unknown/empty shape → NoData/Error, never 0 (25 passed incl. override test, orchestrator re-ran)
- [ ] **4.T3** Integration — Limits popup shows Muse plan window + reset time; spend meter appears only with positive cap
- [x] **4.T4** Regression — claude/codex/agy meters unchanged (full vst-agents + vst-types suites green, orchestrator re-ran)

### Phase 5 — Rich Chat via `muse acp` (R15–R17, D14–D18)

- [x] **5.1** Live fixture first (docker, as vst, subscription login): `muse acp` initialize → session/new → one tool-forcing prompt (read a known file, e.g. `Cargo.toml` in cwd) → EndTurn; record sessionId shape, `session/load` support, standard `usage_update` emission (R17: pair present/absent), `session/request_permission` behaviour for the tool call, assistant/tool payload types in the resulting `session.jsonl`, and whether the ACP id equals a `muse resume <uuid>` id (D16 verdict: `identical` vs `unavailable`); fixture hygiene: synthetic/sanitized fixture only, session ids recorded as shapes not real ids, no account values or raw vendor output in logs/fixtures — **done on host** (`/tmp/muse-acp-spike-ember.md`): UUIDv7 id, `session/load` replays history from a fresh process, `usage_update` present (4×), **zero** permission requests (unattended under `allowAll`), `session.jsonl` payload types recorded; **D16 = IDENTICAL** (ACP id = disk dir = indexed store id = resume id)
- [x] **5.2** `muse.rs`: `muse_acp_spec` (`command: "muse"`, `args: ["acp"]` + `--model <id>` when set — position after `acp` per 5.T1, D14) + `run_turn` via `run_turn_acp` with `provider: NormalizedEventProvider::Muse`, `first_turn_session_init` per D16, `build_prompt_blocks` delivering the system prompt as a prompt block (Decision 12 channel parity: same system-prompt semantics as the terminal paste, never a config file), resume-id selection `acp_session_id` else `agent_chat_id` (connection layer's `pick_prior_session_id`; no store-linking needed — ACP sessions are born in the default store), spawn env incl. `MUSE_NO_AUTO_UPDATE=1` (keeps update notices off the JSON-RPC stdout) and no credential/API-key vars (D2), permission handling proven by 5.1 for unattended tool turns (never answer an approval the fixture does not prove safe) + `supports_acp() -> true` + `format_skill_directive` reuse (D17)
- [x] **5.3** Flip `supports_json() -> true` ONLY on the 5.1 fixture; implement the D16 identity verdict (`identical`: `acp_session_id_is_native() -> true` + `first_turn_session_init` stores the id in `agent_chat_id`; xor `unavailable`: `capture_native_chat_id` + `supports_json_to_terminal_resume() -> false` and no ACP id stored as native); default channel stays Tmux (D15); update `docs/RICH-CHAT-ACP.md` muse row + `docs/PLUGINS.md` row — **D16 = IDENTICAL** per 5.1, `capture_native_chat_id` deliberately absent
- [x] **5.4** New `muse_import.rs`: `NativeHistoryImporter` over `session.jsonl` (D18) — locate via the existing `validated_stored_id`/`find_muse_session_file` path in `muse.rs` (confined, no symlink following; no fresh `sessions/**` walk), watermark = decimal 1-based line count, assistant/tool payload mapping as proven by the 5.1 fixture, partial final line (no trailing newline) left for the next import, bounds: skip files >512 MB and lines >8 MB (omp importer precedent), rewind: explicit N/A unless the 5.1 fixture shows rewind markers in `session.jsonl` (then supersede per that marker shape before landing); wire `native_history_importer()`; seal on json→tty via `current_cursor()` (returns the line count when the file exists, else `None`); import on tty→json via `import()` — missing/corrupt file ⇒ empty events + unchanged watermark (`next_watermark` = incoming watermark or `""`), `None` belongs only to `current_cursor()`; import-once semantics (watermark advance, no dupes on repeat import)
- [x] **5.5** Ignored + env-gated live test (`VST_MUSE_LIVE=1`, `tests/muse_acp_live.rs`; `tests/acp_live.rs` is the transport-only gating precedent): initialize → session/new → tool-forcing prompt (read a known file) → EndTurn; asserts assistant text AND at least one tool row unconditionally — a missing tool row is a phase blocker, not a pass; fixture hygiene as 5.1 (synthetic/sanitized, id shapes only, no account values in logs) — **passes live** (1 passed, ~8 s, real subscription auth; asserts EndTurn + file echo + ≥1 tool call + `session/load` of the ACP id)
- [ ] **5.6** Manual E2E in sandbox, branch-conditional on the D16 verdict: Rich Chat send shows text + tool row (R15); tty→json imports terminal turns once (R16); reload resumes the same conversation in json via `session/load` and in tmux via `get_restore_command`, EXCEPT a json→tty toggle under the `unavailable` verdict starts fresh by design (`supports_json_to_terminal_resume() -> false`) and that fresh start — not a resume — is the expected result; tray stays hidden (R6 parity, no fixture → no tray); context meter shows the provider pair only when 5.1 recorded a `usage_update`, otherwise no meter and Chat stays usable (R17)

**Verify phase 5:**
- [x] **5.T1** Unit — `muse_acp_spec` args equal `["acp"]` (+ `["--model", "<id>"]` after `acp` when set), `command == "muse"`, cwd passthrough; spawn env contains `MUSE_NO_AUTO_UPDATE=1` and no credential/API-key vars; no settings/config flags on argv (D8/D10) — verified 2026-12-21 (`cargo test -p vst-agents --lib muse`: 21 passed, incl. in-module spec asserts bare/model/empty + effort/contributor exact flags)
- [x] **5.T2** Integration — 5.1 fixture passes live (initialize → session/new → tool-forcing prompt → EndTurn with a tool row); D16 verdict + `usage_update` presence + `request_permission` behaviour recorded in plan before 5.3 flips anything — covered by 5.1 (host fixture, D16 identical) + 5.5 (live `muse_acp_live`, 1 passed ~8s, real auth)
- [x] **5.T3** Unit — importer fixture yields user + assistant turns, re-import with returned watermark yields zero new events, a partial final line is not consumed, missing file yields empty events + unchanged watermark from `import()` and `None` only from `current_cursor()` — verified 2026-12-21 (10 `muse_import::tests` green inside the 21-passed lib run)
- [x] **5.T4** Integration — `cargo test -p vst-agents --test registry_plugins` + `modes_and_open` green with `supports_json() == true` (channel-fallback matrix in `modes.rs:183-208` still holds: Tmux default unaffected) — verified 2026-12-21: registry half green on host AND Docker CI image (12 passed both); `modes_and_open` muse half green in Docker CI image (4 passed)
- [x] **5.T5** Regression — full `vst-agents` + `vst-types` suites green; `cargo check --workspace --all-targets` clean — verified 2026-12-21 in Docker CI image: check clean, vst-types all green, vst-agents full green, vst-routes full green except one flaky `worktrees` binary failure with zero failing-test detail, green on immediate rerun (56 passed)
- [ ] **5.T6** Manual — 5.6 E2E boxes checked branch-conditionally (Rich Chat, toggle both ways, reload resumes in-channel; json→tty under `unavailable` starts fresh as the expected result; tray hidden)

### Phase 6 — Effort + contributor-mode selection at node creation (R18–R21, D19–D21)

- [x] **6.1** Wire: `CreateModeBody` gains optional `effort` + `contributorMode`; `Mode` (persisted) gains the same as `Option` + serde default; `web-ui/src/api/types.ts` mirrors (`Mode`, `CreateModeBody`); `modes.rs` validates (tier ∈ 8, contributor ∈ `on|off`, non-muse ⇒ 4xx) and stores
- [x] **6.2** Plugin plumbing: `LaunchConfig` + `TurnContext` gain `effort` / `contributor_mode` (`Option<String>`, boundary-validated); spawn sites pass them from the stored `Mode`; `muse.rs` emits `--reasoning-effort <tier>` + `--contributor-mode <on|off>` on tmux argv and `-c reasoning_effort="<tier>"` + `--contributor-mode <on|off>` on the ACP spec; unset omits every flag; any other plugin errors (never defaults)
- [x] **6.3** UI: `NewModeDialog` gains effort tier + contributor-mode selectors (shown for muse); selection sends the fields; wire `createMode` plumbing + tests
- [x] **6.4** Grep the whole diff for defaulting (`unwrap_or` tiers, `Default` effort, silent `None` on set values) — zero hits (remaining `effort: None` sites audited: deleted-mode fallback, internal fallback modes, `vst-cli` not exposing the flags yet, test scaffolding)

**Verify phase 6:**
- [x] **6.T1** Unit — `muse_acp_spec` / `get_launch_command` argv asserts exact flag forms for set tiers (+ model/contributor), and flag absence when unset
- [x] **6.T2** Integration — `POST /modes` with invalid tier / contributor value / effort-on-other-CLI returns 400; valid muse create stores both fields (round-trip via `GET /modes`)
- [x] **6.T3** Regression — `cargo check --workspace --all-targets` clean; full `vst-agents` + `vst-types` + `vst-routes` suites green (channel-fallback matrix unaffected; existing creates without the fields behave as before) — `vst-routes` `lsp_failure_routes` fails only on missing `rg` on this host (environmental, pre-existing)
- [ ] **5.T7** Integration — R17: when 5.1 recorded a standard `usage_update`, the existing context meter shows the provider pair after establishment and after a completed turn (measured zero included); when absent, no meter is shown, no fake 0 is published, and Chat remains usable

## Files & Phase Impact

| File | Status | Phase | Description / Contract Change |
|------|--------|-------|-------------------------------|
| `rust/vst-types/src/domain.rs` | **Modified** | 2.1 | Contract: `CliId::Muse` + `as_str="muse"` |
| `rust/vst-agents/src/muse.rs` | **New** | 2.2+4.2 | Contract: `create_muse_plugin() -> MusePlugin`, six required methods (4.2 adds `get_limits` wiring); list-models keeps only `muse-`-prefixed ids (review fix) · Owns: nothing (pure spawn spec) |
| `rust/vst-agents/src/registry.rs` | **Modified** | 2.1 | Contract: `SUPPORTED_CLIS [CliId; 8]`, `resolve_plugin(Muse)` |
| `rust/vst-agents/src/json_agent_chat.rs` | **Modified** | 2.1 | `NormalizedEventProvider::Muse` arms (exhaustive provider matches) |
| `rust/vst-agents/src/acp_run_turn.rs` | **Modified** | 2.1 | `NormalizedEventProvider::Muse` arm (exhaustive match) |
| `rust/vst-agents/src/json_agent_session/mod.rs` | **Modified** | 2.1 | `NormalizedEventProvider::Muse` arm (exhaustive match) |
| `rust/vst-agents/src/lib.rs` | **Modified** | 2.2+4.2 | Contract: `pub mod muse` (+ `pub mod muse_limits` in 4.2) |
| `rust/vst-agents/src/muse_limits.rs` | **New** | 4.2 | Contract: pure parse `interpret_muse_response(Value) -> LimitsResult` · Owns: nothing (pure) |
| `rust/vst-agents/src/json_agent_session/provider_names.rs` | **New** | 2.4 | `provider_str` extracted from `mod.rs` (repo gate: no file >2000 lines; was 2001 after 2.1 arm) |
| `rust/vst-agents/tests/limits_probes.rs` | **Modified** | 4.2 | Muse parser fixture tests (verify 4.T2) |
| `web-ui/src/components/limits/limitsModel.ts` | **Modified** | 4.3 | Provider label for muse; existing Bar/Popup reused |
| `rust/vst-agents/tests/registry_plugins.rs` | **Modified** | 2.4 | New Muse resolve/parse tests |
| `rust/vst-routes/src/sessions.rs` | **Modified** | 2.4 | `NormalizedEventProvider::Muse => CliId::Muse` arm (mechanical compile fix) |
| `rust/vst-routes/tests/modes_and_open.rs` | **Modified** | 2.4 | Muse modes route tests (verify 2.T3) |
| `web-ui/src/api/types.ts` | **Modified** | 2.3 | Contract: `NormalizedEventProvider` union += `'muse'` (`CliId` is a dynamic string from `/supported-clis`) |
| `web-ui/src/lib/cliNames.ts` | **Modified** | 2.3 | Display label for muse |
| `web-ui/src/lib/modeIcon.ts` | **Modified** | 2.3 | Icon mapping for muse |
| `web-ui/src/api/mock.ts` | **Modified** | 3.5 | `getSupportedClis`/model-list muse entries (verify 3.T4) |
| `web-ui/src/api/mockAccounts.ts` | **Modified** | 3.5 | Muse CAPABILITIES entry (agy precedent) |
| `docs/PLUGINS.md` | **Modified** | 2.2 | Muse harness row |
| `docs/RICH-CHAT-ACP.md` | **Modified** | 2.2 | Identity row: tmux-only, unverified |
| `dev.Dockerfile` | **Unchanged** | 1.1 | BLOCKED — Meta-internal launcher, no public pin |
| `docker-compose.dev.yml` | **Modified** | 1.2 | `/seed/muse-config` + `/seed/muse-data` read-only mounts |
| `scripts/dev-entrypoint.sh` | **Modified** | 1.2 | Persistent Muse home seeding |
| `scripts/dev-sandbox.sh` | **Modified** | 1.3 | Linux host-bin overlay for Muse |
| `rust/vst-daemon/src/doctor.rs` | **Modified** | 2.2+3.1 | `plugin-muse` name arm (2.2 compile fix) + detection/version/auth surfacing (3.1) |
| `rust/vst-daemon/src/server.rs` | **Modified** | 2.4 | `handle_cli_models` muse arm (review fix: was falling through to Claude models) |
| `rust/vst-routes/src/modes.rs` | **Modified** | 2.4 | `KNOWN_MODE_ICONS` 8→9 + muse (review fix: explicit icon was rejected) |
| `rust/vst-types/src/rest/doctor_hints.rs` | **Modified** | 2.4 | `PLUGIN_MUSE` spec + hint map + ALL entry (review fix) |
| `rust/vst-agents/src/muse.rs` | **Modified** | 5.2+5.3 | Contract: `muse_acp_spec()`, `run_turn` → `run_turn_acp`, `supports_json/acp() -> true` (fixture-gated), D16 identity verdict, `format_skill_directive` · Owns: nothing |
| `rust/vst-agents/src/muse_import.rs` | **New** | 5.4 | Contract: `NativeHistoryImporter::import` / `current_cursor` over `session.jsonl` per D18 (decimal line-count watermark, `validated_stored_id` locator, bounded read-only file I/O — not pure) · Owns: nothing |
| `rust/vst-agents/src/lib.rs` | **Modified** | 5.4 | Contract: `pub mod muse_import` |
| `rust/vst-agents/tests/muse_acp_live.rs` | **New** | 5.5 | Ignored + `VST_MUSE_LIVE=1`-gated live turn (initialize → session/new → prompt → EndTurn) |
| `rust/vst-agents/tests/fixtures/muse/` | **New** | 5.4 | Importer fixture (`session.jsonl` with user-turn markers) |
| `docs/RICH-CHAT-ACP.md` | **Modified** | 5.3 | Muse row: D16 verdict (`identical` vs `unavailable`), resume path |
| `docs/PLUGINS.md` | **Modified** | 5.3 | Muse row: Rich Chat via `muse acp` |
| `rust/vst-types/src/rest/{shared,modes}.rs` | **Modified** | 6.1 | Contract: `Mode` + `CreateModeBody` gain optional `effort` / `contributorMode` (serde default) |
| `rust/vst-routes/src/modes.rs` | **Modified** | 6.1 | Contract: create-time validation (tier ∈ 8, contributor ∈ on/off, non-muse ⇒ 400); stores both fields |
| `rust/vst-agents/src/plugin.rs` | **Modified** | 6.2 | Contract: `LaunchConfig` + `TurnContext` gain `effort` / `contributor_mode` |
| `rust/vst-agents/src/muse.rs` | **Modified** | 6.2 | Contract: argv + ACP spec emit effort/contributor flags only when set |
| `rust/vst-routes/src/sessions.rs` + `account_sessions/launch_env.rs` | **Modified** | 6.2 | Contract: spawn sites pass stored `Mode` fields into `LaunchConfig` |
| `rust/vst-agents/src/json_agent_session/drain.rs` | **Modified** | 6.2 | Contract: `TurnContext` built from the stored `Mode` fields |
| `web-ui/src/api/types.ts` | **Modified** | 6.1 | Contract: `Mode` + `CreateModeBody` mirror new fields |
| `web-ui/src/components/dialogs/NewModeDialog.tsx` | **Modified** | 6.3 | Contract: effort + contributor-mode selectors for muse nodes |


