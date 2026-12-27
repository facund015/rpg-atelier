# Spec Delta

## ADDED Requirements

### Requirement: Scale cantrips dynamically by actor character level
`SpellUpcastScaling` SHALL support `UpcastMode::CharacterLevel` threshold steps evaluated dynamically against the actor's current `level` during `extract_actor_actions`, without mutating stored base dice. v2 cantrip scaling text SHALL be parsed on import, with automatic fallback parsing for previously saved cantrips carrying `upcast_note`.

#### Scenario: Scaling a cantrip automatically across level thresholds in campaign and vault views
- **WHEN** a character with a cantrip such as `Spark Flick` (`1d8` base with character-level steps at levels 5, 11, and 17) renders or rolls at levels 4, 5, 11, 17, and back at 4 in Campaign Characters or Character Vault
- **THEN** `extract_actor_actions` resolves `1d8` at level 4, `2d8` at level 5, `3d8` at level 11, `4d8` at level 17, and reverts to `1d8` at level 4 without re-importing or overwriting stored base dice, while keeping slot upcasting disabled for cantrips

#### Scenario: Parsing single-part, dual-part, and descriptive-only v2 cantrip notes
- **WHEN** v2 cantrips such as `Ember Bolt` (single die tier note), `Toll Shard` (two damage parts with tier totals), and `Beam Lash` (multi-beam descriptive note only) are applied or extracted
- **THEN** `Ember Bolt` and `Toll Shard` produce structured `UpcastMode::CharacterLevel` rules scaling their damage parts by character level, while `Beam Lash` leaves scaling rules empty and preserves its descriptive `upcast_note`
