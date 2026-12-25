# Proposal

## Why

GitHub issue #92 tracks a gap in D&D 5e spellcasting: `render_unified_spellcasting_card` only calls `available_upcast_slots` when `plan_spell_slot_spend` returns `Exhausted`, so players and GMs cannot voluntarily upcast a leveled spell while base-level slots remain. In addition, `available_upcast_slots` omits qualifying Pact Magic slots, cast execution applies no higher-level scaling math, and `crates/atelier-core/src/importers/dndbeyond.rs` does not import D&D Beyond `atHigherLevels` scaling metadata.

## What Changes

- **Voluntary upcasting UI (Campaign and Vault views)**: Add an inline `Upcast` toggle strip beside `Cast` inside the unified `Spellcasting` card whenever higher available standard or Pact Magic slots exist (even while base slots remain). Show live scaled formula previews inside each slot option while preserving fast one-click `Cast` at the default level and direct `Cast L{n}` buttons when base slots are exhausted.
- **Structured scaling and slot helpers (`atelier-core`)**: Add optional `upcast_scaling` (`SpellUpcastScaling`, `UpcastMode::PerSlotLevel` / `AtSlotLevel`, `UpcastTarget::Damage` / `Healing`, `UpcastLevelStep`) and `upcast_note` fields to `SheetAction`, plus pure helpers `available_cast_slots`, `available_upcast_slots`, `plan_spell_slot_spend`, `resolve_action_for_cast_level`, and `scale_formula_by_count`. Apply scaling automatically for both explicit upcasts and automatic higher-level Pact Magic fallback casts.
- **Backwards-compatible P2P slot selection (`atelier-net`)**: Add `#[serde(default)] preferred_slot_is_pact: bool` to `ClientRequest::ExecuteActorAction` and `NetEvent::RemoteExecuteActorAction` so peers can disambiguate a Pact Magic slot from a standard slot at the same level.
- **D&D Beyond scaling import (`atelier-core`)**: Parse `atHigherLevels` metadata (`scaleType` `"spellscale"` and `"spelllevel"`, `higherLevelDefinitions`, `points`, and descriptive notes) from spell modifiers and spell definitions into `SheetAction.upcast_scaling` and `upcast_note`. Ignore `"characterlevel"` scaling for slot upcasting, and refresh or preserve scaling across `merge_dndbeyond_update` and `set_imported_character_edition`.
- **Custom spell editor (`atelier-app`)**: Add a compact optional `Upcast +` input in `render_custom_action_form` for leveled spells so manually authored spells can declare per-slot-level damage or healing scaling.

### Out of Scope

- Character-level cantrip auto-scaling (`scaleType: "characterlevel"`).
- Automatic target-count enforcement on the battlemap canvas.
- Non-`"dnd5e"` system packs.

## Capabilities

### New Capabilities

### Modified Capabilities

- `actions-and-combat-math`: Support voluntary spell upcasting across standard and Pact Magic slots, cast-level formula scaling, cast-level logging, custom spell scaling input, and outbound D&D Beyond slot sync for upcast spends.
- `dndbeyond-importer`: Import higher-level spell scaling metadata (`atHigherLevels`) from D&D Beyond v5 payloads and carry it through re-import merges and edition switching.

## Impact

- `crates/atelier-core/src/combat.rs` — New upcast scaling types, formula merging/scaling, Pact-aware slot enumeration and planning, and unit tests.
- `crates/atelier-core/src/importers/dndbeyond.rs` — `atHigherLevels` extraction, merge diff tracking, edition preservation, and unit tests.
- `crates/atelier-net/src/protocol.rs` and `crates/atelier-net/src/session.rs` — Optional `preferred_slot_is_pact: bool` on `ExecuteActorAction`.
- `crates/atelier-app/src/main.rs` — Inline `Upcast` strip in `render_unified_spellcasting_card`, scaling during `execute_actor_action_authoritative` and `execute_vault_action`, custom spell `Upcast +` field, and headless UI tests.
- Zero schema migrations required: new `SheetAction` fields use `#[serde(default, skip_serializing_if = ...)]`, and existing spell JSON remains valid.
