## ADDED Requirements

### Requirement: Preserve external action references, spell metadata, and apply short and long rests
`SheetAction` SHALL support optional `external_ref` (`id`, `entity_type_id`) and optional spell metadata (`spell_level`, `prepared`, `ritual`, `concentration`), preserving them through serialization and sheet updates. The combat module SHALL provide short and long rest operations that restore eligible resources and reset action uses according to recharge tag and edition while leaving `"None"` recharge counters unchanged.

#### Scenario: Preserving optional external references and spell metadata on sheet actions
- **WHEN** a spell action carrying `external_ref`, `spell_level`, `prepared`, `ritual`, and `concentration` is stored via `upsert_custom_sheet_action` and read back via `extract_actor_actions`
- **THEN** all optional fields round-trip intact while legacy action JSON omitting them continues to deserialize cleanly

#### Scenario: Applying short and long rests to a sheet with slots, hit dice, and recharge counters
- **WHEN** a short rest or long rest runs on a `"dnd5e"` sheet (`"2014"` or `"2024"`) containing depleted spell slots, Pact Magic slots, hit dice, HP, temp HP, death saves, exhaustion, and `"Short Rest"`, `"Long Rest"`, `"Dawn"`, and `"None"` recharge actions
- **THEN** short rest resets Pact Magic slots and `"Short Rest"` counters, long rest resets HP, temp HP, death saves, spell slots, Pact Magic slots, eligible recharge counters, edition-appropriate hit dice, and exhaustion decrement, and `"None"` recharge counters remain untouched
