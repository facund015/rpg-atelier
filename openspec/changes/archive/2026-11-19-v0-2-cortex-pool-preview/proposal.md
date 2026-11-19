# Change: Live Selected Pool Preview for Cortex Rolls (#30)

## Why

When assembling a Cortex dice pool across multiple collapsible character sheet sections and scrollable lists, users had no consolidated live preview inside **Checks & Rolls** showing every currently toggled trait, value/distinction mode, SFX/extra die, and active challenge target before rolling.

## What Changes

- Add `PoolSelectionKey`, `SelectedPoolEntry`, `pack_supports_pool_preview`, `collect_selected_pool_entries`, `deselect_pool_entry`, and `clear_selected_pool_entries` in `crates/atelier-app/src/main.rs` to inspect active pool-toggled fields across manifests without hardcoding a single Cortex setup preset.
- Render a live **Selected Pool Preview** inside **Checks & Rolls** whenever `pack_supports_pool_preview(pack)` is true, displaying the active entry count, active roll mode and `#1` challenge target context, clickable trait/die chips (`Label (dN) ×`) for one-click deselection on editable sheets, and a **Clear Pool** action.
- Add unit test `cortex_selected_pool_preview_lists_active_traits_and_supports_deselect_and_clear`.

## Impact

- `crates/atelier-app/src/main.rs`
- `openspec/specs/desktop-shell/spec.md`
