## Why

Players and Game Masters need a unified way to manage carried gear, equipped/attuned item effects, coin denominations (`cp`/`sp`/`ep`/`gp`/`pp`), and item or currency transfers without leaving the sheet. In live P2P sessions, both the GM (when a player adds items directly to their sheet) and receiving players (when the GM grants items or coins) should receive immediate, unobtrusive notifications.

## What Changes

- Add `crates/atelier-core/src/inventory.rs` with `CurrencyWallet` (`cp`/`sp`/`ep`/`gp`/`pp`), `InventoryItem` (quantity, weight, cost, category, rarity, equipped/attuned flags, active defense lists, compendium ref), sheet JSON helpers (`extract_inventory`, `set_inventory`, `upsert_inventory_item`, `remove_inventory_item`, `transfer_inventory_item`, `extract_currency`, `set_currency`, `transfer_currency`, `diff_inventory_additions`, `inventory_item_from_compendium`), and unit tests.
- Update `apply_entry_to_sheet` in `crates/atelier-core/src/compendium.rs` to insert/stack structured inventory entries when applying `"items"`, and update `extract_defense_profile` in `crates/atelier-core/src/combat.rs` to layer defenses from active (`equipped && (!requires_attunement || attuned)`) inventory items.
- Add `ClientRequest::TransferInventory`, `ServerBroadcast::Notification` (with peer-targeted delivery), and `NetEvent::RemoteTransferInventory` in `crates/atelier-net`.
- Render the `Inventory & Currency` section in the character sheet inspector (coin fields, custom item builder, GM-give & actor-to-actor transfer controls, equipped/attuned checkboxes, quantities/weights) and a dismissible auto-expiring toast notification stack in `crates/atelier-app/src/main.rs`.

## Impact

- Modified: `crates/atelier-core/src/lib.rs`, `crates/atelier-core/src/compendium.rs`, `crates/atelier-core/src/combat.rs`, `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`, `crates/atelier-app/src/main.rs`.
- Added: `crates/atelier-core/src/inventory.rs`.
- Cloudless and schema-compatible: inventory and currency live inside `ActorRecord.sheet_json` alongside existing sheet data without requiring a SQLite migration.
