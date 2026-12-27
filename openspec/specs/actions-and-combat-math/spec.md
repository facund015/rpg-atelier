# actions-and-combat-math Specification

## Purpose

Defines executable sheet actions, spells, and features, target selection, automated damage and healing resolution (critical dice doubling, defenses, and temporary HP), saving-throw contest queuing and auto-resolution, multi-entity player Contest targeting, and structured combat log rendering in a resizable HUD log window.

## Requirements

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

### Requirement: Execute targeted actions with automated resistance, vulnerability, immunity, and temp HP math
The system SHALL allow selecting one or more targets from public campaign entities or active map selection and executing attacks, direct damage actions, or healing actions authoritatively on the host, doubling damage dice on natural-20 critical hits, applying per-packet immunity/resistance/vulnerability multipliers and `temp_hp` absorption, syncing `TokenHealthBar` state over P2P, and appending privacy-safe combat audit log entries.

#### Scenario: Executing an attack against a resistant and temporary-HP target
- **WHEN** a character executes a weapon attack hitting a target creature that has resistance to one damage type, vulnerability to another, and positive `temp_hp`
- **THEN** the host applies each damage packet multiplier against the target's `DefenseProfile`, absorbs damage from `temp_hp` before `hp`, persists and broadcasts the updated actor and `TokenHealthBar`, and logs the breakdown without disclosing hidden enemy HP totals

### Requirement: Queue and auto-resolve saving-throw Contests
When an executed action specifies a saving throw, the system SHALL roll any damage once, queue a per-target `OppositionChallenge` carrying `PendingSaveEffect`, surface a one-click save prompt on the target's queue (or GM queue for NPCs/Monsters), and resolve full, half-on-success, or zero damage plus defense modifiers when the target rolls their saving throw.

#### Scenario: Queuing a save spell and resolving half damage on success
- **WHEN** a caster executes a save-based spell against two targets and a target succeeds on the prompted saving throw against a save-half effect
- **THEN** the queued challenge dequeues, half damage (then defense modifiers) is applied to the target's `temp_hp` and `hp`, and the combat log records both the save result and net damage applied

### Requirement: Allow players to push Contests against GM, PCs, NPCs, or Monsters
The system SHALL expose the `Contest Target` selector to both the GM and remote players using privacy-safe `PublicTarget` summaries (`GM (General)`, PCs, visible NPCs, and visible Monsters while omitting hidden GM actors), route player pushes to the targeted PC's queue or the GM Opposition Queue, and provide the GM with a responder selector (`GM Opposition` or any NPC/Monster) to answer queued challenges directly.

#### Scenario: Remote player pushing a Contest against a visible monster and GM answering with that responder
- **WHEN** a remote player pushes a Contest roll targeting `"GM (General)"` or a visible Monster token while an unrevealed hidden Monster exists in the campaign
- **THEN** only visible campaign entities appear in the player's `Contest Target` dropdown, the host routes the challenge to the GM queue, and the GM answers it using the chosen NPC/Monster or GM responder with escalation back to the challenger on success

### Requirement: Render scannable structured combat logs in a horizontally resizable HUD log window
The system SHALL serialize action, save, and contest outcomes into structured multi-line combat log entries (`format_combat_log_entry` / `parse_combat_log_content`), avoid emitting duplicate raw roll entries when resolving saving throws, render outcome badges (`HIT`, `CRIT`, `MISS`, `SAVED`, `FAILED`, `DMG`, `HEAL`, `ROLL`, `USED`, `DC ...`) and breakdowns cleanly in both compact and expanded log views, and allow horizontally resizing the right-anchored HUD session log window via a left-edge drag handle with viewport clamping and double-click width reset.

#### Scenario: Resizing the session log window while viewing structured combat outcomes
- **WHEN** an attack or saving-throw action resolves and the user drags the left-edge resize handle of the HUD session log window or double-clicks it
- **THEN** the log displays one structured card per outcome without duplicate save roll entries, widens or narrows within viewport-safe bounds while remaining right-anchored without overlapping top HUD controls, and resets to default width on double-click

### Requirement: Preserve external action references, spell metadata, and apply short and long rests
`SheetAction` SHALL support optional `external_ref` (`id`, `entity_type_id`) and optional spell metadata (`spell_level`, `prepared`, `ritual`, `concentration`), preserving them through serialization and sheet updates. The combat module SHALL provide short and long rest operations that restore eligible resources and reset action uses according to recharge tag and edition while leaving `"None"` recharge counters unchanged.

