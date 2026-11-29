## Why

Imported D&D Beyond characters currently omit structured attacks, spells, features/traits, damage defenses, inventory items, and currency, leaving imported sheets sparse compared to the structured v0.4 combat and inventory sections. At the same time, expanding the right session drawer should use available horizontal width for side-by-side 2-column layouts in the `Play` and `Characters` tabs instead of forcing narrow vertical scrolling.

## What Changes

- Upgrade `crates/atelier-core/src/importers/dndbeyond.rs` to extract currency (`CurrencyWallet`), carried inventory (`InventoryItem` with item-bound resistances/immunities and weapon attack generation as `SheetAction`), custom actions, spells (`SheetAction` with mutually exclusive attack or save resolution and damage/healing parts), actions/features/traits/feats (`SheetAction` with limited-use counts and HTML-stripped descriptions), and character damage defenses (`damage_resistances`, `damage_vulnerabilities`, `damage_immunities`).
- Preserve all structured v0.4 arrays, defenses, inventory, and currency in `set_imported_character_edition` when toggling between `2014` and `2024` editions.
- Add responsive 2-column layouts for wide session drawers (`ui.available_width() >= 580.0`) in `render_play_tab` and `render_characters_tab`, increase the resizable right drawer max width cap, and surface imported structured counts in `render_dndbeyond_stat_preview`.

## Impact

- Modified: `crates/atelier-core/src/importers/dndbeyond.rs`, `crates/atelier-app/src/main.rs`.
- Cloudless and schema-compatible: imported structured data reuses existing v0.4 `sheet_json` keys (`sheet_attacks`, `sheet_spells`, `sheet_features`, `sheet_inventory`, `currency`, `damage_resistances`, `damage_vulnerabilities`, `damage_immunities`).
