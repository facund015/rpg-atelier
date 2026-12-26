# Spec Delta

## MODIFIED Requirements

### Requirement: Populate and manage structured actions, spells, features, and defenses on sheets
`apply_entry_to_sheet` SHALL map compendium spells, weapons, charged/effect items, feats, traits, classes, species, and backgrounds into normalized `SheetAction` arrays using canonical `save_ability`, `activation`, `recharge`, and `uses_max`. Action parsing SHALL resolve symbolic formula tokens, live weapon attack/damage bonuses (finesse, thrown-as-melee, magic bonuses), PF2e AC/DC fallbacks, and spell-only `spell_level`. Long rests SHALL reset `"Daily"`/`"Day"` recharges.

#### Scenario: Pulling compendium entries and adding custom actions onto an actor sheet
- **WHEN** a compendium spell entry, weapon item entry, and feature entry are applied to a character sheet, or the user switches between `Attack`, `Save`, and `None` resolution modes and selects a deterministic damage type in `+ Custom` or `Defenses`
- **THEN** `extract_actor_actions` returns executable entries with resolved attack bonuses OR saving-throw DCs (never both), deterministic damage types, and use counters while preserving compendium provenance

#### Scenario: Applying v2 spells, weapons, symbolic formulas, and scoped sub-effects
- **WHEN** a v2 spell (`Ember Bolt` with `spell_level: 3`, `upcast_scaling`, `upcast_note`, or `Tide Mend` with `spell_mod`), a finesse or thrown magic weapon, a feat with `effects[]`, and a Daily feature are applied to a PC sheet
- **THEN** `Ember Bolt` keeps `spell_level: 3` and `prepared: true`, `Tide Mend` resolves `spell_mod` dynamically, weapons apply STR/DEX/finesse + magic bonuses with `activation: "Action"` and keep thrown weapons melee, sub-effects stay scoped without clobbering existing `external_ref` or `uses_remaining`, and Long Rest resets `"Daily"` counters

#### Scenario: Resolving PF2e derived AC/DC keys and bonus-free derived spell snapshots
- **WHEN** a Pathfinder actor with `derived.ac_total` and `derived.spell_dc` executes actions, or a campaign derives `campaign-characters` snapshots from a PC carrying `Ember Bolt`
- **THEN** PF2e combat resolves target AC and save DC from `derived.ac_total`/`ac` and `spell_dc`/`class_dc`, and derived PC spell snapshots omit PC-specific baked `attack_bonus` and `save_dc`
