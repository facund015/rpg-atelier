## Context

Phase 3 added structured actions (`sheet_spells`, `sheet_attacks`, `sheet_features`) and damage defenses (`DefenseProfile`) stored inside `ActorRecord.sheet_json`. Compendium items added via `apply_entry_to_sheet` already create matching attack/feature entries, and players can edit their own sheets locally or over P2P (`ClientRequest::UpdateActorSheet` -> `NetEvent::RemoteUpdateActorSheet`).

## Goals / Non-Goals

- **Goals**:
  - Store `sheet_inventory` (`Vec<InventoryItem>`) and `currency` (`CurrencyWallet`) inside `sheet_json`.
  - Gate passive item defense bonuses (`damage_resistances`, `damage_immunities`) behind `is_active_effect()` (`quantity > 0 && equipped && (!requires_attunement || attuned)`).
  - Support authoritative item & coin transfers (`ClientRequest::TransferInventory`) between campaign actors and direct GM coin/compendium grants.
  - Deliver targeted P2P notifications (`ServerBroadcast::Notification` with optional `target_peer_id`) when a GM grants an item/coins to a player's character and local GM notifications when a remote player adds items to their sheet.
- **Non-Goals**:
  - Encumbrance penalty calculations or variant carry-capacity formulas.
  - Persistent toast notification history across app restarts (important events already write to the campaign session log).

## Decisions

1. **Sheet-embedded storage (`sheet_inventory`, `currency`)**: Keeping inventory and wallet fields inside `ActorRecord.sheet_json` reuses existing actor P2P replication, offline Character Vault linking/push/pull, and three-way draft merge without schema changes.
2. **Server-side peer filtering on `ServerBroadcast::Notification`**: Notifications carry an optional `target_peer_id`. When `Some(peer)`, `broadcast_server_message` routes the toast only to that connected peer; when `None` or `Some("*")`, it fans out to all connected peers.
3. **HUD safety on notifications**: The HUD toast `egui::Area` only renders while `!self.notifications.is_empty()` and auto-expires entries after 7 seconds, keeping default HUD bounds identical for canvas layout and zero-overlap invariants.
