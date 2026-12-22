# Design

## Context

See `proposal.md` for motivation and scope. Both `render_characters_tab` and `render_local_character_vault` in `crates/atelier-app/src/main.rs` already share `render_checks_and_rolls_card`, `render_char_combat_and_inventory`, `render_unified_spellcasting_card`, and `render_pack_sections_subset`, plus `CharSheetContext`. However, their outer shells, top headers, cache refresh code, and `i % 2` column split remain duplicated and unbalanced. Separately, `crates/atelier-core/src/importers/dndbeyond.rs` and `crates/atelier-core/src/compendium.rs` still write feat and equipment names into `feats_notes` and `general_feats` even though structured `sheet_features` and `sheet_inventory` already hold them.

## Goals / Non-Goals

**Goals:**
- Single shared sheet data bundle, full-width header/context band, and two-column/one-column body renderer for both Campaign Characters and Character Vault views.
- Balanced semantic column assignment that groups core stats and rolls on the left and active play cards on the right.
- Editable `"dnd5e"` 2014/2024 Character Identity and collapsible full-width multiline `Notes` inside the top actor header card, with zero duplicate feat/item dumps from D&D Beyond or compendium imports.
- Zero changes to `dnd5e.json` schema, persisted SQLite/JSON formats, or `"offline"` draft editor behavior.

**Non-Goals:**
- Refactoring `render_offline_draft_editor`, `render_play_tab`, or `render_initiative_tab`.
- Introducing new dependencies or migrating saved character JSON files.

## Decisions

### 1. Shared `SheetRuntimeData` and cache refresh helper
- Define a small borrowed struct `SheetRuntimeData<'a>` in `crates/atelier-app/src/main.rs` holding `&'a SystemPack`, `&'a mut serde_json::Map<String, serde_json::Value>`, `&'a mut HashMap<String, DerivedValue>`, `&'a mut Vec<SheetAction>`, `&'a mut Vec<InventoryItem>`, `&'a mut CurrencyWallet`, and `&'a mut atelier_core::combat::DefenseProfile`.
- Add a single `refresh_sheet_derived_and_actions(pack, sheet, derived, actions, actor)` helper so both `CachedActorSheetView` (Campaign) and `CachedStandaloneSheet` (Vault) recompute derived values and extracted actions identically when a field edit changes the sheet mid-frame.
- Alternative considered: Merging `CachedActorSheetView` and `CachedStandaloneSheet` into one struct. Rejected because Campaign caching keys on `(actor_id, actor_rev, sheet_hash, pack_gen)` plus `actor_kind`/`hp`/`has_creature_statblock`, while Vault keys on `(target_key, sheet_hash, pack_key)`. Borrowing both into `SheetRuntimeData` removes rendering duplication without churning cache invalidation.

