# Proposal

## Why

Three character-sheet UX issues remain after unifying spellcasting in PR #90 (`2026-12-22-dnd5e-unified-spellcasting-and-slot-tracking`):

1. **Duplicated sheet rendering between Campaign and Vault views**: `render_characters_tab` and `render_local_character_vault` in `crates/atelier-app/src/main.rs` still duplicate their top actor headers, cache refresh helpers, and two-column/one-column sheet body loops. As a result, the Character Vault displays a full-width 36x36 portrait and system/revision/DDB badge at the top, while the Campaign Characters tab omits the portrait and system badge and squeezes the actor header, Vault Link, and DDB Sync bar into the left column.
2. **Confusing and unbalanced two-column layout**: Both views distribute pack sections alternately via `i % 2`. On `"dnd5e"`, `Vitals & Resources` and `Saving Throws` appear on the left while `Abilities` and `Skills` sit beneath `Inventory & Currency` on the right, making the right column much taller and breaking visual grouping.
3. **Unapplied Character Identity overhaul**: The previously planned follow-up (`dnd5e-character-identity-overhaul`) has not been implemented yet. The bottom `"Character Identity"` section remains cramped with a 64 px single-line `Feats & Features` / `General & Boon Feats` field that D&D Beyond imports (`crates/atelier-core/src/importers/dndbeyond.rs`) and compendium applications (`crates/atelier-core/src/compendium.rs`) flood with feats and equipped items already stored in `sheet_features` and `sheet_inventory`.

## What Changes

- Extract shared character sheet rendering in `crates/atelier-app/src/main.rs` (`SheetRuntimeData`, `CharacterHeaderMeta`, `render_character_header_card`, `render_dnd5e_identity_and_notes`, and `render_character_sheet_body`) used by both the Campaign Characters tab (GM and remote player) and the standalone Character Vault (GM and Player vaults).
- Render the shared top header card (36x36 circular portrait resolved in both Vault and linked Campaign actors, editable Name, system/edition/DDB badge, Campaign-only GM metadata strip, and embedded `"dnd5e"` Character Identity plus collapsible full-width multiline `Notes`) and context utility strip (`Opposition Queue`, `Vault Link`, `Linked Campaigns`, `Attached Compendium Entries`, `DDB Sync Bar`) full-width above the two columns.
- Replace `i % 2` alternating pack-section placement with a balanced semantic two-column sheet body:
  - For `"dnd5e"`: Left column holds `Checks & Rolls`, optional Monster/NPC `Creature HP` and `Creature Statblock`, `Vitals & Resources` (open), `Abilities` (open), `Saving Throws` (open), `Skills` (collapsed), `Combat & Attacks` (collapsed), and any extra custom sections. Right column holds `Rests`, `Actions & Features` (including `Passive Features & Traits` and `Defenses`), `Spellcasting`, and `Inventory & Currency`.
  - For non-`"dnd5e"` systems (`"pathfinder"`, `"cortex"`, custom packs): Left column holds `Checks & Rolls`, optional Monster/NPC statblock, and the first contiguous half of visible pack sections (`0..ceil(n/2)`). Right column holds `Actions, Spells & Features` (with `Defenses`), `Inventory & Currency`, and the remaining contiguous pack sections (`ceil(n/2)..n`).
  - Narrow viewports (`< 580.0 px`) fall back to the single-column vertical layout inside the same shared renderer.
- Omit the redundant bottom `"identity"` pack section on `"live"` and `"vault"` scopes for `"dnd5e"` while leaving `crates/atelier-core/src/packs/dnd5e.json` and the `"offline"` draft editor (`render_offline_draft_editor`) unchanged so no storage migration is required.
- Stop dumping feat lists and equipped item names into `feats_notes` and `general_feats` in `crates/atelier-core/src/importers/dndbeyond.rs` and `crates/atelier-core/src/compendium.rs`. Keep `origin_feat` populated on `"2024"` D&D Beyond imports, keep compendium `"feats"` and `"traits"` entries routed to `sheet_features`, and preserve existing non-empty local notes across `merge_dndbeyond_update` and `set_imported_character_edition`.

## Out of Scope

- Replacing the `"offline"` draft editor (`render_offline_draft_editor`).
- Changing persisted `"dnd5e"` sheet field keys or `dnd5e.json` schema.
- Redesigning the `Play` or `Initiative` drawer tabs.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `two-column-drawer-ui`: Replace alternating `i % 2` character-sheet column placement with a full-width top header/context band above balanced semantic columns on `"dnd5e"` (stats/checks left, rests/actions/spellcasting/inventory right) and contiguous halves on other systems.
- `offline-character-vault`: Require the Character Vault editor and Campaign Characters tab to share one top header card (including portrait for linked actors), identity/notes controls, and sheet body while keeping campaign-only and vault-only controls distinct.
- `actions-and-combat-math`: Embed editable `"dnd5e"` 2014/2024 Character Identity fields and a full-width collapsible multiline `Notes` editor in the shared top actor header card and omit the redundant bottom `"identity"` pack section in `"live"` and `"vault"` views.
- `dndbeyond-importer`: Stop populating `feats_notes` and `general_feats` with redundant feat lists and equipped item names during D&D Beyond import and compendium application while preserving `origin_feat` on `"2024"` sheets and existing manual notes across merges and edition toggles.

## Impact

- `crates/atelier-app/src/main.rs`: Shared `SheetRuntimeData`, cache builder helpers, full-width header/context band, semantic two-column `render_character_sheet_body`, embedded 2014/2024 identity and multiline notes editor, portrait lookup for linked campaign actors, and updated/added headless `egui` tests.
- `crates/atelier-core/src/importers/dndbeyond.rs`: Remove redundant feat/equipment note concatenation in `parse_dndbeyond_json` while keeping `origin_feat`, `sheet_features`, `sheet_inventory`, and existing-note preservation in `merge_dndbeyond_update` and `set_imported_character_edition`.
- `crates/atelier-core/src/compendium.rs`: Stop appending `"feats"` and `"traits"` entry names into `feats_notes` / `general_feats` in `apply_entry_to_sheet`.
- No new crate dependencies and no breaking changes to campaign SQLite databases, `character_vault.json`, or P2P protocol messages.
