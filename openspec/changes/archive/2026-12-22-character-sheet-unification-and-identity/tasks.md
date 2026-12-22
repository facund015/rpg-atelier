# Tasks

## 1. Core Deduplication (`atelier-core`)

- [x] 1.1 Stop populating `feats_notes` and `general_feats` with feat lists and equipped item names in `crates/atelier-core/src/importers/dndbeyond.rs` (`parse_dndbeyond_json`), keep `origin_feat` populated on `"2024"` sheets, preserve existing manual notes across `merge_dndbeyond_update` and `set_imported_character_edition`, remove unused `extract_notable_equipment_names` / `join_non_empty_lists` helpers if unreferenced, and verify with unit tests covering fresh 2014/2024 imports, merge preservation, and edition toggles.
- [x] 1.2 Remove the `"feats" | "traits"` fallback in `crates/atelier-core/src/compendium.rs` (`apply_entry_to_sheet`) that appends entry names into `general_feats` or `feats_notes`, keeping structured `sheet_features` population intact, and verify via `cargo test -p atelier-core` with a test asserting `feats_notes`/`general_feats` stay empty while `sheet_features` receives the entry.

## 2. Shared Sheet Data Bundle (`atelier-app`)

- [x] 2.1 Introduce borrowed `SheetRuntimeData<'a>` and a single `refresh_sheet_derived_and_actions` helper in `crates/atelier-app/src/main.rs` shared by `CachedActorSheetView` (Campaign) and `CachedStandaloneSheet` (Vault), replacing the inline closure inside `render_local_character_vault` and duplicate refresh blocks inside `render_characters_tab`, and verify `cargo check -p atelier-app` passes with zero warnings.

## 3. Unified Full-Width Header & Embedded Identity (`atelier-app`)

- [x] 3.1 Add `CharacterHeaderMeta<'a>`, `render_character_header_card`, and `render_dnd5e_identity_and_notes` in `crates/atelier-app/src/main.rs` rendering the 36x36 circular portrait (resolved in both Vault and Campaign via linked local Vault character), editable Name, system/edition/DDB badge, compact GM-only metadata strip (`Owner`, `Type`, `Vault`, `Spawn Token` / `Focus Token`, `Delete`), editable `"dnd5e"` 2014/2024 identity fields (including 2024 `weapon_mastery_primary` + derived `weapon_mastery_dc` + `weapon_masteries`), and a collapsible full-width multiline `Notes` editor (`default_open` when non-empty). Verify via headless `egui` tests that editing 2014 and 2024 fields and multiline notes updates the matching underlying sheet keys and that linked Campaign actors render the portrait texture.
- [x] 3.2 Update `render_pack_sections_with_derived` and `render_pack_sections_subset` in `crates/atelier-app/src/main.rs` to skip both `"spellcasting"` and `"identity"` on `"live"` and `"vault"` scopes for `"dnd5e"` while preserving `"offline"` behavior and `dnd5e.json` schema. Verify via headless `egui` tests that no duplicate bottom `Character Identity` card renders in Campaign or Vault views while `render_pack_sections` on `"offline"` still renders it.

## 4. Full-Width Context Strip & Balanced Two-Column Sheet Body (`atelier-app`)

- [x] 4.1 Move context utility cards (`Opposition Queue`, `Vault Link` / `Link Vault Character`, `Linked Campaigns`, `Attached Compendium Entries`, `DDB Sync Bar`) full-width above the two columns and extract a single `render_character_sheet_body` called by both `render_characters_tab` and `render_local_character_vault` with balanced semantic columns (`"dnd5e"`: Left = `Checks & Rolls`, optional Monster/NPC `Creature HP` + `Creature Statblock`, `Vitals & Resources` open, `Abilities` open, `Saving Throws` open, `Skills` collapsed, `Combat & Attacks` collapsed, extra sections; Right = `Rests`, `Actions & Features` + `Defenses`, `Spellcasting`, `Inventory & Currency`; non-`"dnd5e"`: contiguous pack-section halves; `< 580.0 px`: single column). Verify no `push_id` sits inside `horizontal_wrapped` and no `with_layout(right_to_left)` sits directly inside a vertical `Ui`.
- [x] 4.2 Update `wide_drawer_switches_play_and_characters_tabs_to_two_columns` and add headless `egui` tests in `crates/atelier-app/src/main.rs` verifying `"dnd5e"` balanced left/right column placement in both Campaign Characters and Character Vault views, non-`"dnd5e"` contiguous section split, narrow single-column fallback, and Vault/Campaign parity (hiding campaign-only controls inside Vault).

## 5. Integration Verification

- [x] 5.1 Run `cargo check --workspace --no-default-features`, `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, and `cargo build --workspace`, confirming all pass with zero warnings.
- [x] 5.2 Inspect `git diff` to verify no copyrighted TTRPG rules/names or secrets were introduced and confirm `vault/` status remains aligned.

## Workflow follow-up

- Archive the change with `openspec-archive-change` and sync delta specs once implementation passes review.
- Commit on `feat/character-sheet-unification-and-identity`, push, and open a PR onto `main`.
- Update `vault/00-Home.md` current focus summary if desired after PR merge.
