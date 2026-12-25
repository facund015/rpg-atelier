# Tasks

## 1. Core Upcast Scaling and Slot Helpers

- [x] 1.1 Add `UpcastMode`, `UpcastTarget`, `UpcastLevelStep`, `SpellUpcastScaling`, and optional `upcast_scaling` / `upcast_note` fields (with `#[serde(default, skip_serializing_if = ...)]`) to `SheetAction` and `parse_action_entry` in `crates/atelier-core/src/combat.rs`; verify existing action JSON deserializes cleanly with `cargo test -p atelier-core`.
- [x] 1.2 Implement `scale_formula_by_count`, `combine_dice_formulas`, `resolve_action_for_cast_level`, `available_cast_slots`, Pact-aware `available_upcast_slots`, and `preferred_is_pact` support on `plan_spell_slot_spend` in `crates/atelier-core/src/combat.rs`; add unit tests covering same-die merging, mixed-die fallback, `PerSlotLevel` / `AtSlotLevel` scaling, healing scaling, and Pact vs standard slot precedence, verified via `cargo test -p atelier-core`.

## 2. D&D Beyond Scaling Import

- [x] 2.1 Parse `atHigherLevels` (`scaleType: "spellscale"` and `"spelllevel"`, `higherLevelDefinitions`, `points`, and HTML-stripped `details` notes) from spell modifiers and spell definitions in `crates/atelier-core/src/importers/dndbeyond.rs`, skipping `"characterlevel"` scaling for slot upcasting; add `upcast_scaling` and `upcast_note` to `action_fields_changed` and verify existing custom spell scaling is preserved across `merge_dndbeyond_update` and `set_imported_character_edition`.
- [x] 2.2 Add unit tests in `crates/atelier-core/src/importers/dndbeyond.rs` covering synthetic `"spellscale"`, `"spelllevel"`, descriptive-only notes, skipped `"characterlevel"` cantrips, merge diff detection, and edition switching; verify via `cargo test -p atelier-core`.

## 3. Network Protocol Disambiguation

- [x] 3.1 Add `#[serde(default)] preferred_slot_is_pact: bool` to `ClientRequest::ExecuteActorAction` (`crates/atelier-net/src/protocol.rs`) and mirror it in `NetEvent::RemoteExecuteActorAction` (`crates/atelier-net/src/session.rs`); verify backwards-compatible deserialization and Pact flag forwarding via `cargo test -p atelier-net -- --test-threads=1`.

## 4. App UI, Execution Scaling, and Custom Spell Editor

- [x] 4.1 Update `execute_actor_action`, `execute_actor_action_authoritative`, `execute_vault_action`, `CharSheetDeferredOps`, and remote event handling in `crates/atelier-app/src/main.rs` to forward `preferred_slot_is_pact`, resolve the spent slot level, apply `resolve_action_for_cast_level` (including automatic higher-level Pact Magic fallback casts), log the cast slot and any `upcast_note`, and trigger outbound D&D Beyond sync flags.
- [x] 4.2 Update `render_unified_spellcasting_card` in `crates/atelier-app/src/main.rs` with `upcast_action_id` toggle state, an inline `Upcast` button beside `Cast` when higher slots (or same-level Pact slots) exist, a `horizontal_wrapped` inline slot strip showing live scaled formula previews, direct `Cast L{n}` / `Cast Pact L{n}` buttons when base slots are exhausted, and scaling hint tags; add the optional `Upcast +` input to `render_custom_action_form` for leveled spells.
- [x] 4.3 Add and update headless UI tests in `crates/atelier-app/src/main.rs` covering Campaign and Character Vault voluntary upcasting while base slots remain, live scaled previews without narrow-drawer overflow, explicit Pact vs standard slot choice, automatic Pact fallback scaling, custom spell `Upcast +` persistence/execution, and D&D Beyond outbound sync dirty flags; verify via `cargo test -p atelier-app`.

## 5. Integration Verification

- [x] 5.1 Run `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, `cargo build --workspace`, and `openspec validate --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Archive the change with `openspec-archive-change` and update main specs after implementation and verification pass.
- Commit, push, and open a PR onto `main` referencing GitHub issue #92.
