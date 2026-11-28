# actions-and-combat-math Specification

## Purpose

Defines executable sheet actions, spells, and features, target selection, automated damage and healing resolution (critical dice doubling, defenses, and temporary HP), saving-throw contest queuing and auto-resolution, multi-entity player Contest targeting, and structured combat log rendering in a resizable HUD log window.

## Requirements

### Requirement: Populate and manage structured actions, spells, features, and defenses on sheets
The system SHALL convert compendium spells, damaging/effect items, and feats/traits applied to a sheet via `apply_entry_to_sheet` into structured `SheetAction` arrays (`sheet_spells`, `sheet_attacks`, `sheet_features`) and defense arrays (`damage_resistances`, `damage_immunities`), combine them with creature statblock actions in `extract_actor_actions`, enforce mutual exclusion between an attack modifier and a saving throw on any single action, and allow players and the GM to add custom actions and edit damage defenses using deterministic damage-type dropdown selectors.

#### Scenario: Pulling compendium entries and adding custom actions onto an actor sheet
- **WHEN** a compendium spell entry, weapon item entry, and feature entry are applied to a character sheet, or the user switches between `Attack`, `Save`, and `None` resolution modes and selects a deterministic damage type in `+ Custom` or `Defenses`
- **THEN** `extract_actor_actions` returns executable entries with resolved attack bonuses OR saving-throw DCs (never both), deterministic damage types, and use counters while preserving compendium provenance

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
