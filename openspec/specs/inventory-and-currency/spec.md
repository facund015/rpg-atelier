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

### Requirement: Persist and display passive item stat bonuses on inventory items
`InventoryItem` SHALL persist optional `bonuses` (`ac`, `saving_throws`, `spell_attack`, `spell_save_dc`, `attack`, `damage`, additive ability bonuses `str`..`cha`, and ability-set overrides `str_set`..`cha_set`), populated from v2 compendium `data.bonuses` (excluding `data.ac_bonus`) and preserved in character-derived snapshots while remaining compatible with legacy inventory JSON. Inventory rows SHALL display `Bonuses (Active)` or `Bonuses (Inactive)` summaries matching `is_active_effect()`.

#### Scenario: Importing a v2 compendium item with passive stat bonuses without double-counting base shield AC
- **WHEN** a v2 compendium item such as `Lantern Shield` (`ac_bonus: 2`, `bonuses: { ac: 1, saving_throws: 1 }`, `requires_attunement: true`) is applied to a sheet
- **THEN** `sheet_inventory` stores `bonuses.ac == 1` and `bonuses.saving_throws == 1` (ignoring `ac_bonus: 2`), starts unequipped and unattuned with `Bonuses (Inactive)` in Inventory UI, and preserves `bonuses` in character-derived snapshots

#### Scenario: Keeping legacy inventory JSON and D&D Beyond imports free of double-counting
- **WHEN** legacy `sheet_inventory` JSON without `bonuses` is loaded, or a D&D Beyond character is imported and enriched from a local v2 compendium pack
- **THEN** legacy items deserialize cleanly with empty `bonuses`, and D&D Beyond imported items retain empty passive AC/save/ability `bonuses` so already-reduced D&D Beyond sheet stats are never double-counted

### Requirement: Gate item-linked weapon and wand attack bonuses on equipped and attuned state
`SheetAction` SHALL persist optional `damage_bonus_misc` and `source_item_id`, and `extract_actor_actions` SHALL apply item-linked weapon attack and damage bonuses only when the linked `InventoryItem` satisfies `is_active_effect()`. For spells with baked `attack_bonus` or `save_dc`, `extract_actor_actions` SHALL add active inventory `spell_attack` and `spell_save_dc` bonuses dynamically without double-counting dynamic spells.

#### Scenario: Toggling a magic weapon and wand equipped state updates attacks and spells live
- **WHEN** a character carries `Frost Blade` (`bonuses: { attack: 2, damage: 2 }`) and `Ember Wand` (`bonuses: { spell_attack: 1, spell_save_dc: 1 }`, requires attunement) from either the Compendium or a D&D Beyond import
- **THEN** weapon attack and damage bonuses and spell attack/DC bonuses apply only while the item is equipped (and attuned when required), and unchecking `Eq` reverts weapon attack/damage, dynamic spell derived bonuses, and baked spell attack/DC immediately while leaving unlinked custom actions unchanged

#### Scenario: Preserving legacy saved weapon compatibility and moving D&D Beyond item bonuses off baked fields
- **WHEN** a legacy saved Compendium weapon (matched by `compendium_ref` with a trailing flat damage bonus) or a D&D Beyond weapon/wand is loaded
- **THEN** legacy weapons drop their baked flat damage bonus when unequipped, D&D Beyond imports store inventory-linked weapon `magic` and wand/focus `spell-attacks`/`spell-save-dc` modifiers on `InventoryItem.bonuses` and weapon misc fields instead of `attack_bonus`, `damage_parts`, or `spell_misc_bonus`, and unlinked custom actions remain unchanged
