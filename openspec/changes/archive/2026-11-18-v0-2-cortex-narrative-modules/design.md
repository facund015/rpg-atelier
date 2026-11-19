# Design

## Context

The `"cortex"` pack currently supports modular setup groups (`prime_sets`, `attribute_set`, `distinctions_mode`, `character_extras`, `harm_mod`, `gm_resource_mod`, `resolution_mods`, `growth_mod`), typed SQLite Schema v5 persistence (`system_config` + `<system_id>_sheets`), and GM-raised opposition queued into `CampaignSnapshot.opposition_queue`. Several Cortex Prime narrative toolkit configurations require richer modules, face-range hitch exclusions (`1s & 2s`), one-click Launcher setup presets, and bi-directional Contest escalation between PCs and GM/NPC actors without breaking SQLite v5 compatibility or embedding system rules in core Rust structs (`DEC-008`).

## Goals / Non-Goals

**Goals:**
- Support declarative `presets` on `PackSetupSpec` rendered as one-click buttons in the GM Launcher `System Modules` header.
- Extend `dice.rs` pool evaluation with `exclude_max=V` alongside `exclude=V` while remaining strictly system-agnostic.
- Expand `cortex.json` and `cortex.rhai` with Heroic 6 Attributes, Heroic 6 Values (statements, inline `Off / Use / Question (3x)`, shut-down `0`, and `N/15` step check), 6 Stress + 6 Trauma tracks (`d6–d12` with zero-PP toggle on the sixth corruption track), simultaneous GM Bank + Challenge Pool sections, Goals, Relationship Assets, Catalyst Die (with max-Value cap check), SFX Catalog, `keep1`, opponent stress die, `exclude_twos`, specialty PP counting, fixed Growth Pool validation (`>= 2` dice, `exclude=1`, target support), and two setup presets (`standard` and `values_stress_challenges`).
- Allow authorized players and the GM to push Contest totals into `opposition_queue` and route winning replies back to the challenger using `OppositionChallenge.source_actor_id`.

**Non-Goals:**
- Automatic post-roll sheet mutation (auto-stepping stressed tracks or queried values), automatic 15-step value redistribution, post-roll die-picking dialogs, or SQLite schema bumps beyond v5.

## Decisions

### 1. Threshold Exclusions (`exclude_max=V`) in `dice.rs`
- Extend `PoolDirectives` with `exclude_max: Option<i32>` and `RollOutcome` with `excluded_max: Option<i32>`.
- A shared helper `is_excluded_face(value, exclude_face, exclude_max)` marks dice rolling `<= V` as excluded for both main and extra terms, clears totals/effect dice on `all_excluded`, and formats `Excluded(<=V): N` in `RollOutcome::summary()`.

### 2. Declarative Setup Presets in `system_pack.rs`
- Add `PackSetupPreset { id, label, selection: PackSelection }` on `PackSetupSpec` (`presets: Vec<PackSetupPreset>`, `#[serde(default)]`) so packs advertise curated combinations declaratively without hardcoding UI preset names in `atelier-app`.

### 3. Modular Separation in `cortex.json` & Flat Helpers in `cortex.rhai`
- Make `prime_sets -> values -> fields` empty (`[]`) and move `classic6` / `heroic6` field definitions into a conditional `value_set` group (`when_selected: prime_sets.values`), preserving full backwards compatibility for existing `classic6` sheets and tests.
- Split `gm_bank_challenges` into two `gm_only: true` sections (`gm_opposition` with `pool_group: "opposition"` and `gm_challenge_pool` with `pool_group: "gm_pools"`) so `challenge_pool_dice` is never mixed into normal test difficulties (`opp_dice`) or double-counted in `roll_challenge_pool`.
- Keep all Rhai functions flat with `+=` string assembly and explicit `type_of(v) == "i64"` checks to stay within `max_expr_depths(32, 16)`.

### 4. Privacy-Safe Contest Escalation via `OppositionChallenge.source_actor_id`
- Add `#[serde(default)] pub source_actor_id: Option<i64>` to `OppositionChallenge` (transient session queue; SQLite schema remains v5).
- Add `push_as_contest: bool` and `contest_target_actor_id: Option<i64>` to `ClientRequest::RollActorCheck` and `NetEvent::RemoteRollActorCheck`.
- Hide self-pushed challenges on the source actor's sheet (`c.source_actor_id != Some(actor_id)`) while keeping them visible to targeted opponents and the GM.
- When resolving a roll on the host/GM side, only enqueue a follow-up Contest when `push_as_contest` is enabled, `!outcome.all_excluded`, `outcome.total > 0`, and (if answering a queued challenge) `outcome.beat_target != Some(false)`. When replying to a challenge with `source_actor_id: Some(src)`, authoritatively target `Some(src)`; for fresh remote Contests, sanitize any supplied `contest_target_actor_id` against `actor_accessible_to(actor, peer_id)` and fall back to `None` so remote clients cannot probe private actor IDs.

## Risks / Trade-offs
- **Two-part `gm_bank_challenges` sections** -> Keeping `gm_challenge_pool` separate from `gm_opposition` prevents accidental pool contamination when rolling standard GM difficulty checks while preserving a unified `Opposition Queue` workflow.
- **No automated sheet mutations** -> Summary flags warn players when Questioning steps down a Value or adds Growth, letting the table apply story-driven rewrites deliberately.
