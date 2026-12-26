# Spec Delta

## MODIFIED Requirements

### Requirement: Manage structured inventory items, equipped/attuned gating, and coin wallets on character sheets
The system SHALL persist `InventoryItem` arrays (`sheet_inventory`) and `CurrencyWallet` balances (`cp`, `sp`, `ep`, `gp`, `pp`), stack applied compendium `"items"` without copying item defenses onto base sheet arrays, normalize display `category`, float `cost`, and `attunement_requirement`, and propagate `uses_max`/`recharge` to weapons or `sheet_features` charge trackers. Item defenses SHALL activate only when `quantity > 0 && equipped && (!requires_attunement || attuned)`.

#### Scenario: Equipping and attuning a compendium item activates its defense properties
- **WHEN** an `"items"` compendium entry carrying `damage_resistances` and `requires_attunement: true` is applied to an actor sheet and initially unequipped/unattuned
- **THEN** `sheet_inventory` receives the item with `equipped: false`, `attuned: false` and inactive item defense until both `equipped` and `attuned` become `true`

#### Scenario: Applying a charged compendium item keeps defenses gated and tracks charges
- **WHEN** a charged magic item (`Sunspire Wand` with `uses_max: 7`, `recharge: "Dawn"`, `cost: "250.5 gp"`, and `damage_resistances: ["fire"]`) is applied to a PC sheet
- **THEN** base sheet `damage_resistances` remains unchanged, `sheet_inventory` stores Title Case `category` and `cost`, and `sheet_features` receives a scoped charge tracker with `uses_max: 7` and `recharge: "Dawn"`
