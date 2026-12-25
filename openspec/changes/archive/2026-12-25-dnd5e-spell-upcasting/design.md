# Design

## Context

See `proposal.md` for motivation and issue #92 scope. Today, `SheetAction` in `crates/atelier-core/src/combat.rs` stores `spell_level` plus base `damage_parts` and `healing_formula`, with no representation of higher-level scaling. `available_upcast_slots` returns only standard slots above `min_level` and omits Pact Magic slots, while `render_unified_spellcasting_card` in `crates/atelier-app/src/main.rs` invokes it only when `plan_spell_slot_spend` returns `Exhausted`. `ClientRequest::ExecuteActorAction` in `crates/atelier-net/src/protocol.rs` carries `preferred_slot_level: Option<u8>` without distinguishing a Pact Magic slot from a standard slot at the same level.

## Goals / Non-Goals

**Goals:**
- Support voluntary upcasting for any available standard or qualifying Pact Magic slot at or above `spell_level`, including when base slots remain.
- Represent both per-slot-level and threshold-step scaling cleanly on `SheetAction` with zero migration for existing character JSON.
- Apply scaling identically in Campaign authoritative execution, remote player requests, and local Character Vault execution, including automatic higher-level Pact Magic fallback casts.
- Import D&D Beyond `atHigherLevels` scaling metadata cleanly without bundling any third-party rules text.

**Non-Goals:**
- Cantrip character-level scaling (`scaleType: "characterlevel"`).
- Complex expression AST evaluation or automated target-count enforcement.
- Non-`"dnd5e"` system pack changes.

## Decisions

### 1. Structured upcast data model on `SheetAction`
Add optional fields with `#[serde(default, skip_serializing_if = ...)]` to `SheetAction` in `crates/atelier-core/src/combat.rs`:
- `upcast_scaling: Vec<SpellUpcastScaling>`
- `upcast_note: Option<String>`

Types:
- `UpcastMode`: `PerSlotLevel` (`"per_slot_level"`), `AtSlotLevel` (`"at_slot_level"`).
- `UpcastTarget`: `Damage { part_index: usize }`, `Healing`.
- `UpcastLevelStep`: `{ slot_level: u8, formula: String }`.
- `SpellUpcastScaling`:
  - `mode: UpcastMode`
  - `target: UpcastTarget`
  - `per_level_step: u8` (default `1` for `PerSlotLevel`)
  - `formula: Option<String>` (used by `PerSlotLevel`)
  - `steps: Vec<UpcastLevelStep>` (used by `AtSlotLevel`, sorted by `slot_level`; highest step with `slot_level <= cast_level` applies)

Rationale: Handles both uniform per-slot scaling (e.g., `+1d6` per slot above base) and threshold overrides (e.g., fixed formula at slot levels 3, 5, 7) without parsing prose at cast time. Alternative rejected: regex-parsing free-text descriptions on cast, which is brittle and unnecessary when structured data is available.

### 2. Formula scaling and safe merging helper
Implement `scale_formula_by_count(formula: &str, count: u32) -> String` and `combine_dice_formulas(base: &str, extra: &str) -> String` in `crates/atelier-core/src/combat.rs`:
- Parse simple `NdX[±K]` or integer `K` terms via a small pure parser (no regex dependency).
- When `base` and `extra` share the same die size `X` (or one is a flat constant), merge cleanly into `(N+M)dX[±(K+C)]`.
- Otherwise fall back to `"{base} + {extra}"`, which `dice::evaluate` and D&D Beyond Game Log `DdbRollEntry` already parse directly.
- Implement `resolve_action_for_cast_level(action: &SheetAction, cast_level: u8) -> SheetAction` returning a cloned action with scaled `damage_parts` and `healing_formula` when `cast_level > base_level`.

### 3. Pact-aware slot enumeration and P2P disambiguation
- Extend `plan_spell_slot_spend(sheet, min_level, preferred_level, preferred_is_pact)` in `crates/atelier-core/src/combat.rs`:
  - When `preferred_is_pact` is true, require an available Pact Magic slot matching `preferred_level` (if `Some(pref)`) or `>= min_level` (if `None`).
  - When `preferred_level` is `Some(pref)` and `preferred_is_pact` is false, keep existing standard-first, Pact-same-level fallback behavior.
