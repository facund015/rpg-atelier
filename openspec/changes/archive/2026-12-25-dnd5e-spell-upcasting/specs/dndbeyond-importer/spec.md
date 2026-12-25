# Spec Delta

## ADDED Requirements

### Requirement: Import higher-level spell scaling metadata from D&D Beyond JSON
The D&D Beyond importer SHALL parse `atHigherLevels` (`scaleType` `"spellscale"` and `"spelllevel"`, `higherLevelDefinitions`, `points`, and descriptive notes) from spell modifiers and spell definitions into `SheetAction.upcast_scaling` and `upcast_note`. It SHALL ignore `"characterlevel"` scaling for slot upcasting and refresh or preserve these fields across `merge_dndbeyond_update` and `set_imported_character_edition`.

#### Scenario: Importing spellscale and spelllevel entries while skipping characterlevel cantrips
- **WHEN** a D&D Beyond v5 payload includes a `"spellscale"` spell with modifier/definition dice scaling, a `"spelllevel"` spell with threshold `higherLevelDefinitions` or `points` entries, and a `"characterlevel"` cantrip
- **THEN** the importer populates structured `upcast_scaling` (and `upcast_note` when descriptive text is present) on the leveled spells, leaves `"characterlevel"` cantrip slot scaling empty, and emits no import failure

#### Scenario: Re-importing and switching editions preserves scaling accurately
- **WHEN** a character with both a D&D Beyond-imported spell and a custom spell containing `upcast_scaling` runs `merge_dndbeyond_update` and `set_imported_character_edition`
- **THEN** the D&D Beyond spell refreshes its scaling and `upcast_note` (detecting changes in the diff summary), the custom spell preserves its scaling unchanged, and edition switching retains all scaling fields
