---
id: OPEN-008
type: open-question
status: resolved
order: 8
tags:
  - open-question
  - compendium
  - characters
  - sync
  - privacy
related:
  - "[[_Open-Questions-MOC]]"
  - "[[DEC-016 Character-Derived Campaign Compendium Snapshots]]"
  - "[[DEC-013 External Compendium Packs and Offline Character Import]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
---

# OPEN-008: Character-Derived Compendium Snapshot Lifecycle

## Question
How should [[DEC-016 Character-Derived Campaign Compendium Snapshots]] identify, merge, update, clean up, and scope visibility for entries extracted from player characters into `compendium_snapshots`?

## Resolution
Resolved and implemented (`openspec/changes/archive/2026-12-26-character-compendium-snapshots/`, GitHub issue #95):
- **Separate pack ID and deterministic keys**: Derived entries are stored under reserved `source_pack_id = "campaign-characters"` with IDs `campaign-characters:<category>:<slug>` (appending an 8-hex `blake3` prefix when the ASCII slug is empty or collides with another normalized name in the same category). External pack snapshots coexist untouched under their own `source_pack_id` without overwrite or suppression, and derived entries are labeled `Character-derived` in list rows and previews and searchable via `"character-derived"`.
- **Structured elements only**: Extraction maps `spells`, `items`, `feats`, and `actions` from both D&D Beyond imports and custom PC sheets while skipping bare identity labels (`class`, `species`, `background`, `race`, `ancestry`) and blank names. Ephemeral play state (`uses_remaining`, `prepared`, `equipped`, `attuned`, `quantity`) is omitted to avoid churn. Duplicate `(category, normalized_name)` entries across PCs merge deterministically by preferring richer descriptions and unioning populated fields. `"actions"` is supported in filtering, previewing, and `Add to Character`.
- **Auto-refresh and orphan pruning**: Transactional semantic-diff reconciliation (`CampaignStore::reconcile_character_compendium_snapshots`) runs automatically on campaign create/open and after every GM-side PC mutation (local edits, vault import, D&D Beyond sync/merge, remote create/update/draft fast-forward, GM conflict resolution, and deletion). Only changed/new rows are written or broadcast, orphaned `campaign-characters` rows are auto-pruned, non-derived snapshots are never altered, and the Compendium Browser hides manual `Remove` on derived rows with `"Auto-synced from campaign PCs"`.
- **PC-only visibility boundary**: Only actors with `actor_kind == "pc"` contribute to derived snapshots; `"monster"` and `"npc"` actors are strictly excluded from derivation and P2P broadcast.

## Tracking
- GitHub issue: #95