#### Scenario: Preserving optional external references and spell metadata on sheet actions
- **WHEN** a spell action carrying `external_ref`, `spell_level`, `prepared`, `ritual`, and `concentration` is stored via `upsert_custom_sheet_action` and read back via `extract_actor_actions`
- **THEN** all optional fields round-trip intact while legacy action JSON omitting them continues to deserialize cleanly

#### Scenario: Applying short and long rests to a sheet with slots, hit dice, and recharge counters
- **WHEN** a short rest or long rest runs on a `"dnd5e"` sheet (`"2014"` or `"2024"`) containing depleted spell slots, Pact Magic slots, hit dice, HP, temp HP, death saves, exhaustion, and `"Short Rest"`, `"Long Rest"`, `"Dawn"`, and `"None"` recharge actions
- **THEN** short rest resets Pact Magic slots and `"Short Rest"` counters, long rest resets HP, temp HP, death saves, spell slots, Pact Magic slots, eligible recharge counters, edition-appropriate hit dice, and exhaustion decrement, and `"None"` recharge counters remain untouched

### Requirement: Separate Actions & Features from a unified Spellcasting section on D&D 5e sheets
On `"dnd5e"` sheets in both campaign and Character Vault views, the system SHALL split spells out of `Actions & Features` into a unified `Spellcasting` card, omitting the raw `"spellcasting"` pack section and separate slot rows (leaving `Rests`). The card SHALL hold casting stats, `+ Spell`, `+ Pact`/`- Pact`, and level-grouped spells with inline editable slot controls in each level header, collapsed by default when empty.

#### Scenario: Rendering unified Spellcasting and Actions & Features without duplicate controls
- **WHEN** a `"dnd5e"` character sheet with attacks, features, spells, and non-zero standard or Pact Magic slots renders in the Characters tab
- **THEN** `Actions & Features` displays attacks and features (with `+ Custom` limited to `Attack` and `Feature`), `Rests` displays only `Short Rest` and `Long Rest`, the raw 10-row pack `Spellcasting` section and separate `Edit Slot Max` section are omitted, and the unified `Spellcasting` card shows casting stats and spells grouped by level (`Cantrips`, `Level 1`, ...) with interactive remaining and inline-editable max standard and Pact Magic slot controls inside each spell level header (including slot-only headers and zero-max headers that contain spells)

#### Scenario: Collapsing Spellcasting by default for non-casters
- **WHEN** a `"dnd5e"` character sheet has no imported or custom spells and zero standard and Pact Magic slots
- **THEN** the unified `Spellcasting` card renders collapsed by default while keeping `+ Spell` and `+ Pact` accessible when expanded

### Requirement: Automatically spend spell or Pact Magic slots on leveled spell cast with D&D Beyond outbound sync
When casting a leveled spell (`spell_level > 0`) without `uses_max` on a sheet with tracked slots, the system SHALL spend an exact standard slot first, then a qualifying Pact Magic slot (`pact_slot_level >= spell_level`), or support explicit `Cast L{n}` upcasts. It SHALL refuse when exhausted, skip cantrips, limited-use spells, and untracked sheets, and propagate spends through `sync_outbound` to D&D Beyond.

#### Scenario: Spending an exact standard slot, Pact Magic slot, or refusing when exhausted
- **WHEN** a caster casts a level 1 spell without `uses_max` while holding an available level 1 standard slot, then casts again after standard level 1 slots reach zero while holding a level 2 Pact Magic slot, then casts again with no qualifying slots remaining
- **THEN** the first cast increments `spell_slot_1_used`, the second increments `pact_slot_used`, the third refuses without mutating the sheet or rolling effects, and each successful spend triggers outbound sync (`PUT /spell/slots` or `PUT /spell/pact-magic`) when `sync_outbound` is enabled on an owned linked D&D Beyond character

#### Scenario: Leaving cantrips, per-spell limited-use spells, and untracked sheets unaffected while supporting explicit upcast
- **WHEN** a caster casts a cantrip (`spell_level == 0`), a leveled spell with `uses_max > 0`, a leveled spell on a sheet with zero max slots across all levels, or activates an explicit `Cast L{n}` upcast button for a higher available slot
- **THEN** cantrips and untracked sheets spend no slot, limited-use spells decrement only their own `uses_remaining`, and `Cast L{n}` increments `spell_slot_{n}_used` (or `pact_slot_used` if chosen) and propagates the update through the outbound sync pipeline

