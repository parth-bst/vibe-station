---
feature: cursor-vst
status: reviewed-with-follow-ups-addressed
base: 9082bd73e0f1e648a5e7607ac9877a0e7458e023
prd: ./prd-cursor-vst.md
---

<!--
RULES — read before writing or implementing:
1. FORMAT: Bullets, tables, code, diagrams ONLY — no prose paragraphs
2. REQUIREMENTS: One crisp line each — no verbose descriptions
3. CHECKLIST: Mark items [x] as you complete them — this is your persistent todo list
4. READING TIME: Optimize for fast human scanning — if it's hard to skim, rewrite it
-->

# Cursor model discovery and selection implementation plan

- Restore discovery and make Cursor Rich Chat honor a full model ID in v1, with an additive settings catalog and vendor-specific translation.
- The [PRD](./prd-cursor-vst.md) defines requirements R1–R16.
- V1 ships after discovery, the settings adapter and verified Rich Chat application pass the release checks.

## Change map

```text
rust/vst-agents/src/
  cursor.rs                  ~ discovery and apply delegation
  model_adapter.rs           + provider-neutral selection contract
  cursor_models.rs           + Cursor discovery and provider rules
  lib.rs                     ~ register Cursor adapter
  plugin.rs                  ~ optional model capabilities
  acp_connection.rs          ~ config and prompt gate
  acp_run_turn.rs            ~ real dispatch callback
  json_agent_session/        ~ model apply lifecycle
rust/vst-types/src/
  rest/modes.rs              ~ optional catalog metadata
  domain.rs                  ~ optional session metadata
rust/vst-routes/src/
  model_catalog.rs           ~ complete catalog caching
  sessions.rs                ~ compatibility validation
web-ui/src/
  api/{client,mock,types}.ts  ~ mirrored catalog contract
  components/chat/           ~ session-scoped model choices
  components/shared/         ~ custom model entry
  components/dialogs/        ~ persist cleared model
  components/layout/         ~ current model status
```

| Today | After |
|---|---|
| Cursor discovery returns a fixed error | V1 lists exact IDs from the installed CLI and retains custom entry. |
| Model entries are strings | The response can also describe known Cursor selections and supported settings. |
| Cursor Rich Chat hides the model picker | V1 applies a full ID before the first or next prompt and enables the picker when the session can confirm choices. |

## Research

