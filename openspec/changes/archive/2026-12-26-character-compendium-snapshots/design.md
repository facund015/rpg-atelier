# Design

## Context

See `proposal.md` for motivation (GitHub issue #95, `DEC-016`, resolving `OPEN-008`). Currently:
- `compendium_snapshots` (`crates/atelier-core/src/campaign.rs`) stores `(id, source_pack_id, category, name, payload_json, added_at)` and already replicates via `Welcome`, `ServerBroadcast::CompendiumSnapshotUpserted`, and `ServerBroadcast::CompendiumSnapshotDeleted` (`crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`).
- External pack snapshots are added manually through the Compendium Browser or carried from a vault character's `compendium_snapshots`.
- `extract_actor_actions` (`crates/atelier-core/src/combat.rs`) and `extract_inventory` (`crates/atelier-core/src/inventory.rs`) already parse both D&D Beyond imported and custom character sheets into normalized `SheetAction` and `InventoryItem` structs.
- `is_entry_applicable_to_character` and `apply_entry_to_sheet` (`crates/atelier-core/src/compendium.rs`) handle `spells`, `items`, `feats`, and `traits`, but do not yet handle `actions`.

## Goals / Non-Goals

**Goals:**
- Reuse existing `compendium_snapshots` storage and P2P broadcast messages with zero SQLite schema bump and zero wire format changes.
- Provide one deterministic, idempotent derivation pipeline covering both D&D Beyond imported PCs and custom/manual PCs.
- Keep derived snapshots strictly isolated from external pack snapshots and visibly labeled as `Character-derived`.
- Never leak GM monster or NPC data into player-visible snapshots.

**Non-Goals:**
- Extracting bare identity strings (`class`, `species`, `background`, `race`, `ancestry`) or freeform notes.
- Tracking per-character provenance links beyond what is needed to derive/prune from live `actors` rows.
- Allowing manual deletion of auto-managed derived rows (which would reappear on next reconciliation).

## Decisions

### 1. Reserved source ID and deterministic snapshot keys
- Define `pub const CHARACTER_DERIVED_PACK_ID: &str = "campaign-characters";` and `pub fn is_character_derived_snapshot(snap: &CompendiumSnapshot) -> bool { snap.source_pack_id == CHARACTER_DERIVED_PACK_ID }`.
- Derive IDs deterministically as `campaign-characters:<category>:<slug>`, where `<slug>` lowercases ASCII alphanumerics into `_`-separated tokens and appends an 8-hex `blake3` prefix of `normalized_name` if the ASCII slug would otherwise collapse to empty or collide with a different normalized name (e.g., non-ASCII names).
- Because external pack snapshots use `<pack_id>:<entry_id>` and never use `campaign-characters`, both coexist cleanly in `compendium_snapshots` without overwriting or suppressing each other.

### 2. Actor filtering and structured extraction mapping
- Include only actors where `extract_actor_kind(&actor.sheet_json) == "pc"`.
- For each PC, extract structured entries using existing parsers (`parse_sheet_object` + `extract_actor_actions` + `extract_inventory`):
  - `sheet_spells` -> category `"spells"` (`attack_bonus`, `attack_type`, `save_ability`, `save_dc`, `save_half_on_success`, `damage_parts`, `healing_formula`, `range`, `activation`, `spell_level`, `ritual`, `concentration`, `upcast_scaling`, `upcast_note`, `description`).
  - `inventory` -> category `"items"` (`quantity` omitted so shared definition stays generic, `weight`, `cost`, `category`, `rarity`, `requires_attunement`, `damage_resistances`, `damage_immunities`, `description`).
  - `sheet_features` -> category `"feats"` (`activation`, `range`, `attack_bonus`, `save_ability`, `save_dc`, `save_half_on_success`, `damage_parts`, `healing_formula`, `uses_max`, `recharge`, `description`).
  - `sheet_attacks` and any custom/non-spell/non-feature active actions from `actions`/`bonus_actions`/`reactions` -> category `"actions"` (same combat fields as `feats`/`spells`).
- Skip entries whose trimmed `name` is empty.
- Add tag `"character-derived"` and `summary` derived from the first non-empty line/sentence of `description` (capped to a concise preview length) so search matches `"character-derived"` and previews stay readable.
- Omit ephemeral play state (`uses_remaining`, `prepared`, `equipped`, `attuned`, `quantity`) so two PCs holding the same item or casting the same spell produce identical payloads and never cause churn on HP/slot/ammo ticks.

### 3. Cross-PC deduplication and richness merge
- Group extracted entries by `(category, normalized_name)` (`name.trim().to_ascii_lowercase()` collapsed across whitespace).
- When multiple PCs share the same key, merge deterministically:
  - Keep the richer `description` (longer non-empty trimmed string).
  - For each optional structured field in `data` (`attack_bonus`, `save_ability`, `save_dc`, `damage_parts`, `healing_formula`, `range`, `activation`, `spell_level`, `upcast_scaling`, `rarity`, `cost`, `weight`, etc.), retain the populated value if the preferred entry lacks it.
  - Sort final derived snapshots by `(category, name, id)` so output order is stable across runs.

### 4. Transactional semantic diff and reconciliation
- Add `CampaignStore::reconcile_character_compendium_snapshots(&self, now_unix: i64) -> Result<ReconciledSnapshots, StorageError>` where `ReconciledSnapshots` holds `upserted: Vec<CompendiumSnapshot>` and `deleted_ids: Vec<String>`.
- Read all actors (`extract_actor_kind == "pc"`), compute desired `campaign-characters` snapshots via `derive_campaign_compendium_snapshots`, and compare against existing rows in `compendium_snapshots WHERE source_pack_id = 'campaign-characters'`:
  - Upsert only rows that are new or whose `(name, category, payload_json)` differs from the stored row (leaving `added_at` untouched on unchanged rows to avoid unnecessary writes and P2P traffic).
  - Delete any stored `campaign-characters` row whose `id` is absent from the desired set.
  - Never inspect, alter, or delete rows with `source_pack_id != "campaign-characters"`.
- Run all inserts/updates/deletes inside a single SQLite transaction.

### 5. App-layer synchronization hook and UI labeling
- Add `AtelierApp::sync_character_compendium_snapshots(&mut self)` (no-op for remote players):
  - Calls `store.reconcile_character_compendium_snapshots(current_unix_seconds() as i64)`.
  - Updates `snap.compendium_snapshots` in memory for each upserted and deleted row.
  - If any change occurred and `self.net.is_hosting()`, updates the host snapshot once and broadcasts exact `CompendiumSnapshotUpserted` / `CompendiumSnapshotDeleted` messages (and invalidates snapshot preview cache for changed IDs).
- Invoke `sync_character_compendium_snapshots()` after:
  - Campaign open / load completion (`apply_campaign_load_message` and `create_campaign`/`open_campaign`).
  - Local GM `create_actor`, `update_actor`, `delete_actor`, vault import to campaign, D&D Beyond sync/merge apply.
  - Remote player `RemoteCreateActor`, `RemoteUpdateActorSheet`, `RemoteSubmitActorDraft` fast-forward, and GM conflict accept/merge resolution.
- Extend `is_entry_applicable_to_character` to include `"actions"`, extend `apply_entry_to_sheet` to insert `"actions"` entries into `"sheet_attacks"`, and add `"actions" => "Actions"` in `compendium_category_display_label`.
- In `render_compendium_browser` (Campaign Snapshots view):
  - Render `"{name} [{category}] • Character-derived"` for rows where `is_character_derived_snapshot(snap)`.
  - Pass `"Character-derived"` as `pack_label` in `render_compendium_entry_preview` and include `"character-derived"` in the search haystack.
  - Hide the manual `Remove` button on `Character-derived` snapshots and show muted text `"Auto-synced from campaign PCs"` in its place.

## Risks / Trade-offs

- **Reconciling on every sheet keystroke/HP tick** → Semantic diff skips DB writes and broadcasts when `(name, category, payload_json)` is unchanged, and ephemeral play-state fields (`uses_remaining`, `prepared`, `equipped`, `attuned`, `quantity`) are excluded from derived payloads.
- **Large campaigns with many PCs** → Derivation runs over the small in-memory `actors` list (typically 3–8 PCs) in sub-millisecond time; only changed rows hit SQLite or the network.
- **Name collisions across different homebrew abilities with identical names** → Within `campaign-characters`, identical `(category, normalized_name)` merges fields rather than duplicating; external pack snapshots remain completely separate under their own `source_pack_id`.
- **Non-ASCII or punctuation-only names collapsing to same slug** → Append an 8-character `blake3` prefix when the ASCII slug is empty or collides with a distinct normalized name.

## Migration Plan

- No SQLite schema migration is required (`compendium_snapshots` already exists at schema v15).
- Opening any existing campaign automatically backfills its `campaign-characters` snapshots via `sync_character_compendium_snapshots()`, without modifying existing actors or external/manual snapshots.
