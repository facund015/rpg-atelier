# Spec Delta

## ADDED Requirements

### Requirement: Auto-apply D&D 5e death saving throws and zero-HP state transitions
On `"dnd5e"` sheets across Host, Remote Player, Character Vault, and Offline Sheet views, rolling `death_save` SHALL automatically update `death_save_successes`, `death_save_failures` (clamped `0..=3`), and `hp`. Healing from `0 HP` to `> 0 HP` SHALL reset both counters, and effective HP damage past `temp_hp` while already at `0 HP` SHALL increment failures on tracked sheets.

#### Scenario: Natural 20, natural 1, success, and failure death save outcomes
- **WHEN** a `"dnd5e"` character rolls `death_save` in Host live play, Remote Player live play, Character Vault, or Offline Sheet with a natural `20`, natural `1`, total `>= 10`, or total `< 10`
- **THEN** natural `20` sets `hp = 1` and resets both counters to `0`, natural `1` adds `+2` failures clamped to `3`, total `>= 10` adds `+1` success clamped to `3`, total `< 10` adds `+1` failure clamped to `3`, and linked owned characters propagate updates through D&D Beyond outbound sync

#### Scenario: Healing from zero HP clears death saves and damage at zero HP adds failures
- **WHEN** a tracked `"dnd5e"` sheet at `0 HP` receives positive healing or takes effective damage past `temp_hp` (including a critical hit)
- **THEN** healing above `0 HP` resets `death_save_successes` and `death_save_failures` to `0`, damage past `temp_hp` at `0 HP` adds `+1` failure (`+2` on critical hit) clamped to `3`, and non-`"dnd5e"` or untracked monster sheets remain unchanged

### Requirement: Auto-apply D&D 5e hit die recovery and standalone self-healing rolls
On `"dnd5e"` sheets, rolling `hit_die_recovery` SHALL require `hit_dice_remaining > 0`, decrement it by `1`, and heal `hp` clamped to `max_hp` (clearing death save counters from `0 HP`) across Host, Remote Player, Vault, and Offline Sheet views. Standalone Vault and Offline Sheet actions with `healing_formula` (and no attack or save) SHALL apply healing directly to `hp`.

#### Scenario: Rolling hit_die_recovery spends one hit die, heals HP, and refuses when empty
- **WHEN** a `"dnd5e"` character rolls `hit_die_recovery` with `hit_dice_remaining > 0` versus `hit_dice_remaining == 0`
- **THEN** a valid roll decrements `hit_dice_remaining` by `1`, heals `hp` by `max(0, total)` clamped to `max_hp` (resetting death saves if starting at `0 HP`), logs the recovery result, and refuses cleanly without mutating or rolling when `hit_dice_remaining == 0`

#### Scenario: Executing standalone healing actions in Character Vault and Offline Sheet updates HP
- **WHEN** a player executes a direct healing action (`healing_formula`, no attack or save) such as `Tide Mend` in Character Vault or Offline Sheet view
- **THEN** `hp` increases by the rolled healing clamped to `max_hp` (resetting death saves from `0 HP`), the updated sheet persists, and linked Vault characters queue D&D Beyond outbound sync

### Requirement: Track D&D 5e concentration and auto-queue damage saving throws
On `"dnd5e"` sheets, executing an action with `concentration: true` SHALL store `concentration_spell` (replacing any prior value), display a dismissible `Concentrating: <Spell> [×]` chip in the character header, and clear it on Long Rest or reaching `0 HP`. Effective damage in live play while concentrating above `0 HP` SHALL auto-queue a `CON` save with `DC = max(10, floor(damage / 2))`.

#### Scenario: Casting a concentration spell tracks it on the sheet and supports manual drop or replacement
- **WHEN** a `"dnd5e"` character casts `Ember Ward` (`concentration: true`), casts another concentration action, clicks `[×]` on the header chip, or completes a Long Rest
- **THEN** `concentration_spell` updates to `Ember Ward`, replaces cleanly on the second cast, displays in the header card with a one-click drop button, and clears on `[×]` or Long Rest

#### Scenario: Taking damage while concentrating queues a CON save and clears on failure or zero HP
- **WHEN** a concentrating `"dnd5e"` character takes effective damage in live play (from an attack, save, direct damage, or GM/token HP adjustment)
- **THEN** if `hp` remains `> 0`, the host queues a `CON` saving throw challenge (`concentration_check: true`, `DC = max(10, floor(damage / 2))`) that logs `MAINTAINED` on success or `BROKEN` while clearing `concentration_spell` on failure; if `hp` drops to `0`, `concentration_spell` clears immediately with no save queued
