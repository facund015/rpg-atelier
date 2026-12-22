# Design

## Context

See `proposal.md` for motivation and scope. On `"dnd5e"` sheets today:
- `crates/atelier-core/src/importers/dndbeyond.rs` implements `extract_spell_and_pact_slots` (lines 3283–3506). It calls `cls.pointer("/subclassDefinition/spellRules").or_else(|| cls.pointer("/definition/spellRules"))`, which stops on `Some(&Value::Null)` when D&D Beyond emits `"spellRules": null` for non-casting subclasses, and applies `overrideSpellSlots` entries whenever `n >= 0`, allowing default zero entries to wipe derived slot maximums.
- `crates/atelier-app/src/main.rs` splits spell and slot controls across `render_dnd5e_slots_and_rests_bar` (line 21785), `render_char_combat_and_inventory` (line 19955, rendering `Actions, Spells & Features`), and the raw `"spellcasting"` section from `crates/atelier-core/src/packs/dnd5e.json` rendered by `render_pack_sections_subset` (line 21963).
- `execute_actor_action_authoritative` (line 6824) already decrements per-spell `uses_max` and persists through `save_and_broadcast_actor_update` (line 4152), which triggers `notify_ddb_outbound_if_owned` for GM-owned linked characters. Remote players receive `ActorUpserted` and trigger `notify_ddb_outbound_if_owned` at line 9608.

## Goals / Non-Goals

**Goals:**
- Repair D&D Beyond spell and Pact Magic slot extraction across fresh imports, update merges, and live inbound syncs without changing the `dnd5e.json` schema.
- Provide one clear home (`Spellcasting`) for casting stats, slots, and spells on `"dnd5e"` sheets, keeping `Actions & Features` focused on weapon/custom attacks, active features, passive traits, defenses, and targets, and simplifying the top bar to `Rests`.
- Automatically spend a spell or Pact Magic slot on leveled spell casts and push the spent count to D&D Beyond via existing `ddb_sync` hooks.

**Non-Goals:**
- Redesigning `Character Identity` (deferred to `dnd5e-character-identity-overhaul`).
- Changing `dnd5e.json` schema fields or `dnd5e.rhai` derived keys.
- Adding new network endpoints, crates, or WebView dependencies.

## Decisions

### 1. Null-safe `spellRules` lookup and positive-only `overrideSpellSlots`
- Add `resolve_class_spell_rules(cls: &Value) -> Option<&Value>` checking `/subclassDefinition/spellRules` first, but accepting it only when it is a JSON object with a non-empty `levelSpellSlots` array (or `isPactMagic == true`, or non-null `multiClassSpellSlotDivisor`); otherwise fall back to `/definition/spellRules` when non-null.
- Add `level_spell_slots_row(spell_rules: &Value, cls_lvl: i64) -> Option<&[Value]>` supporting both 21-row tables (0-indexed: index `cls_lvl`) and 20-row tables (1-indexed: index `cls_lvl - 1`).
- Use `resolve_class_spell_rules` for `is_pact`, `can_cast`, single-caster derivation, and multiclass divisor/rounding lookups.
- In `overrideSpellSlots`, change `.filter(|&n| n >= 0)` to `.filter(|&n| n > 0)` so default zeroed override rows do not erase derived class slots.
- **Alternative considered**: Ignoring `overrideSpellSlots` altogether. Rejected because real custom positive overrides must still apply.

### 2. Shared slot-spend planning and mutation helpers in `atelier-core/src/combat.rs`
- Add:
  - `pub enum SpellSlotSpend { Standard { level: u8 }, Pact { level: u8 } }`
  - `pub enum SpellSlotPlan { NotRequired, Exhausted { min_level: u8 }, Spend(SpellSlotSpend) }`
  - `pub fn sheet_has_any_spell_slots(sheet_json: &str) -> bool`
  - `pub fn plan_spell_slot_spend(sheet_json: &str, min_level: u8, preferred_level: Option<u8>) -> SpellSlotPlan`
  - `pub fn available_upcast_slots(sheet_json: &str, min_level: u8) -> Vec<SpellSlotSpend>`
  - `pub fn spend_spell_slot(sheet_json: &str, spend: SpellSlotSpend) -> Option<String>`
- Precedence for `plan_spell_slot_spend` when `preferred_level` is `None`:
  1. Exact standard slot (`spell_slot_{min_level}_max > used`).
  2. Qualifying Pact Magic slot (`pact_slot_level >= min_level` and `pact_slot_max > pact_slot_used`).
  3. Otherwise `SpellSlotPlan::Exhausted { min_level }`.
- When `preferred_level` is `Some(lvl)` (from an explicit `Cast L{n}` upcast button), prefer standard slot at `lvl`, then qualifying Pact Magic slot if `pact_slot_level == lvl`.
- Skip slot spending completely when:
  - `action.category != "spell"` and `action.source_array_key.as_deref() != Some("sheet_spells")`,
  - `action.spell_level.unwrap_or(0) <= 0` (cantrip or unleveled),
  - `action.uses_max.is_some()` (per-spell limited use takes precedence), or
  - `!sheet_has_any_spell_slots(&actor.sheet_json)` (untracked/manual sheet).
- **Alternative considered**: Auto-upcasting silently when the exact slot is empty. Rejected because players frequently want to choose whether to burn a higher-level slot or Pact slot explicitly.

