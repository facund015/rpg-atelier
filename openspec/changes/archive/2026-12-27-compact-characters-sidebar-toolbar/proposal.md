# Proposal

## Why

The `Characters` (`Chars`) sidebar currently anchors a ~330–360 px header card above the character sheet scroll area containing always-visible Create, Import from Vault, GM kind filter, search input, and a 140 px entity list. That permanently consumes nearly half of the sidebar height and makes browsing and editing character sheets cumbersome.

## What Changes

- Replace the permanently anchored `Characters` header card in `crates/atelier-app/src/main.rs` (`render_characters_tab`) with a single compact top toolbar row (~42 px) above `characters_sheet_scroll`:
  - **Character selector button** (fills remaining left width, truncating cleanly): shows the active actor's kind badge (`PC`/`NPC`/`Monster`), optional vault-link icon, and name with a dropdown caret. Clicking opens a dismissible `egui::Popup` containing inline GM kind filter chips (`All`, `PCs`, `NPCs`, `Monsters`), the `Search entities...` input (`id("actor_list_search_input")`) with clear button, and a straight vertical scrollable entity list (`max_height(220.0)`). Picking an actor switches selection and closes the popup.
  - **`+` Create / Import button**: opens a dismissible `egui::Popup` containing the `New Character` name input and `Create` button (Enter submits) plus, when compatible Vault characters exist, a scrollable Vault list and `Import from Vault` / `Create from Vault` button. Submitting closes the popup.
  - **`Compendium` and `Packs` quick buttons**: show icon and label when drawer width is at least `460.0 px`, collapsing to compact icon-only buttons with tooltips on narrower drawers (`280–459 px`) so the active character name remains readable.
- **Empty-campaign inline fallback**: when a campaign has `0` visible actors, show the Create and compatible Vault Import/Create controls inline below the toolbar, collapsing automatically once the first actor exists.
- Update headless UI tests in `crates/atelier-app/src/main.rs` (`characters_tab_uses_selector_search_straight_list_and_blocks_duplicate_scene_tokens` and a new `characters_sidebar_compact_toolbar_popups_and_height_budget` test) verifying the compact anchored height, selector popup filtering/search/focus/auto-close, `+` popup create and vault import, and empty-campaign inline visibility.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `desktop-shell`: Add a requirement collapsing the `Characters` sidebar selector, filter, search, and character creation/vault import controls into a single compact toolbar with popups (plus inline fallback when zero characters exist).

## Impact

- Modified files: `crates/atelier-app/src/main.rs` only.
- Dependencies, network protocol, and SQLite schema: no changes.
