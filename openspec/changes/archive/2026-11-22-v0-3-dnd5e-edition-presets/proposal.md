# Proposal

## Why

The built-in `"dnd5e"` system pack currently represents only a single unnamed starter configuration with no distinction between `D&D 5e (2014)` and `D&D 5.5e (2024)` campaigns. Adding declarative edition selection via `setup` presets (matching `"cortex"` and `"pathfinder"`) unlocks edition-aware character sheets, external compendium filtering, and D&D Beyond character import without fragmenting campaign storage across multiple system IDs.

## What Changes

- Add a declarative `setup` specification to `crates/atelier-core/src/packs/dnd5e.json` with a single-select `edition` group (`"2014"` for `D&D 5e (2014)` and `"2024"` for `D&D 5.5e (2024)`) and corresponding named presets.
- Persist the chosen `edition` inside the assembled manifest `_config` (`system_config` table) while keeping backward compatibility with existing `"dnd5e"` campaigns and `dnd5e_sheets` columns.
- Expose edition-specific character sheet metadata fields (such as species/origin vs. legacy identity labels and optional edition fields) declaratively through the `setup` options and update `dnd5e.rhai` to read `_config.edition` cleanly.
- Surface the `"dnd5e"` edition presets in the Launcher's Campaign Workspace system setup controls (reusing the existing modular setup UI built for `"cortex"` and `"pathfinder"`).

## Capabilities

### New Capabilities

### Modified Capabilities
- `system-packs`: Extend the built-in `"dnd5e"` pack requirement to include declarative `setup` edition presets (`2014` and `2024`), `_config.edition` assembly, and backward-compatible default selection.
- `desktop-shell`: Update campaign creation requirements so selecting `"dnd5e"` presents its edition presets (`D&D 5e (2014)` and `D&D 5.5e (2024)`) through the shared System Modules setup controls.

## Impact

- `crates/atelier-core/src/packs/dnd5e.json` and `crates/atelier-core/src/packs/dnd5e.rhai`
- `crates/atelier-core/src/system_pack.rs` (tests and default setup selection verification)
- `crates/atelier-core/src/campaign.rs` (verify existing v4–v8 `"dnd5e"` campaigns open without migration breakage)
- `crates/atelier-app/src/main.rs` (Campaign Workspace system picker display name and setup preset selection tests)
- `vault/10-Decisions/DEC-008 System Pack Depth and Rollout.md` (already aligned)
