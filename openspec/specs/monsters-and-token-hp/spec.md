# monsters-and-token-hp Specification

## Purpose

Defines viewer-private token health bars, compendium monster spawning and GM quick-spawn controls, separated PC/NPC/Monster entity management, token portrait images, GM player-visibility controls, and multi-token area selection.

## Requirements

### Requirement: Compute and replicate viewer-private token health bars
The system SHALL derive `TokenHealthBar` state from linked `ActorRecord` hit points with viewer-scoped visibility: the GM and owning peers SHALL see exact `current`, `max`, and `temp` values alongside fill `ratio`, while non-owning peers SHALL receive only `ratio` and `has_temp_hp` with `current`, `max`, and `temp` omitted over P2P replication and hidden on the map canvas.

#### Scenario: Replicating monster and player token health bars across peers
- **WHEN** a GM-owned creature token (e.g., `"Synthetic Beast"` at 15/30 HP) and a player-owned character token (at 24/24 HP) exist in an active session
- **THEN** the GM sees numeric `"15/30"` and `"24/24"` health bars on both tokens, the owning player receives exact `24/24` on their own character token and bar-only `ratio: 0.5` (`current == None`, `max == None`) on `"Synthetic Beast"`, and updates to actor HP immediately broadcast updated sanitized health bars to connected peers

### Requirement: Instantiate compendium creatures as GM-owned actors and sized tokens
The system SHALL convert structured creature compendium entries into GM-owned actors (`actor_kind: "monster"`) via `build_creature_sheet_from_compendium`, assign unique sequential names on repeated spawns, size linked tokens according to creature size (`0.5` to `4.0` cells), and provide GM quick HP adjustment, token spawning, and actor filtering in the campaign drawer.

#### Scenario: Spawning duplicate large creatures from the compendium browser
- **WHEN** the GM spawns `"Synthetic Colossus"` (`Large`, 45 HP) twice into an active scene
- **THEN** two independent GM-owned actors (`"Synthetic Colossus"` and `"Synthetic Colossus 2"`) and two linked `2.0`-cell tokens are persisted and broadcast, and damaging one token changes only that instance's HP and health bar ratio

#### Scenario: Spawning campaign-edition monsters from the GM Play tab Add Monster menu
- **WHEN** the GM opens the Play tab under `Compendium`, types a search term into the `Add Monster` quick-spawn card, sets copy count to `2`, and clicks `Spawn`
- **THEN** the `Add Monster` list pre-filters automatically to the active campaign's system, edition, and `"monsters"` category (excluding other categories and systems) and spawns two numbered actors and sized tokens directly onto the active scene without opening the full Compendium Browser modal

#### Scenario: Filtering Characters sidepanel and preventing duplicate actor tokens on a scene
- **WHEN** the GM switches to the Characters tab and selects `All`, `PCs`, `NPCs`, or `Monsters` in the filter `ComboBox`, reclassifies an actor via its `Type` selector (`PC` / `NPC` / `Monster`), searches the straight vertical list, or attempts to spawn/link a token for an actor that already has a token on the active scene
- **THEN** the Characters sidepanel shows separate `PCs`, `NPCs`, and `Monsters` filter views, an entity search bar, a vertical entity list, a visual separator above the selected entity sheet, and `Spawn Token` / `spawn_actor_token` / actor linking prevent creating duplicate tokens for the same actor on the active map scene

### Requirement: Manage token images, player visibility, and multi-token area selection
The system SHALL persist optional portrait image hashes and player-visibility flags on `TokenRecord`, render circular token portraits and a GM-only hidden-from-players indicator on the canvas, filter hidden tokens and their portrait assets server-side from connected players, and provide an `Area` marquee selection tool that supports group dragging and restricts the multi-token inspector exclusively to toggling player visibility.

#### Scenario: Assigning a portrait image and toggling visibility on single and multi-selected tokens
- **WHEN** the GM assigns a PNG/JPEG/WebP portrait to a token, hides tokens from players via the single-token `Visibility` toggle or the `Area` marquee multi-selection inspector, or drags multiple selected tokens together across the scene
- **THEN** the circular portrait renders cleanly for authorized viewers and replicates over P2P, hidden tokens show an `EYE_SLASH` indicator to the GM while being omitted or removed from non-GM peers, multi-token dragging moves all selected tokens together, and selecting more than one token exposes only visibility toggle controls in the floating selected-token canvas overlay

### Requirement: Extract executable monster spellcasting and lair actions from v2 creature entries
`build_creature_sheet_from_compendium` and `extract_actor_actions` SHALL map v2 monster `spellcasting` (including nested `innate`), slot tables, `cantrips`/`at_will`/`<N>_per_day` lists, and `lair_actions` into executable `SheetAction` entries with accurate bonuses, DCs, damage, and use counters, enriching monster spells from loaded same-edition spell packs when available.

#### Scenario: Extracting slotted, innate, and per-day monster spells with optional spell-pack enrichment
- **WHEN** a creature entry such as `Shadow Archon` carries `spellcasting` (with `ability`, `save_dc`, `attack_bonus`, `lists.slots`, `cantrips`, `at_will`, `2_per_day`, and a `(level 5 version)` qualifier) plus a nested `innate` block, and a matching-edition spell pack is loaded
- **THEN** the built sheet sets `spellcasting_ability` and `spell_slot_*_max`, emits executable `sheet_spells` entries with deterministic IDs, stamps monster `save_dc` and `attack_bonus`, sets `uses_max`/`uses_remaining`/`recharge: "Daily"` on per-day entries, enriches matching spells from the pack, and pre-applies `(level 5 version)` upcast scaling

#### Scenario: Extracting executable lair actions from string and object entries
- **WHEN** a creature entry such as `Cinder Drake` includes `lair_actions` strings containing `DC 15 Dexterity saving throw`, `21 (6d6) fire damage`, and `half as much damage` (or a previously spawned monster stores raw `lair_actions` strings)
- **THEN** `build_creature_sheet_from_compendium` emits structured executable `lair_actions` objects preserving full `description` for preview, `extract_actor_actions` exposes them as active executable actions with DC, save ability, damage, and half-on-success (including raw-string fallback for legacy spawned monsters), and Long Rest preserves non-daily recharge semantics
