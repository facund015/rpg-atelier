## Context

Issue #30 requests a live **Selected Pool Preview** near character roll controls so players and GMs see every toggled trait and die across collapsed or scrolled sections and can deselect items directly before rolling.

## Decisions

- **Manifest-Driven Pool Inspection**: Inspect non-GM pack sections generically via `pool_group`, `pool_toggle_id`, `FieldKind::TraitList { pool_toggle: true, .. }`, choice modes for `"distinctions"` and `"values"`, and Cortex resource extra dice (`double_die`, `scale_die`, `opp_stress_die`). This works uniformly across all modular Cortex configurations while staying hidden on D&D 5e and Pathfinder sheets.
- **Direct Sheet Sync**: Deselecting an individual preview chip or clicking **Clear Pool** writes directly to the sheet map and triggers the existing `actor_changed` / `apply_actor_update` persistence and P2P sync path.
