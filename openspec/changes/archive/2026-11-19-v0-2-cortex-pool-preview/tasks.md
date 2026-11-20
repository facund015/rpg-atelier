## 1. Selected Pool Preview Logic & UI

- [x] 1.1 Implement `PoolSelectionKey`, `SelectedPoolEntry`, `pack_supports_pool_preview`, `collect_selected_pool_entries`, `deselect_pool_entry`, and `clear_selected_pool_entries` in `crates/atelier-app/src/main.rs`.
- [x] 1.2 Render live **Selected Pool** count, roll mode / target context, interactive deselectable trait chips, and **Clear Pool** control inside **Checks & Rolls**.

## 2. Verification & Sync

- [x] 2.1 Add `cortex_selected_pool_preview_lists_active_traits_and_supports_deselect_and_clear` test.
- [x] 2.2 Sync delta spec to `openspec/specs/desktop-shell/spec.md` and pass tests, clippy, and strict OpenSpec validation.
