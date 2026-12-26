# Spec Delta

## ADDED Requirements

### Requirement: Derive and reconcile character-derived campaign compendium snapshots
The system SHALL derive `campaign-characters` compendium snapshots from structured spells (`spells`), inventory items (`items`), features/traits (`feats`), and custom actions/attacks (`actions`) on player character actors (`actor_kind == "pc"`), excluding monsters, NPCs, and bare identity strings. Derived snapshots SHALL stay separate from external pack snapshots, merge duplicate PC entries by preferring richer fields, and auto-prune orphaned derived rows without altering non-derived snapshots.

#### Scenario: Extracting and deduplicating structured PC elements while excluding monsters and external collisions
- **WHEN** a campaign contains two PCs (one imported from D&D Beyond and one custom) that both carry `Arc Bolt` with different description lengths, a monster carrying `Marsh Breath`, and an external pack snapshot also named `Arc Bolt`
- **THEN** reconciliation stores one `campaign-characters` snapshot for `Arc Bolt` using the richer PC payload alongside the untouched external snapshot, publishes PC `spells`, `items`, `feats`, and `actions`, and omits `Marsh Breath` and bare class/species labels

#### Scenario: Refreshing and auto-pruning derived snapshots on PC edit, sync, or deletion
- **WHEN** a PC edits `Lantern Ward`, gains `Sunspire Cloak`, or is deleted so no remaining PC carries `Arc Bolt`
- **THEN** reconciliation updates `Lantern Ward`, adds `Sunspire Cloak`, removes only the orphaned `campaign-characters` snapshot for `Arc Bolt`, and leaves manual and external pack snapshots untouched
