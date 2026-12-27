# Spec Delta

## ADDED Requirements

### Requirement: Evaluate active equipped and attuned item stat bonuses in the D&D system pack
The built-in `"dnd5e"` Rhai script SHALL scan `sheet_inventory` for active items (`quantity > 0 && equipped && (!requires_attunement || attuned)`) and apply their `bonuses` to `effective_ac`, saving throws (including death saves), `spell_attack_bonus`, `spell_save_dc`, and effective ability scores (`max(base + additive, max_set)`), propagating effective modifiers into checks, saves, skills, initiative, passive perception, attacks, spellcasting, and hit-die recovery.

#### Scenario: Gating AC, saving throw, and spellcasting bonuses on equipped and attuned state
- **WHEN** a character carries `Sunspire Cloak` (`ac: 1, saving_throws: 1`, requires attunement) and `Starlight Focus` (`spell_attack: 2, spell_save_dc: 2`, requires attunement)
- **THEN** derived stats stay unchanged while unequipped or unattuned, `effective_ac`, all `save_*_bonus`, `death_save_bonus`, `spell_attack_bonus`, and `spell_save_dc` update immediately once equipped and attuned, and all bonuses revert when unequipped or unattuned

#### Scenario: Applying ability-set floor overrides and additive ability bonuses without lowering higher scores
- **WHEN** a character equips and attunes `Iron Gauntlets` (`str_set: 19`) with base STR 10 versus base STR 20, or equips an item with additive `con: 2` alongside `con_set: 19` and `quantity > 1`
- **THEN** base STR 10 rises to effective STR 19 (`str_mod: +4`, propagating to Athletics, STR save, melee attack/damage, and mastery DC), base STR 20 remains 20, `con` evaluates `max(base + 2, 19)`, each active stack row counts once regardless of `quantity > 1`, and older campaigns and vault characters refresh automatically on reopen

#### Scenario: Weapon-local attack and damage bonuses stay scoped to the weapon item
- **WHEN** a character equips `Frost Blade` carrying `bonuses: { attack: 2, damage: 2 }`
- **THEN** `dnd5e.rhai` does NOT add `bonuses.attack` or `bonuses.damage` into sheet-wide `melee_attack_bonus` or `ranged_attack_bonus`; per-weapon bonuses are gated in `extract_actor_actions` against the linked `InventoryItem`