### 3. Unified `Spellcasting` card & `Actions & Features` split in `atelier-app/src/main.rs`
- Keep `dnd5e.json` `"spellcasting"` section unchanged so SQLite tables, Rhai derived values, Character Vault, and Offline Draft editors stay backwards-compatible.
- In the live `"dnd5e"` Characters tab (`render_characters_tab`), skip rendering the raw `"spellcasting"` pack section inside `render_pack_sections_subset` (using an exclusion predicate on `section.id != "spellcasting"` when `pack.manifest.id == DEFAULT_SYSTEM_ID`).
- Rename `render_dnd5e_slots_and_rests_bar` to render `Rests` (`Short Rest` / `Long Rest`) without duplicating slot trackers on the live Characters tab; keep optional slot trackers in the standalone Character Vault view where the unified `Spellcasting` card is not rendered.
- In `render_char_combat_and_inventory`:
  - Partition `sheet_actions` into `spell_actions` (`category == "spell"` or `source_array_key == Some("sheet_spells")`) and `non_spell_actions`.
  - Render `Actions & Features (...)` from `non_spell_actions` (active actions + `Passive Features & Traits (N)` + `Defenses`). Limit `+ Custom` inside this card to `Attack` and `Feature`.
  - Render the unified `Spellcasting` card for `DEFAULT_SYSTEM_ID` (immediately after `Actions & Features`):
    - CollapsingHeader titled `Spellcasting` (showing concise count/slot badge when collapsed, e.g., `Spellcasting (4 spells)` or `Spellcasting`). Default open when `!spell_actions.is_empty() || has_any_slots`.
    - Stat bar: `spellcasting_ability` selector (`INT`/`WIS`/`CHA`), `spell_misc_bonus` drag value, derived `Atk +{n}`, derived `DC {n}`, and `Concentrating` toggle.
    - Slot controls (remaining count, inline editable max `DragValue`, `-`/`+` spend/restore) live directly inside each leveled spell header (`{rem} / [{max}] [-][+]`, and `Pact L[{plvl}] {rem} / [{max}] [-][+]` inline at the Pact level or on a compact sub-row if sharing a level with standard slots), including slot-only headers and editable zero-max headers that hold spells. There is no separate `Edit Slot Max` section; when `pact_slot_max == 0`, a compact `+ Pact` button sits next to `+ Spell` in the top casting stats row.
    - `+ Spell` toggle opening the custom action form pre-scoped to `category = "spell"` with an explicit `Level` (`0..=9`) input.
    - Level-grouped spell rows: `Cantrips` (`0` or `None`), `Level 1`, `Level 2`, ..., each showing existing `Prep`/`Ritual`/`Conc`/attack/save/damage/heal/uses tags, `Cast` (auto-spending slot if applicable; disabled or showing `Cast L{n}` upcast buttons when the exact slot is empty and higher slots remain), `Reset`, `?`, `×`, and expandable description.
- Add `cast_slot_override: Option<SpellSlotSpend>` (or `ClientRequest::ExecuteActorAction` compatibility note — see below) so `execute_actor_action_authoritative` spends the slot before rolling attack/save/damage/healing, logs the slot spent in the combat status line, and persists via `save_and_broadcast_actor_update`.
- **Note on remote players**: Avoid breaking the wire protocol unnecessarily if possible. When a remote player clicks `Cast L{n}` (explicit upcast) or normal `Cast`:
  - Option A: Add optional `#[serde(default)] slot_spend: Option<SpellSlotSpend>`? Check existing `ClientRequest::ExecuteActorAction` (wire protocol uses postcard/bincode or serde JSON — if non-self-describing, adding a field is fine on matching client/host versions, matching how prior phases evolved `protocol.rs`). Better yet, keep `execute_actor_action_authoritative` reading an optional `slot_override: Option<u8>` only on `AtelierApp`, or update `ClientRequest::ExecuteActorAction` cleanly with `preferred_slot_level: Option<u8>` and test roundtrip in `atelier-net`. Let's include `preferred_slot_level: Option<u8>` in `ClientRequest::ExecuteActorAction` so remote players can also upcast authoritatively.

### 4. Outbound D&D Beyond sync guarantee
- `save_and_broadcast_actor_update` persists `actor.sheet_json`, broadcasts `ActorUpserted`, and calls `notify_ddb_outbound_if_owned(local_id, prev_sheet_json, &saved.sheet_json)` for GM-owned actors.
- Remote player receipt of `ActorUpserted` (line 9608) calls `notify_ddb_outbound_if_owned` for player-owned actors.
- `DdbSyncSnapshot::from_sheet_json` already diffs `spell_slot_1..=9_used` and `pact_slot_used` and dispatches `PUT /spell/slots` and `PUT /spell/pact-magic`. No new `ddb_sync` endpoint code is needed.

## Risks / Trade-offs

- **Previously imported characters still show 0 slots** -> Users must run `Update from D&D Beyond` (or live inbound sync) once after updating to backfill repaired `spell_slot_*_max` / `pact_slot_max`.
- **Wire format change on `ClientRequest::ExecuteActorAction`** -> Only needed if remote players explicitly upcast; both peers in a session run the same version, matching prior phase changes (`SubmitExternalRoll`, etc.). Add a roundtrip test in `atelier-net`.
- **Existing tests checking `"Actions, Spells & Features"` or `"Rests & Spell Slots"`** -> Update those test assertions to `"Actions & Features"` and `"Spellcasting"` in the same change so the suite stays green.
- **Standalone Character Vault / Offline Draft views** -> Standalone Character Vault now reuses the same shared `Checks & Rolls`, compact `Rests`, `Actions & Features`, unified `Spellcasting` (with inline level-header slots and auto slot spend), `Defenses`, and `Inventory & Currency` cards (omitting live campaign-only targeting, contests, `+ Coins`, and `Transfer`). Offline Draft views keep the unchanged pack schema.
