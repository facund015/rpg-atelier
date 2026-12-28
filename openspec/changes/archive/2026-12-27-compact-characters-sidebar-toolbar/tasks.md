# Tasks

## 1. Compact Characters Sidebar Toolbar and Popups

- [x] 1.1 Refactor `render_characters_tab` in `crates/atelier-app/src/main.rs` to resolve the active actor first, render the single compact top toolbar (active selector button + `characters_selector_popup` with inline GM filter chips, `actor_list_search_input`, straight vertical scrollable list, and auto-close on selection; `+` button + `characters_add_popup` with Create input + Enter submit and scrollable compatible Vault import/create section; responsive `Compendium` and `Packs` buttons), and render inline Create/Import controls only when `actors.is_empty()`. Verify with `cargo check -p atelier-app`.
- [x] 1.2 Update `characters_tab_uses_selector_search_straight_list_and_blocks_duplicate_scene_tokens` in `crates/atelier-app/src/main.rs` to open the selector popup before asserting filter chips, search focus, and vertical entity order, and verify `remote_player_vault_link_push_pull_and_diverged_conflict_flow` passes unchanged. Verify with `cargo test -p atelier-app characters_tab_uses_selector`.

## 2. Dedicated Toolbar Tests and Final Verification

- [x] 2.1 Add a dedicated headless UI test (`characters_sidebar_compact_toolbar_popups_and_height_budget`) verifying: (a) anchored toolbar stays compact (sheet scroll area starts well above the old ~330 px header height) across `280 px`, `340 px`, and `640 px` drawer widths with zero text clipping behind action buttons; (b) opening the selector popup filters by kind chip, searches, selects another actor, and closes automatically; and (c) opening the `+` popup creates a new actor and imports a compatible Vault character and closes automatically. Verify with `cargo test -p atelier-app characters_sidebar_compact_toolbar`.
- [x] 2.2 Run `RUSTFLAGS="-D warnings" cargo test -p atelier-core`, `RUSTFLAGS="-D warnings" cargo test -p atelier-app`, `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features`, and `openspec validate "compact-characters-sidebar-toolbar" --strict`, confirming 0 failures and 0 warnings.

## Workflow follow-up

- Visually verify the compact `Characters` sidebar toolbar and popups in narrow and wide drawers.
- Sync delta specs to `openspec/specs/desktop-shell/spec.md`, archive `compact-characters-sidebar-toolbar`, and open a PR onto `main`.
