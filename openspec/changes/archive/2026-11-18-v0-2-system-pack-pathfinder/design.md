# Design: Pathfinder System Pack (`v0-2-system-pack-pathfinder`)

## System-Agnostic Dice Engine Extension (`atelier-core::dice`)
- Add `degree_step: Option<i32>` and `nat_shift: bool` to `PoolDirectives` and `RollOutcome`, plus `degree: Option<i8>` (`2` = `Crit Pass`, `1` = `Pass`, `-1` = `Fail`, `-2` = `Crit Fail`) on `RollOutcome`.
- Extend `parse_pool_expression` with `degree_step=<positive integer>` and `nat_shift`.
- Implement `evaluate_degree(total, target, tie_wins, step, nat_shift, rolls)`:
  - Determine initial tier relative to `step` thresholds (`diff >= step`, `diff >= 0`, `diff <= -step`, else `-1` when `tie_wins` is true; strict comparisons when false).
  - When `nat_shift` is enabled and there is a single kept, non-excluded positive die (`sides > 1`), shift one tier up on rolling `sides` (max face) and one tier down on rolling `1`.
- Format `summary_with_target` using `Crit Pass`, `Pass`, `Fail`, `Crit Fail` when `degree` or `degree_step` (with `fallback_target`) is present, and recognize `Crit Pass` / `Crit Fail` in `finalize_verdict_flags`.

## Declarative `"pathfinder"` Pack (`pathfinder.json` + `pathfinder.rhai`)
- Base manifest sections: `vitals`, `attributes`, `defenses`, `strikes`, `skills` with 5-rank `choice` fields (`untrained`, `trained`, `expert`, `master`, `legendary`), armor dex cap/check penalty, shield raise state, recovery DC, dying/wounded/doomed fields, and MAP stage selector.
- Modular `setup`:
  - `proficiency_variant` (`single`): `level_scaled` (default) vs `proficiency_without_level`.
  - `bonus_progression` (`single`): `item_bonuses` (default) vs `automatic_bonus_progression`.
  - `optional_subsystems` (`multi`, `min: 0`): `spellcasting`, `conditions_tracker`, `free_archetype`, `gm_dc_tools`.
  - Named `presets`: `standard`, `gritty_no_level`, `free_archetype_standard`.
- `pathfinder.rhai` computes level/variant proficiency, ABP potency tiers, non-stacking status/circumstance condition modifiers, armor penalties, MAP offsets (standard and agile), melee/ranged/propulsive damage formulas, four-degree d20 checks, recovery/flat checks, and GM simple/level-based static DCs within the `50,000` Rhai operation budget.