- Add `available_cast_slots(sheet, min_level) -> Vec<SpellSlotSpend>` returning all available slots `>= min_level` (standard and qualifying Pact Magic ordered by level, standard before Pact when equal). Keep `available_upcast_slots(sheet, min_level)` returning strictly `> min_level` (now including qualifying Pact Magic slots) so existing callers stay clean.
- Add `#[serde(default)] preferred_slot_is_pact: bool` to `ClientRequest::ExecuteActorAction` (`crates/atelier-net/src/protocol.rs`) and `NetEvent::RemoteExecuteActorAction` (`crates/atelier-net/src/session.rs`). Existing JSON/wire frames without the field deserialize safely as `false`.

### 4. Inline `Upcast` strip in the unified `Spellcasting` card
Keep the default 1-click `Cast` button unchanged on every spell row for speed. Track `upcast_action_id: Option<String>` on `AtelierApp`.
- When higher slots exist (`available_upcast_slots` is non-empty, or a Pact slot exists at a level matching standard slots) and the spell is not exhausted, render a compact `Upcast` toggle button beside `Cast`.
- Clicking `Upcast` opens an inline `horizontal_wrapped` strip directly beneath the spell row listing each available slot option as a button with a live scaled preview (for example, `L2 · 4d6 Fire` or `Pact L3 · 5d6 Fire`, or just `L2` / `Pact L3` when the spell has no structured scaling). Clicking an option executes the action with `(Some(level), is_pact)` and closes the strip.
- When base slots are exhausted, keep direct `Cast L{n}` / `Cast Pact L{n}` buttons right on the row so exhausted casters still cast in one click.

Rationale: Narrow two-column drawers (`~275 px` per column at `580 px` drawer width) cannot fit multiple `Cast L{n}` buttons inline on every spell row without overflowing. A wrapped inline strip keeps rows compact and matches existing `expanded_action_id` disclosure patterns.

### 5. D&D Beyond `atHigherLevels` extraction
In `crates/atelier-core/src/importers/dndbeyond.rs` (`parse_dndbeyond_spell`):
- Read `atHigherLevels` from each damage/healing modifier first (mapping directly to `UpcastTarget::Damage { part_index }` or `UpcastTarget::Healing`), then fall back to `definition.atHigherLevels`.
- Inspect `scaleType`:
  - `"spellscale"` -> `UpcastMode::PerSlotLevel`, reading `higherLevelDefinitions` (or `points`) entry `dice`/`die` via `format_dndbeyond_dice`, or flat numeric `value` when `details` is empty on a damage/healing modifier.
  - `"spelllevel"` -> `UpcastMode::AtSlotLevel`, collecting `(level, formula)` steps sorted by `slot_level`.
  - `"characterlevel"` or `null` -> skip structured slot scaling.
- Concatenate non-empty `details` strings into `upcast_note` (HTML-stripped, deduplicated). When `definition.atHigherLevels` contains only descriptive `points`/`special`/`additionalTargets` notes with no dice scaling, store them in `upcast_note` so players still see them on upcast.
- Add `upcast_scaling` and `upcast_note` to `action_fields_changed` so `merge_dndbeyond_update` reports scaling updates in its diff summary while preserving custom spell scaling unchanged. Because `set_imported_character_edition` retains `sheet_spells` wholesale, scaling persists across edition toggles automatically.

### 6. Custom spell `Upcast +` editor
In `render_custom_action_form` (`crates/atelier-app/src/main.rs`), add an optional single-line `Upcast +` field (shown only in spell mode when spell level `> 0`), e.g. hint `1d6` or `1d8`. On save, if non-empty, attach a `PerSlotLevel` `SpellUpcastScaling` targeting `Healing` when `healing_formula` is set without `damage_parts`, or `Damage { part_index: 0 }` otherwise.

## Risks / Trade-offs

- **Incomplete upstream D&D Beyond `typeId` documentation** → Prefer explicit `dice`/`die` payloads tied to damage/healing modifiers, use flat `value` only when `details` is empty on a damage/healing modifier, and preserve ambiguous entries as `upcast_note` text instead of applying wrong math.
- **Narrow drawer horizontal overflow** → Place voluntary upcast buttons inside a `horizontal_wrapped` strip below the spell row rather than inline inside the right-to-left header row.
- **Wire protocol mismatch between old/new peers** → Default `preferred_slot_is_pact` via `#[serde(default)]` to preserve backwards-compatible deserialization.
