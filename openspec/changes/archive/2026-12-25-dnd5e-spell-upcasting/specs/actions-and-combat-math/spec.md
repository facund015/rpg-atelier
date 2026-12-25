# Spec Delta

## ADDED Requirements

### Requirement: Support voluntary spell upcasting and cast-level scaling on D&D 5e sheets
On `"dnd5e"` sheets in both campaign and Character Vault views, leveled spells SHALL be castable at any available standard or qualifying Pact Magic slot at or above `spell_level`, even while base slots remain. Casting at a higher level SHALL apply structured `upcast_scaling`, record the cast slot and any `upcast_note`, allow optional scaling on custom spells, and propagate slot spends via D&D Beyond outbound sync.

#### Scenario: Voluntarily upcasting while base slots remain scales damage and syncs the higher slot
- **WHEN** a caster with both level 1 and level 2 standard slots opens `Upcast` on a level 1 spell such as `Ember Ray` with per-slot-level damage scaling and chooses the level 2 slot
- **THEN** the UI previews the scaled formula before casting, casting increments `spell_slot_2_used` without spending a level 1 slot, the executed roll applies the scaled formula and logs the cast slot level, and outbound D&D Beyond sync flags `spell_slots`

#### Scenario: Pact Magic slot choice and automatic fallback apply upcast scaling
- **WHEN** a caster casts a level 1 spell such as `Tide Mend` using either an explicitly chosen Pact Magic level 3 slot (even if a standard level 3 slot is also available) or an automatic Pact Magic fallback when level 1 standard slots are empty
- **THEN** the cast decrements `pact_slot_used` rather than standard slots, applies level 3 scaling and any `upcast_note`, logs the Pact slot level, and outbound D&D Beyond sync flags `pact_magic`

#### Scenario: Authoring a custom leveled spell with upcast scaling
- **WHEN** a user creates a custom leveled spell such as `Frost Nova` with a per-slot-level `Upcast +` dice expression in Campaign or Character Vault view and casts it at a higher slot
- **THEN** the scaling metadata persists on the spell action and applies automatically on upcast
