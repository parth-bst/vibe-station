---
feature: cursor-vst
status: ready-for-implementation-review
plan: ./plan-cursor-vst.md
---

<!--
RULES — read before writing or implementing:
1. FORMAT: Bullets, tables, code, diagrams ONLY — no prose paragraphs
2. REQUIREMENTS: One crisp line each — no verbose descriptions
3. CHECKLIST: Mark items [x] as you complete them — this is your persistent todo list
4. READING TIME: Optimize for fast human scanning — if it's hard to skim, rewrite it
-->

# Cursor model discovery and selection

- Restore Cursor’s model picker and make the selected full ID take effect in Rich Chat in v1.

## Problem

- Vibe Station returns a model-list error even when the installed and signed-in Cursor CLI can list models.
- A full ID can identify an effort level or a Fast variant, but clients currently receive only the string.
- A Cursor model choice can have different accepted values at Terminal launch and in Rich Chat.

## Goals

- Restore discovery for existing Cursor model pickers with the same full-ID contract.
- Honor supported Cursor model and setting choices when opening and continuing a Rich Chat conversation.
- Pilot a Cursor-owned adapter that exposes model name, available settings and supported exact selections.
- Make the adapter usable by a future picker that combines full IDs and individual controls.

## 1. Discovery and compatibility

| ID | Requirement |
|---|---|
| R1 | A signed-in, supported Cursor CLI supplies real full model IDs to Vibe Station’s existing node configuration picker. |
| R2 | A missing executable, sign-in failure, timeout or unreadable list produces a specific error and preserves the existing manual-entry workflow. |
| R3 | Existing full IDs and defaults remain usable, and users can enter a custom full ID even when discovery succeeds. |
| R4 | Claude, Codex and other providers keep their existing discovery and model-selection behavior. |

## 2. Structured Cursor selection

| ID | Requirement |
|---|---|
| R5 | The catalog can supply a base model, human-readable name and exact full selection IDs alongside the existing flat list. |
| R6 | Composer 2.5 can expose a Fast on/off choice wherever both states have execution evidence, with effort absent when Cursor offers none. |
| R7 | Cursor families with evidenced effort expose only their supported effort values, including combinations with Fast when evidenced. |
| R8 | Unsupported combinations are unavailable, and a requested Fast Off never silently resolves to Fast On. |
| R9 | A full ID and the corresponding supported setting choice resolve to the same selection for the target channel. |
| R10 | The adapter can resolve a partial change against a current selection or an exact ID, retaining settings supported by the selected model. |
| R11 | A future active-session picker can discover current values and distinguish pending, confirmed, unsupported and failed changes. |
| R12 | V1 Rich Chat honors a supported full ID on the first prompt and after a model switch, or reports an unsupported choice before sending the prompt. |
| R13 | Agents created through `vst agent create` honor the full model ID in their selected or inherited Cursor mode for both direct-project and worktree sessions. |
| R14 | Existing draft and first-agent creation paths use the configured Cursor mode model before the first prompt. |
| R15 | Selecting the default model while editing a mode clears its saved full ID. |
| R16 | Session displays distinguish the requested Cursor model from the model confirmed for the current connection. |

## Options considered

| Option | Benefit | Decision |
|---|---|---|
| Flat IDs only | Small discovery fix | Use as the first milestone and preserve as a supported input. |
| Full IDs plus Cursor-owned settings | Preserves saved selections and supports gradual picker evolution | Chosen for this pilot. |
| New mandatory setting fields across all providers | Uniform editing from day one | Deferred until other providers have documented round trips. |

## Resolved design questions

- Keep the existing node picker and offer a Custom… path for a full ID that the live list omits.
- Use channel-specific evidence to decide which changes can be offered.
- Apply active Rich Chat changes at a turn boundary and show confirmation only from the agent’s readback.
- Terminal users continue to use Cursor’s native /model for live Terminal interaction.

## Sequencing

| Milestone | Outcome |
|---|---|
| Discovery | Node configuration can list Cursor’s published full IDs and still accept manually entered IDs. |
| Adapter pilot | Cursor catalog clients can resolve evidenced Fast and effort selections to exact IDs. |
| Rich Chat integration | V1 release requires full-ID startup and the existing next-turn switch to use Cursor-confirmed settings. |
| Later picker | Model, effort and Fast controls consume the adapter in node configuration and active sessions. |

- V1 acceptance requires a signed-in smoke test for first launch, resuming a conversation, switching to a supported full ID and refusing an unconfirmed setting before prompting.

## Non-goals

- Structured picker design, provider-wide rollout, Terminal UI automation and persistent preference schema changes are outside this pilot.
- The model-list account context follows the existing CLI-level discovery contract for the pilot.
- Release verification owns proof of the effective model and speed on a supported Cursor build.

## Open questions

| Question | Owner and exit criterion |
|---|---|
| Does Composer Fast On read back reliably in each channel? | The implementation owner verifies the CLI version and account capability before listing Fast On for a target. |
| Which exact Cursor IDs apply at Terminal launch? | The implementation owner verifies bracket and suffix variants against the native picker and a smoke turn. |
| How do named accounts affect the node catalog? | The account owner evaluates account-scoped discovery after the System-account pilot. |