### 2. Full-width header card and context utility strip above the two columns
- Define `CharacterHeaderMeta<'a>` containing:
  - `portrait_tex: Option<egui::TextureId>`
  - `meta_badge: &'a str` (system/edition badge, optional `rev`, optional `DDB #id`)
  - `show_gm_controls: bool` (Owner, Type, Vault status, Spawn/Focus Token, Delete button — Campaign GM only)
  - `show_read_only_hint: bool` (Campaign remote player viewing another owner's actor)
  - `edition: Option<&'a str>` (`"2014"` or `"2024"` for `"dnd5e"` identity fields)
- Resolve `portrait_tex` for Campaign Characters by checking the linked local Vault character (via `vault_chars` + `lobby_id_opt`) and calling `ensure_vault_portrait_texture`, matching the 36x36 portrait already shown in Vault.
- Place `render_character_header_card` full-width above the scroll/column split (or at the top of the sheet scroll area before `ui.columns(2, ...)`):
  - Top row: 36x36 circular portrait (when present), editable `Name` input (with GM Delete button inside `theme::action_row` when `show_gm_controls`), and truncated `meta_badge` label.
  - Optional GM metadata strip (`Owner`, `Type`, `Vault`, `Spawn Token` / `Focus Token`) rendered cleanly in a compact wrapped horizontal band or 2-row grid rather than stealing vertical space from the left column.
  - Embedded `"dnd5e"` Character Identity (`render_dnd5e_identity_and_notes`):
    - Compact wrapped/grid row for `Class`, `Race` (2014) or `Species` (2024), `Background`, `Alignment` (2014) or `Origin` (2024), and `Inspiration` (2014) or `Heroic Insp` (2024).
    - On `"2024"` sheets, include `weapon_mastery_primary` combo box (displaying derived `weapon_mastery_dc`) and `weapon_masteries` text field on a compact second row.
    - Full-width `egui::CollapsingHeader::new("Notes")` (`default_open` when existing note text is non-empty) containing `egui::TextEdit::multiline(...).desired_width(f32::INFINITY).desired_rows(3)` bound to `"general_feats"` (2024) or `"feats_notes"` (2014).
- Place context utility cards full-width immediately below the header card and above the two columns:
  - Campaign: `Opposition Queue` (when non-empty), `Vault Link` / `Link Vault Character`, and `DDB Sync Bar` (when linked to DDB).
  - Vault: `Linked Campaigns` (when non-empty), `Attached Compendium Entries` (when non-empty), and `DDB Sync Bar` (when DDB-linked).
- Alternative considered: Keeping the header and utility cards inside `cols[0]`. Rejected because it wastes left-column height and causes Vault and Campaign headers to diverge visually.

### 3. Semantic two-column placement inside `render_character_sheet_body`
- Replace both duplicated `if two_col { ui.columns(2, ...) } else { ... }` blocks with a single `render_character_sheet_body(ui, runtime, ctx, updated_actor, actor_changed, ops)`.
- Add `should_skip_pack_section(id_scope, pack, section_id) -> bool` skipping `"spellcasting"` and `"identity"` when `(id_scope == "live" || id_scope == "vault") && pack.manifest.id == DEFAULT_SYSTEM_ID`.
- Add `default_open_for_section(pack_id, section_id, visible_idx) -> bool`:
  - For `"dnd5e"`: `"vitals"`, `"abilities"`, `"saving_throws"` default open; `"skills"`, `"combat"`, and other sections default collapsed.
  - For other systems: preserve existing `visible_idx < 2` default.
- Two-column (`ui.available_width() >= TWO_COL_DRAWER_MIN_WIDTH`) assignment:
  - **`"dnd5e"`**:
    - Left column: `Checks & Rolls`, *(if Monster/NPC with statblock: `Creature HP` + `Creature Statblock`)*, then visible pack sections (`vitals`, `abilities`, `saving_throws`, `skills`, `combat`, plus any extra custom sections).
    - Right column: `Rests`, `Actions & Features` (with `Passive Features & Traits` and `Defenses`), `Spellcasting`, `Inventory & Currency`.
  - **Non-`"dnd5e"`** (`"pathfinder"`, `"cortex"`, custom packs):
    - Let `visible_count` be the count of non-`gm_only`, non-skipped sections and `left_count = visible_count.div_ceil(2)`.
    - Left column: `Checks & Rolls`, *(optional Monster/NPC statblock)*, visible pack sections with index `< left_count`.
    - Right column: `Actions, Spells & Features` (with `Defenses`), `Inventory & Currency`, visible pack sections with index `>= left_count`.
- Narrow (`< TWO_COL_DRAWER_MIN_WIDTH`):
  - Single-column order: `Checks & Rolls`, *(optional Monster/NPC statblock)*, `Rests` (if `"dnd5e"`), `Actions & Features` / `Actions, Spells & Features` (with `Defenses`), `Spellcasting` (if `"dnd5e"`), `Inventory & Currency`, then all visible pack sections in manifest order.
- Preserve existing `render_pack_sections` and `render_pack_sections_with_derived` for `"offline"` and tests, switching their wide split from `i % 2` to contiguous halves (`< left_count` / `>= left_count`) or keeping `render_pack_sections` consistent (`Vitals` left, `Abilities` right still holds for 2+ sections). Wait: on `dnd5e` with 6 visible sections (`vitals`, `abilities`, `saving_throws`, `skills`, `combat`, `identity`), `left_count = 3` puts `vitals`, `abilities`, `saving_throws` left and `skills`, `combat`, `identity` right — let's check existing test `wide_drawer_switches_play_and_characters_tabs_to_two_columns` which asserts `vault_abilities.left() > vault_vitals.right()` for standalone `render_pack_sections`. Keep `i % 2` ONLY inside the legacy `render_pack_sections_with_derived` fallback (used by `"offline"` and that existing assertion), or update that test assertion to reflect the new contiguous split consistently. Updating the test to check the new balanced layout is cleaner and matches the spec delta.

### 4. Remove redundant feat and equipment dumps in `atelier-core`
- In `crates/atelier-core/src/importers/dndbeyond.rs`:
  - Stop computing `all_notes` from `origin_feats`, `general_feats`, and `equipment_names` (`parse_dndbeyond_json` lines ~795-833).
  - Leave `feats_notes` (2014) and `general_feats` (2024) as empty string `""` on fresh import; keep `origin_feat` populated on `"2024"` sheets.
  - Remove unused helper `extract_notable_equipment_names` (and `join_non_empty_lists` if no longer referenced).
  - Keep `merge_dndbeyond_update` (`copy_if_missing_nonempty` for `feats_notes` / `general_feats`) and `set_imported_character_edition` intact so any existing manual user notes survive updates and edition switches.
- In `crates/atelier-core/src/compendium.rs`:
  - In `apply_entry_to_sheet` (lines ~1815-1826), remove the `"feats" | "traits"` fallback branch that appends entry names to `general_feats` / `feats_notes`. Structured `sheet_features` already receives them via `apply_structured_compendium_effects` (`push_unique_sheet_action_value(sheet, "sheet_features", val)`). Keep `feat_notes` / `features_notes` untouched for non-`"dnd5e"` systems if needed, or guard specifically against `"general_feats"` and `"feats_notes"`.

### 5. `egui` Layout Guardrails
- Never put `ui.push_id(...)` inside `ui.horizontal_wrapped(...)` (use `egui::Grid` with `.min_col_width(0.0)` or explicit horizontal rows).
- Never call `ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), ...)` directly inside a vertical `Ui`; wrap it inside `ui.horizontal(|ui| ...)`.
- Inside `Notes` collapsible, use `egui::TextEdit::multiline(&mut buf).desired_width(f32::INFINITY).desired_rows(3)` so it spans the full header card width cleanly without clipping.
- Always use `theme::section_icon_title` / existing `theme::*` helpers and include `id_scope` in all `id_salt` keys so `"live"` and `"vault"` never collide.

## Risks / Trade-offs

- **Existing tests asserting old `i % 2` placement or `"Feats & Features"` inside `render_pack_sections`** → Update `wide_drawer_switches_play_and_characters_tabs_to_two_columns` to assert the new semantic layout (`Vitals`, `Abilities`, `Saving Throws`, `Skills` left; `Rests`, `Actions & Features`, `Spellcasting`, `Inventory & Currency` right) and verify `standalone render_pack_sections` contiguous split. Keep `dnd5e_sheet_groups_rows_and_toggles_six_death_save_pips_within_drawer_bounds` working by passing `"offline"` (or testing `render_pack_sections` directly where `"identity"` is still rendered when not `"live"`/`"vault"`).
- **Vault characters previously imported with dumped `feats_notes` / `general_feats`** → We deliberately do not wipe non-empty existing `feats_notes` / `general_feats` automatically so we never destroy manual user notes; users can trim old dumps easily in the new full-width multiline `Notes` editor.
- **Edition detection on Campaign actors** → Determine `"2014"` vs `"2024"` in the shared header from `sheet.contains_key("species") || sheet.contains_key("heroic_inspiration")` or `pack.manifest.config.get("edition")`, falling back to `edition` metadata from Vault/Campaign so Campaign and Vault always render the matching identity fields.
- **Header card height on narrow drawers** → Keep identity inputs compact and `Notes` collapsed by default when empty (expanded when non-empty) so narrow (`< 580 px`) drawers stay scannable.