### Requirement: Embed editable D&D 5e Character Identity and multiline Notes in the top actor header
On `"dnd5e"` sheets in `"live"` and `"vault"` views, the shared top actor header card SHALL embed editable `"2014"` (`class_name`, `race`, `background`, `alignment`, `inspiration`) or `"2024"` (`class_name`, `species`, `background`, `origin_feat`, `heroic_inspiration`, weapon masteries) fields plus a full-width collapsible multiline `Notes` editor (`feats_notes` or `general_feats`). Both views SHALL omit the redundant bottom `"identity"` pack section while keeping `"offline"` drafts compatible.

#### Scenario: Editing 2014 and 2024 identity fields and multiline notes inside the top header card
- **WHEN** a `"dnd5e"` `"2014"` or `"2024"` character opens in the Campaign Characters tab or Character Vault and the user edits `Class`, `Race`/`Species`, `Background`, `Alignment`/`Origin`, `Inspiration`/`Heroic Insp`, or multiline `Notes`
- **THEN** the updated values persist to the matching underlying sheet keys (`class_name`, `race`/`species`, `background`, `alignment`/`origin_feat`, `inspiration`/`heroic_inspiration`, `weapon_mastery_primary`, `weapon_masteries`, `feats_notes`/`general_feats`), `Notes` expands automatically when non-empty, and no duplicate bottom `Character Identity` card renders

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

### Requirement: Hide empty player-only identity fields on D&D 5e monster cards
On `"dnd5e"` monster sheets (`actor_kind == "monster"`) in both campaign and Character Vault views, the top identity header SHALL omit `Class` (`class_name`), `Background` (`background`), and 2024 `Origin` (`origin_feat`) whenever their values are missing or blank, render them whenever populated, and keep all identity fields visible on non-monster characters.

#### Scenario: Monster card with empty player-only fields hides them and balances layout
- **WHEN** a `"2014"` or `"2024"` monster actor such as `Marsh Drake` opens in Campaign Characters or Character Vault with missing or whitespace-only `class_name`, `background`, and `origin_feat`
- **THEN** the identity header omits `Class`, `Background`, and `Origin` while rendering the remaining fields cleanly without an empty half-width column

#### Scenario: Populated monster fields and non-monster character sheets stay visible
- **WHEN** a monster actor such as `Iron Construct` has a non-empty `class_name` or `background`, or a player character such as `Kestrel` renders with blank identity fields
- **THEN** `Iron Construct` shows its populated field(s), and `Kestrel` continues displaying all four editable identity fields

### Requirement: Scale cantrips dynamically by actor character level
`SpellUpcastScaling` SHALL support `UpcastMode::CharacterLevel` threshold steps evaluated dynamically against the actor's current `level` during `extract_actor_actions`, without mutating stored base dice. v2 cantrip scaling text SHALL be parsed on import, with automatic fallback parsing for previously saved cantrips carrying `upcast_note`.

#### Scenario: Scaling a cantrip automatically across level thresholds in campaign and vault views
- **WHEN** a character with a cantrip such as `Spark Flick` (`1d8` base with character-level steps at levels 5, 11, and 17) renders or rolls at levels 4, 5, 11, 17, and back at 4 in Campaign Characters or Character Vault
- **THEN** `extract_actor_actions` resolves `1d8` at level 4, `2d8` at level 5, `3d8` at level 11, `4d8` at level 17, and reverts to `1d8` at level 4 without re-importing or overwriting stored base dice, while keeping slot upcasting disabled for cantrips

#### Scenario: Parsing single-part, dual-part, and descriptive-only v2 cantrip notes
- **WHEN** v2 cantrips such as `Ember Bolt` (single die tier note), `Toll Shard` (two damage parts with tier totals), and `Beam Lash` (multi-beam descriptive note only) are applied or extracted
- **THEN** `Ember Bolt` and `Toll Shard` produce structured `UpcastMode::CharacterLevel` rules scaling their damage parts by character level, while `Beam Lash` leaves scaling rules empty and preserves its descriptive `upcast_note`