- `rust/vst-agents/src/cursor.rs:429` always returns an error and `:559` launches bare `cursor-agent acp`; `web-ui/src/components/chat/Composer.tsx:357` explicitly hides Cursor model rows.
- `rust/vst-routes/src/model_catalog.rs:31` shares a CLI-keyed cache; `rust/vst-routes/src/sessions.rs:5518` checks catalog membership when discovery succeeds; `rust/vst-agents/src/json_agent_session/mod.rs:715` can dispose an existing connection immediately.
- Installed build `2026.12.02-5c6ebdc` returns `Available models`, rows such as `composer-2.5 - Composer 2.5` and `gpt-6.2-sol-medium-fast - GPT-6.2 Sol Medium Fast`, and a footer describing bracket overrides. The no-prompt Terminal probe stopped at workspace trust. [Cursor CLI model commands](https://cursor.com/changelog/cli-jan-08-2026)
- On that build, an authenticated disposable ACP session initialized with `clientCapabilities._meta.parameterizedModelPicker=true` advertised base IDs; setting `model=composer-2.5` returned a `fast` select with both values and no effort control, while putting bracket-qualified strings into the model select returned `-32602`.
- Live ACP follow-up on `2026.12.02-5c6ebdc` confirmed Composer Fast Off and GPT-6.2 Sol with `reasoning=low` before short successful turns in the same conversation across a reload.
- Setting `fast=true` returned success with `fast=false`, and the bracket-qualified Fast On startup exited before initialization. The startup flag for GPT Sol Medium confirmed its initial setting.
- The smoke responses contained no effective-model field, so the evidence is configuration readback and completed turns.
- Agent Orchestrator `e82033bd09` uses `cursor-agent models`, passes the exact selection via Terminal `--model`, requests ACP parameterized selection and has fixtures for previous compound-ID wire shapes. See `backend/internal/adapters/agent/modelcatalog/catalog.go:1341`, `backend/internal/adapters/agent/cursor/cursor.go:101`, `backend/internal/adapters/chatdriver/acp/driver.go:1582` and `driver_test.go:4548`; `backend/internal/adapters/chatdriver/cursoracp/driver.go:154` documents option and alias differences.

- Vibe Station Claude discovers through ACP and Codex reads bundled slugs; Orchestrator’s Codex app-server reads structured effort and defaults. See `rust/vst-agents/src/claude.rs:450`, `rust/vst-agents/src/codex.rs:341` and Orchestrator `backend/internal/adapters/chatdriver/codexappserver/conversation.go:652`.

## Architecture

```mermaid
flowchart LR
    Picker["Existing full-ID picker"] --> Catalog["Shared model catalog"]
    Future["Future settings picker"] --> Catalog
    Catalog --> Plugin["Cursor model adapter"]
    Plugin --> List["Cursor models command"]
    Plugin --> Terminal["Terminal launch model argument"]
    Plugin --> ACP["ACP model and session options"]
    ACP --> Meta["Confirmed effective session state"]
```

## Design details

### User journeys

| Journey | Expected result |
|---|---|
| Configure a Cursor node | Choose or enter a full ID; Terminal uses the launch argument and Rich Chat verifies the advertised base and required settings before prompting. |
| Cursor is signed out | The existing settings picker shows an actionable error and permits manual input. |
| Create a Cursor agent from the CLI | `vst agent create` uses the full ID in its selected or inherited mode for a direct project or worktree. Rich Chat verifies the ID before its initial prompt and Terminal passes it to Cursor at launch. |
| Enter an unlisted full ID | Custom… accepts a full ID during create and edit; an existing unlisted ID stays selected and editable. |
| Enter Composer 2.5 with Fast Off | Enter the verified full ID in Custom… and require the target’s readback to confirm Off before reporting it applied. |
| Switch a supported Rich Chat model during a turn | The in-flight turn completes with its original model and the next prompt uses the confirmed change or receives an explicit failure. |
| Open Cursor without the necessary ACP capability | Unconfigured chat uses the provider baseline; an explicit choice that cannot be confirmed fails visibly before a prompt. |

### Data model

| Field | Type and ownership | Migration |
|---|---|---|
| Mode model, session model override | Existing optional persisted strings owned by the mode and session stores | None |
| Model families, variant targets, requested/apply view | Optional cached or connection-scoped data derived from the CLI and ACP | None |

### System boundaries

| Boundary | Contract and ownership |
|---|---|
| GET `/api/cli-models?cli=cursor` | Existing auth and HTTP handling, no pagination. Success `200 {models: string[], acceptsCustomModelId?: boolean, modelTargets?: ModelTarget[], modelFamilies?: ModelFamily[]}`; probe failure `200 {models: [], error: string, modelTargets?: ModelTarget[]}`; keep auth middleware and the existing unknown-CLI fallback. |
| Agent plugin → cache | Keep `AgentPlugin::list_models() -> AsyncResult<ListModelsResult>`; extend its result with `model_families: Option<Vec<ModelFamily>>`; legacy implementations return `None`. |
| Cursor selection | Pure adapter provides `resolve_selection(catalog: &[ModelFamily], base: &str, patch: &ModelSelectionPatch, target: ModelTarget) -> Result<String, ModelSelectionError>`; `base` is the current exact ID or an explicit full ID. |
| CLI → POST `/api/sessions` | `vst agent create` sends the selected `modeId` and optional channel through the existing API prefix helper. The daemon owns mode inheritance and model resolution. The CLI reports a created session ID while the asynchronous spawn and initial prompt retain their existing status flow. |
| PATCH `/api/sessions/:id/chat/model` | Existing `{model: string \| null}` and `{ok, model}` represent the requested next-turn model. A null value clears the override. Retain the current 400, 404, 409 and 502 error handling and use the existing 500 shape for persistence failure. |
| ACP transport → session | Preserve typed config options returned by `session/new`, `session/load` and `session/set_config_option`; apply only against the latest snapshot on the connection actor. [ACP session config options](https://agentclientprotocol.com/protocol/v1/session-config-options) |
| Agent confirmation → Rich Chat | Add optional `SessionMeta.modelSelection?: SessionModelSelection` to existing session meta; send snapshots on reconnect and upon change; absent preserves existing non-Cursor behavior. |

```ts
type ModelTarget = "terminal" | "richChat";
type ModelSettings = { effort?: string; fast?: boolean };
type ModelSelectionPatch = ModelSettings & { modelId?: string };
type ModelVariant = { id: string; settings: ModelSettings; targets: ModelTarget[] };
type ModelFamily = {
  id: string;
  label: string;
  defaultId?: string;
  variants: ModelVariant[];
};
type SessionModelSelection = {
  status: "unknown" | "pending" | "confirmed" | "unsupported" | "failed";
  availableIds: string[];
  requestedId?: string;
  effective?: { id?: string; modelId: string; settings: ModelSettings };
  modelFamilies?: ModelFamily[];
  message?: string;
};
```

- `modelFamilies` is omitted when evidence is unavailable; `models` remains the ordered, deduplicated CLI list and may include opaque entries.
- `ModelVariant.id` is a full Vibe Station selection string; Cursor’s ACP option IDs and values remain internal.
- Omitted `fast` means unreported or unsupported; explicit false is a supported Off value; effort values are preserved verbatim from an evidenced family.
- `defaultId` exists only for a provider-confirmed exact selectable default; the CLI’s `auto` remains an opaque selection.
- Publish a variant for a target only if its identifier and settings are evidenced for that target; active ACP still validates against the session’s current options and account.
- Pin a fixture with `gpt-6.2-sol-medium` and `gpt-6.2-sol-medium-fast`; both are listed, and the second requests `{effort:"medium", fast:true}`; its target support still depends on verified readback.
- Treat the full ID as opaque at the shared boundary so a later provider can derive it from native model and settings without reinterpreting earlier saved strings.
- Resolve an exact ID unchanged when no component edits are requested; for edits, apply `modelId` first, then overlay the explicit settings and find one supported row for the target.
- Same-family edits retain omitted evidenced settings; a family change starts from its verified default or the supplied full ID and rejects an ambiguous result.
- Unknown base for a component edit, unsupported combinations, conflicting duplicate rows and ambiguity each fail explicitly; the original requested value remains in place.

### Key decisions

1. **Discovery** — use direct argv and the daemon’s effective PATH, prefer `cursor-agent models`, and retry with `--list-models` only for an unrecognized subcommand.
   - **Where** — `rust/vst-agents/src/cursor_models.rs`, `rust/vst-routes/src/model_catalog.rs:31` and `web-ui/src/components/shared/ModelPicker.tsx:31`.
   - Give the probe a PATH argument and inject it in tests instead of mutating the process-wide effective PATH cache.
   - Use the existing `cursor-agent` executable name for discovery and launch; installations exposing only `agent` are outside this pilot.
   - Use one 15-second deadline across attempts, bounded output, closed stdin, kill-on-drop and sanitized error messages; the CLI owns authentication.
   - Strip ANSI and CRLF, parse only model rows after the model header and before the footer, preserve vendor ordering and exact IDs, and treat zero recognizable rows as a parse error.
   - Keep the existing 10-minute success and 3-second failure TTLs, single flight and System-account scope.
   - Derive optional `acceptsCustomModelId: true` from the plugin’s validation capability and use it to reveal Custom… in the shared node picker.
   - Internal discovery-only builds advertise `modelTargets: ["terminal"]`; the v1 release requires Rich Chat support on the fixture-backed build and the UI presents the targets supplied by the server.
2. **Catalog adapter** — put shared selection resolution and confirmation types in `model_adapter.rs`, with Cursor family recognition and CLI/ACP translation in `cursor_models.rs`; keep shared consumers provider-neutral.
   - **Where** — `rust/vst-agents/src/cursor_models.rs`, `rust/vst-types/src/rest/modes.rs:103` and `rust/vst-routes/src/model_catalog.rs:31`.
   - Phase 0 evidence and implemented application are prerequisites to publishing variant targets; omit unverified targets and families without a verified target.
   - Drive target evidence from sanitized versioned fixtures and the current CLI row or session snapshot; refresh after a binary update or an account/surface change as applicable.
   - Start with Composer 2.5 and one evidenced GPT effort family; expose all other CLI rows as opaque full IDs until a fixture supports grouping.
   - Preserve distinctions such as context size, thinking and speed in any family rule; emit tuples supported by observed IDs or explicitly verified parameterized choices.
   - Keep bare Composer 2.5 opaque about speed and publish an explicit Fast variant only after matching readback and a smoke turn for its target.
   - Treat the live Fast On mismatch as unsupported for that session until verified; a successful RPC reply or an advertised choice alone cannot earn a supported target.
3. **Rich Chat validation** — use a plugin opt-in to preserve permissive legacy Cursor full-ID validation at request time and perform authoritative capability validation in the active Cursor session.
   - **Where** — `rust/vst-agents/src/{cursor_models,plugin,acp_connection}.rs`, `rust/vst-agents/src/json_agent_session/connection.rs:191` and `rust/vst-routes/src/sessions.rs:5518`.
   - Keep other providers’ catalog membership, errors and restart behavior, and use current-account ACP options to validate Cursor execution.
   - Parse the FQN only for evidenced aliases and qualifiers, match the advertised base model first, then resolve settings from the returned option snapshot.
   - Use a proven effort option ID such as `effort`, `reasoning_effort` or `reasoning` and map a requested value such as `xhigh` to an advertised equivalent such as `extra-high` only where fixtures confirm it.
   - Preserve the vendor’s saved settings for a bare ID, and require matching readback for explicit settings, including Fast Off, before dispatch.
   - Prefer an exact advertised legacy compound ID when it carries the entire verified selection, and report unsupported or ambiguous mappings.
   - Reuse one typed snapshot for model, mode and other settings, and coordinate that seam if the permissions plan lands before implementation.
   - Keep standard ACP setters as the v1 apply path; test the startup model flag as a separate fallback only if a future decision confirms exact readback, conversation continuity and the ability to switch.
4. **Turn ownership** — use the existing drain for queued work and give the connection actor final ownership of settle → apply → verify → dispatch.
   - **Where** — `rust/vst-agents/src/acp_connection.rs:1043`, `rust/vst-agents/src/json_agent_session/mod.rs:715`, `drain.rs:40` and `meta.rs:16`.
   - Add `AgentPlugin::acp_model_applies_in_place() -> bool`, default false, and use the Cursor opt-in to keep the live connection when `set_model` accepts a new generation.
   - Extend the existing spawned `SendPrompt` task for the plugin opt-in and hold the prompt gate through model apply, readback and wire settlement.
   - Keep cancellation and disposal responsive while that task awaits provider requests and send the prompt-dispatched callback only when the wire request actually starts.
   - Wait for the previous wire prompt to settle and treat any gate timeout as a failure before dispatch.
   - Use a shared 10-second apply-and-confirm deadline across model and option setters, including provider silence; timeout fails the current request, invalidates the uncertain connection and preserves the conversation.
   - Keep the existing connection initialization and prompt timeouts independent of the apply deadline.
   - Recheck cancellation, disposal and the desired generation after every setter and at dispatch. Synchronize the final generation claim with the model-change writer before starting the wire request.
   - Serialize override persistence per session and acknowledge a request only after its string has persisted; a persistence failure keeps prior intent and returns the existing internal error shape.
   - Resolve requested selection as session override, then mode model, then provider default; an absent selection uses the adapter’s native baseline even on older builds without a model selector, and an explicit `auto` remains a separate intent.
   - If preflight fails, expose the model error and retain the original turn payload with attachments, mentions and review context.
   - Keep the selected turn at the head until preflight has succeeded and the drain commits it at the existing pop/persist boundary, then release the prepared actor task to dispatch.
   - A blocked head pauses the drain until deliberate retry, correction or cancellation. Use the existing queued-turn hold/resubmit behavior where needed and avoid the transcript’s text-only Retry path for this failure.
   - Keep first-turn setup pending and preserve the original conversation and younger queued turns after pre-dispatch failure.
   - Invalidate the connection when a late or superseded setter leaves the effective configuration uncertain.
   - Publish current account and connection options from ACP new, load, setter responses and supported config-update events. Clear stale capabilities on disconnect and include current model metadata in the existing reconnect snapshot at `rust/vst-ws/src/handlers/chat_open.rs:333`.
   - Drive Cursor’s existing active picker from `modelSelection.availableIds` so Terminal-only IDs stay in the node catalog and ACP-only IDs can appear in the active picker.
   - Offer Custom… on a capable Cursor session and validate the submitted FQN at the next turn boundary against that session’s options.
   - Defer multi-control UI and new component-wise write endpoints; the catalog and existing string request establish a path for future clients.

### V1 impact across existing surfaces

| Surface | Current contract and v1 check |
|---|---|
| New and Edit Agent Mode | Both use the shared picker. Edit currently omits `model` when Default is selected, so the prior value survives. Send the existing empty-string clear value and verify the saved mode after reopening. See `web-ui/src/components/dialogs/EditModeDialog.tsx:90` and `rust/vst-routes/src/modes.rs:702`. |
| Starter modes and onboarding | Cursor’s generic starter stores the plugin default `auto` without discovery. Launch that existing value successfully where ACP advertises its verified equivalent and keep a genuinely absent selection on Cursor’s native baseline. See `rust/vst-routes/src/modes.rs:860`. |
| New Agent draft and promotion | `DraftComposer` can send its own first Rich Chat turn or let the daemon send it with attached review comments. Verify both go through the same gate as CLI creation and preserve the original first turn on refusal. See `web-ui/src/components/draft/DraftComposer.tsx:623`. |
| Worktree and project bootstrap | `vst worktree create` starts the main agent through `/api/worktrees`, and `vst project create --start-agent` has its own startup route. Verify both use the mode model for Terminal or Rich Chat as selected. See `rust/vst-routes/src/worktrees.rs:950` and `rust/vst-routes/src/projects.rs:888`. |
| Restore, channel switch, account or provider switch | A same-session Terminal resume or channel change already picks override before mode default. Replacement flows can clear the override. Verify that a new ACP connection advertises fresh capabilities, that existing carry/reset rules are honored, and that unsupported requests cannot fall through. See `rust/vst-routes/src/sessions.rs:4081`, `:5855` and `:8241`. |
| Scheduled and queued turns | Scheduled Rich Chat delivery enqueues through the same session owner. Verify scheduled work that opens a new wire prompt goes through the gate and preserves the payload on failure. Steering an already-running prompt uses that turn’s original model. Keep scheduler status semantics in this release. See `rust/vst-agents/src/json_agent_chat.rs:999`. |
| Composer, REST and WebSocket session state | The Composer currently falls back to the last usage model. For Cursor with live selection metadata, show the current confirmed model and distinguish pending or failed intent. The REST `/api/sessions/:id/meta` and WebSocket use the same summary. After disconnect, show status as unknown until current readback. See `web-ui/src/components/layout/ChatPane.tsx:1010` and `rust/vst-daemon/src/server.rs:1088`. |

### Follow-up opportunities

| Surface | Improvement |
|---|---|
| Draft setup and mode dialogs | Preview the selected mode’s model and target before Start, then reuse the adapter rows for model, effort and Fast controls in mode settings and the active picker. Save the resulting exact ID through the existing string contract. |
| CLI mode configuration and inspection | Add full-ID input to `vst mode add`, which currently posts `model: None`. Reuse `/api/cli-models` for scriptable discovery and `/api/sessions/:id/meta` for opt-in inspection of requested and confirmed state. See `rust/vst-cli/src/commands/mode/add.rs:88` and `rust/vst-cli/src/commands/agent/info.rs:34`. |
| Mode, provider and account transitions | Preview the target model where the current actions can reset it. Consider carrying an override only where the new session can verify the exact same model configuration. |
| Named accounts | Scope discovery to the selected account if entitlement differences warrant it, with an account-aware cache and invalidation on auth changes. Keep active session choices tied to that connection. |
| Delivery and history | Make scheduler status distinguish queue acceptance from wire dispatch. Attribute model and settings to an individual turn only when the agent reports enough evidence. Terminal native `/model` changes also need a verified readback before Vibe Station can present them as effective. |

## Risks and review focus

| Risk | Test or release decision |
|---|---|
| CLI works in Terminal but the daemon has a smaller PATH | Simulate a GUI-launched daemon and inject the effective PATH in discovery tests. |
| CLI aliases and ACP values diverge | Replay the live Composer round trip and verify older compound-value fixtures independently. |
| A setting failure after a successful base-model set leaves that base active | Block the pending turn, expose the confirmed effective state or unknown, and retry after a deliberate valid selection. |
| Existing raw FQNs start failing after discovery is enabled | Verify custom Cursor ID validation with a populated catalog and keep old session/mode fixtures readable. |
| A setter returns success but coerces the effective setting | Exercise Composer Fast On coercion in fake ACP and omit that target until a real matching readback and smoke turn. |

## Implementation phases

### Phase 0 — capture target evidence

- [ ] **0.1** Save a sanitized `cursor-agent models` transcript with header, representative IDs, labels and footer under `rust/vst-agents/tests/fixtures/cursor/`.
- [ ] **0.2** On an authorized, authenticated test profile capture ACP new/load, both Composer Fast attempts with actual readback, and a GPT effort write with exact option ID and accepted value.
- [ ] **0.3** Capture native Terminal startup and a smoke turn for Composer bracket Off/On and GPT suffix variants in an authorized test profile with normal workspace trust.
- [ ] **0.T1** Record Cursor version, command, input, accepted effective configuration and unavailable targets in the fixture metadata; omit identifiers, account data and credentials.
- [ ] **Verify phase 0** — reproduce the listed IDs and match settings readback before each smoke prompt; record unsupported combinations as negative fixtures.

### Phase 1 — live discovery and compatibility

- [ ] **1.1** Add `parse_cursor_models_output(stdout: &str) -> Vec<CursorModelRow>`, where `CursorModelRow` has `id: String`, `label: String` and `is_default: bool`.
- [ ] **1.2** Wire the bounded vendor command in Cursor’s `list_models`; use `context::effective_path` from `rust/vst-agents/src/context.rs:135` and stable human-readable failure classifications.
- [ ] **1.3** Add the default-false, Cursor-overridden `accept_unlisted_model() -> bool` plugin hook and consult it in the existing soft-validation branch before rejecting a string.
- [ ] **1.T1** Unit — `cursor_models_parser_keeps_exact_ids` covers the live section, preamble, colors, CRLF, duplicates, default and footer.
- [ ] **1.T2** Unit — `cursor_probe_reports_actionable_failures` covers missing `cursor-agent`, a PATH containing only `agent` still yielding missing `cursor-agent`, unsupported subcommand fallback, auth failure with no fallback, timeout/reap and empty output.
- [ ] **1.T3** Integration — `cursor_legacy_model_id_survives_live_catalog` verifies an unlisted Cursor FQN and mode default with populated discovery and exercises the other-CLI strict path.
- [ ] **1.4** Add optional `acceptsCustomModelId` and `modelTargets` mirrors to the CLI-model API and a Custom… path to ModelPicker when explicitly supported.
- [ ] **1.T4** Integration — add `cursor_cli_models` to `rust/vst-daemon/tests/cli_models_http.rs` to exercise the real `/api` route against a fake executable; use the in-process router fixture pattern in `rust/vst-daemon/tests/starter_bundle_http.rs:23`.
- [ ] **1.5** Make Edit Agent Mode send `model: ""` when the user clears a saved ID on the same CLI. Keep omitted model edits as no-ops and reuse the daemon’s existing empty-string normalization.
- [ ] **1.T5** UI — `cursor_populated_model_picker_accepts_custom_id` covers creating and editing a node with a bracket FQN absent from the returned list and checks the Terminal-only copy while Rich Chat cannot apply models.
- [ ] **1.T6** UI + route — `edit_mode_default_clears_saved_model` checks the PATCH body, saved response and restored default selection after reopen.
- [ ] **Verify phase 1** — from `rust/`, run `cargo test -p vst-agents cursor`, `cargo test -p vst-routes`, and `cargo test -p vst-daemon cursor_cli_models`; from `web-ui/`, run `npm test -- ModelPicker EditModeDialog`.

### Phase 2 — optional settings catalog

- [ ] **2.1** Introduce the catalog DTOs in `vst-types` and the optional discovery payload in the plugin result; initialize existing struct literals with `None`.
- [ ] **2.2** Teach the existing cache to store and return a complete successful `CliModels` snapshot; update the API types, client and mock together.
- [ ] **2.3** Implement family projection and `resolve_selection` inside the Cursor module; use the documented settings rules and derive sparse tuples from evidence and withhold Rich Chat targets until its v1 apply path verifies them.
- [ ] **2.T1** Unit — `composer_speed_has_no_effort` covers verified Off, a simulated verified On, an advertised-but-coerced On, the opaque bare ID and a rejected effort patch.
- [ ] **2.T2** Unit — `cursor_variants_resolve_by_exact_tuple` confirms an effort-only edit preserves Fast, an unavailable combination errors, unknown IDs round trip, and a cross-family edit handles a missing default explicitly.
- [ ] **2.T3** Contract — `cursor_catalog_wire_is_additive` validates old wire fixtures, ordered flat IDs, optional metadata, cached metadata parity and absent family details on failure.
- [ ] **Verify phase 2** — from `rust/`, run `cargo test -p vst-types -p vst-agents -p vst-routes`; from `web-ui/`, run `npm test -- client.test` and `npm run typecheck`.

### Phase 3 — verified Rich Chat application

- [ ] **3.0** Add a provider-neutral model adapter interface and make Cursor its first implementation; include discovery, exact-ID resolution, target capabilities, apply and confirmed readback.

- [ ] **3.1** Add Cursor-only ACP capability metadata and transport access to config snapshots, using the existing request actor and a plugin opt-in.
- [ ] **3.2** Implement the settle/apply/verify/dispatch command on the actor and serialize per-session requested generations and persistence at the existing session owner.
- [ ] **3.3** Wire optional session-scoped capabilities and status through `json_agent_session/meta.rs`, `SessionMeta`, and the existing chooser; keep keyboard and mode-default behavior, and enable the Cursor picker from confirmed live ACP options. Record `cursor-agent --version` in release evidence and gate individual choices by live capability and readback.
- [ ] **3.T1** Fake ACP — `cursor_applies_base_before_options` checks Composer, GPT effort, advertised option aliases, grouped choices, legacy compound IDs and missing settings.
- [ ] **3.T2** Fake ACP — extend `rust/vst-agents/tests/acp_transport.rs` with `cursor_refused_model_never_prompts`, which covers a prior wire prompt still active after gate timeout, a setter that never replies without Stop, successful coercion, racing choices, switching without disposing the running turn, and Stop during a late setter.
- [ ] **3.T3** UI — `cursor_model_switch_reports_confirmed_state` confirms pending/rejected states and reconnect invalidation; an ACP-only choice appears and a Terminal-only choice is omitted.
- [ ] **3.T4** Smoke — verify a selected full ID on first Rich Chat prompt, switch on the next prompt, reload and repeat on the verified CLI build; verify Composer Fast Off and one effort change, and record Fast On as unavailable if readback differs.
- [ ] **3.T5** Regression — `cursor_native_default_survives_without_model_selector` covers unconfigured new/resume and clear with no configured mode model, partial-apply recovery, and a delayed/failed persistence write.
- [ ] **3.T6** Regression — `cursor_failed_apply_preserves_pre_dispatch_turn` covers the original turn ID, attachments, mentions, review hold, queued successor, first-turn state and zero prompt-dispatched callbacks until a verified retry.
- [ ] **3.T7** WebSocket — extend the tests in `rust/vst-ws/src/handlers/chat_open.rs:380` with `cursor_chat_open_replays_current_model_selection`, which checks requested and confirmed state on reconnect and verifies that a disconnected ACP connection exposes no stale choices.
- [ ] **3.T8** CLI contract and smoke — exercise `vst agent create --project=<project-id> --mode=<cursor-mode> --prompt="Reply OK"` and the worktree form against the daemon with a mode containing a verified full ID. Cover omitted channel resolving to Rich Chat under the Cursor default, explicit `--channel=json`, explicit `--channel=tmux`, and inherited Cursor mode for a subagent. Assert verified model application before the automatic first ACP prompt, zero prompts plus a visible failure on refusal, and the exact full ID in Terminal launch argv.
- [ ] **3.T9** Additional launch entry points — extend the project/worktree route tests and draft regressions to verify the selected model before automatic and client-sent first turns, including review-attached drafts and the default Cursor starter’s saved `auto`.
- [ ] **3.T10** Session transitions and scheduling — verify resume and channel switch preserve the supported same-session override, replacement flows revalidate without stale capabilities, and a scheduled first or next turn cannot bypass verification.
- [ ] **3.T11** Status parity — verify GET `/api/sessions/:id/meta`, WebSocket and ChatPane show the same current selection state and that last-turn usage cannot supply a confirmed current model after reconnect, refusal or account change.
- [ ] **Verify phase 3** — from `rust/`, run `cargo test -p vst-agents -p vst-routes -p vst-daemon -p vst-ws` and `cargo test -p vst-cli --test session_mode_contract agent_create`; from `web-ui/`, run `npm test -- ModelSwitch Composer ChatPane DraftComposer` and `npm run typecheck`.

### V1 release gate

- [ ] A signed-in installed Cursor CLI feeds the node catalog and Custom… preserves unlisted full IDs.
- [ ] `vst agent create` applies the configured Cursor mode model for both direct and worktree agents in Rich Chat and Terminal. Existing draft, worktree bootstrap and project bootstrap paths also honor that configuration.
- [ ] A real Cursor Rich Chat session honors a selected base model at startup and a supported effort or speed choice on its next prompt after switching.
- [ ] Reconnect or resume applies the requested generation before dispatch, and a coerced, unsupported or timed-out explicit choice triggers a visible failure before any new prompt.
- [ ] Each advertised structured target has a corresponding successful control-plane readback and smoke turn.

## Files and phase impact

| File | Status | Phase | Responsibility |
|---|---|---|---|
| `rust/vst-agents/src/cursor.rs:429` | Modified | 1–3 | Delegate discovery and advertise selection/application hooks. |
| `rust/vst-agents/src/{cursor_models,lib}.rs` | New / modified | 1–3 | Cursor parser, command, family rules, resolver, ACP semantics and module registration. |
| `rust/vst-agents/tests/fixtures/cursor/` | New | 0–3 | Sanitized probe, configuration and adverse response fixtures. |
| `rust/vst-types/src/rest/modes.rs:103` | Modified | 1–3 | Catalog DTOs and additive REST fields. |
| `rust/vst-routes/src/model_catalog.rs:31` | Modified | 1–2 | Shared cache of flat and structured output. |
| `rust/vst-routes/src/sessions.rs:5475` | Modified | 1, 3 | Compatibility validation and request status semantics. |
| `rust/vst-daemon/src/server.rs:1141` | Existing | 1, 3 | Mounted routes exercised by new contract tests. |
| `rust/vst-agents/src/acp_connection.rs:1214` | Modified | 3 | Typed configuration snapshots and guarded prompt dispatch. |
| `rust/vst-agents/src/acp_run_turn.rs:133` | Modified | 3 | Report wire dispatch after verification. |
| `rust/vst-agents/src/json_agent_session/{connection,drain,meta,mod,queue}.rs` | Modified | 3 | Requested generation, next-turn application and effective metadata. |
| `rust/vst-types/src/domain.rs:832` and `web-ui/src/api/{client,mock,types}.ts` | Modified | 1–3 | Wire and client mirrors. |
| `web-ui/src/components/chat/{Composer,ModelSwitch}.tsx` and corresponding tests | Modified | 3 | Opt-in existing picker and apply status. |
| `web-ui/src/components/dialogs/EditModeDialog.tsx:90` and its test | Modified | 1 | Save and round-trip the existing clear value. |
| `web-ui/src/components/layout/ChatPane.tsx:1010` | Modified | 3 | Prefer the confirmed Cursor selection state for the current connection. |
| `rust/vst-routes/tests/{projects,worktrees}.rs` and `web-ui/src/components/draft/DraftComposer.test.tsx` | Modified tests | 3 | Verify configured model routing through additional launch flows. |
| `web-ui/src/components/shared/ModelPicker.tsx:31` and corresponding tests | Modified | 1 | Custom IDs stay editable with a populated catalog. |
| `rust/vst-cli/src/commands/agent/create.rs:119` and `rust/vst-agents/src/json_agent_chat.rs:263` | Existing | 3 | Verify the CLI-to-daemon create path and mode model resolution. |
| `rust/vst-cli/tests/session_mode_contract.rs:1013` | Modified tests | 3 | Pin selected mode and target fields on `/api/sessions` and verify channel handling. |
| `rust/vst-daemon/tests/cli_models_http.rs` | New | 1 | Assert discovery through the mounted route shape with a fake executable. |
| `rust/vst-agents/tests/cursor_models.rs` | New | 1–2 | Exercise the subprocess seam, parser, variants and resolution. |
| `rust/vst-agents/tests/acp_transport.rs:175` | Modified | 3 | Assert wire settlement, bounded apply and cancellation with the fake ACP peer. |
| `rust/vst-ws/src/handlers/chat_open.rs:333` and its test module | Existing / modified tests | 3 | Verify that reconnect snapshots contain current model selection and clear stale options. |
| `rust/vst-agents/src/json_agent_session/model_race.rs` test module | Modified | 3 | Assert wire-prompt ordering, cancellation, readback and default behavior. |
| `web-ui/src/components/{shared/ModelPicker,chat/ModelSwitch,chat/Composer}.test.tsx` | Modified | 1, 3 | Cover manual entry, support copy, reconnect and active picker choices. |
