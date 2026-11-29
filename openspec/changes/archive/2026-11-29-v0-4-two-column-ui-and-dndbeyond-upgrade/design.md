## Context

Phases 3 and 5 established structured combat actions (`SheetAction` in `sheet_attacks`, `sheet_spells`, `sheet_features`), defense lists (`damage_resistances`, `damage_vulnerabilities`, `damage_immunities`), and inventory/currency (`sheet_inventory`, `currency`) inside `ActorRecord.sheet_json` and `LocalCharacter.sheet_json`. The D&D Beyond v5 importer (`crates/atelier-core/src/importers/dndbeyond.rs`) already parses abilities, proficiency bonus, saves, skills, AC, HP, speed, and edition presets, while the right session drawer (`Panel::right("session_panel")` in `crates/atelier-app/src/main.rs`) stacks cards in a single vertical column.

## Decisions

1. **Responsive Drawer Breakpoint (`580.0 px`)**: Switch `render_play_tab` and `render_characters_tab` to a 2-column layout only when `ui.available_width() >= 580.0`, leaving default (`340.0 px`) and mid-width (`500.0 px`) drawers in single-column layout. Configure `Panel::right("session_panel")` with `.resizable(true)` and `.max_size((ctx.content_rect().width() * 0.72).clamp(360.0, 960.0))`.
2. **Balanced Sheet Columns**: In `render_characters_tab`, split sheet cards across two columns with Left = `Identity & Rolls` + even pack sections (`sec_idx % 2 == 0`), and Right = `Opposition Queue` + `Actions/Spells/Features`, `Defenses`, `Inventory & Currency` + odd pack sections (`sec_idx % 2 == 1`), flushing `sheet` mutations into `updated_actor.sheet_json` after column 0 so column 1 helpers never clobber column 0 edits. Also split standalone `render_pack_sections` evenly (`sec_idx % 2 == 0` left, `sec_idx % 2 == 1` right) at `>= 580.0 px` so Character Vault and Offline Draft sheet views benefit automatically.
3. **D&D Beyond Structured Mapping**:
   - Map `modifiers.item` resistance/immunity/vulnerability/magic grants by `componentId` onto `InventoryItem` defense fields and weapon bonuses regardless of current equipped/attuned status so equipping/attuning works dynamically via `extract_defense_profile`.
   - Map non-item (or orphan active item) defense modifiers onto character `damage_resistances`, `damage_vulnerabilities`, and `damage_immunities`.
   - Map `currencies`, `inventory` (plus weapon `sheet_attacks`), `customActions`, `classSpells`/`spells`, and `actions` + class features + racial traits + feats (`sheet_features`) with deduplication, HTML tag/entity stripping, and `SheetAction::normalize_resolution()`.
   - Preserve structured arrays/maps in `set_imported_character_edition`.
