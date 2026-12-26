# inventory-and-currency Specification

## Purpose

Defines sheet-embedded structured inventory items with equipped/attuned defense gating, multi-denomination coin wallets (cp/sp/ep/gp/pp), compendium item stacking, actor-to-actor and GM grant transfers, and peer-targeted P2P toast notifications.

## Requirements

### Requirement: Manage structured inventory items, equipped/attuned gating, and coin wallets on character sheets
The system SHALL persist `InventoryItem` arrays (`sheet_inventory`) and `CurrencyWallet` balances (`cp`, `sp`, `ep`, `gp`, `pp`), stack applied compendium `"items"` without copying item defenses onto base sheet arrays, normalize display `category`, float `cost`, and `attunement_requirement`, and propagate `uses_max`/`recharge` to weapons or `sheet_features` charge trackers. Item defenses SHALL activate only when `quantity > 0 && equipped && (!requires_attunement || attuned)`.

#### Scenario: Equipping and attuning a compendium item activates its defense properties
- **WHEN** an `"items"` compendium entry carrying `damage_resistances` and `requires_attunement: true` is applied to an actor sheet and initially unequipped/unattuned
- **THEN** `sheet_inventory` receives the item with `equipped: false`, `attuned: false` and inactive item defense until both `equipped` and `attuned` become `true`

#### Scenario: Applying a charged compendium item keeps defenses gated and tracks charges
- **WHEN** a charged magic item (`Sunspire Wand` with `uses_max: 7`, `recharge: "Dawn"`, `cost: "250.5 gp"`, and `damage_resistances: ["fire"]`) is applied to a PC sheet
- **THEN** base sheet `damage_resistances` remains unchanged, `sheet_inventory` stores Title Case `category` and `cost`, and `sheet_features` receives a scoped charge tracker with `uses_max: 7` and `recharge: "Dawn"`

### Requirement: Transfer items and currency between campaign actors and emit GM/player notifications
The system SHALL allow editing wallet coins, adding custom inventory items, transferring items or currency between actors locally or via owner-authorized `ClientRequest::TransferInventory`, delivering targeted `ServerBroadcast::Notification` toasts to recipients when the GM gives an item/coins or receives a transfer, and surfacing live GM notifications + log entries when a player adds inventory items over P2P (`RemoteUpdateActorSheet`).

#### Scenario: Player adds an item and GM grants an item or currency over P2P
- **WHEN** a remote player adds an item in `UpdateActorSheet` or transfers currency via `TransferInventory`, or the GM gives a compendium item or currency to a player-owned actor
- **THEN** the host validates ownership, updates and broadcasts both affected actor sheets, records an audit log entry, shows a local notification to the GM on player additions, and delivers a targeted toast notification only to the receiving actor's owning peer
