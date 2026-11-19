# Proposal: Pathfinder System Pack (`v0-2-system-pack-pathfinder`)

## Summary
Add the third built-in system pack (`"pathfinder"`) per `DEC-008`, completing the three-pack validation alongside `"dnd5e"` and `"cortex"`. Extend the system-agnostic dice engine with four-tier degree-of-success pool directives (`degree_step=N` and `nat_shift`) and bundle declarative manifest and Rhai script files covering five-tier proficiency scaling, Multiple Attack Penalty (MAP), fortune/misfortune rolls, valued condition stacking, GM DC opposition helpers, and modular variant presets without embedding system rules text or hardcoding rules in Rust structs.

## Motivation
Confirm that the declarative system-pack runtime (`atelier-core::system_pack`) and SQLite campaign table generation (`atelier-core::campaign`) generalize across five-tier level-scaled d20 math, multi-tier outcome resolution, and GM-side difficulty helpers cleanly without per-system UI or storage special cases.

## Capabilities
- `dice-roller`: Add system-agnostic `degree_step=N` and `nat_shift` pool directives producing four-tier outcomes (`Crit Pass`, `Pass`, `Fail`, `Crit Fail`) and fallback target evaluation.
- `system-packs`: Register built-in `"pathfinder"` manifest (`pathfinder.json`) and rules script (`pathfinder.rhai`) with modular setup groups and presets.
- `desktop-shell`: Surface `"pathfinder"` presets, actor check/MAP/recovery/damage actions, and GM simple/level-based DC opposition actions via existing generic UI renderers.
