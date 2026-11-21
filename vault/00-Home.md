---
id: HOME
type: moc
status: active
tags:
  - moc
  - home
---

# RPG Atelier — Design Vault

- **Phase**: Crate Lock-In & Feature Specs (OpenSpec)
- **Rules**: See `../GEMINI.md`

## Maps of Content
- [[_Decisions-MOC|Decisions]] — Architectural and stack decisions (`DEC-NNN`)
- [[_Requirements-MOC|Requirements]] — Core product constraints (`REQ-NNN`)
- [[_Open-Questions-MOC|Open Questions]] — Ordered design queue (`OPEN-NNN`)

## Current Focus
Map-first v0.1 core (`DEC-006`), UI polish (`DEC-012`), all three starter system packs (`"dnd5e"`, `"cortex"`, `"pathfinder"` per [[DEC-008 System Pack Depth and Rollout]]), and offline character drafts with GM conflict resolution ([[DEC-009 State Authority and Offline Drafts]]) are implemented (`v0-1-*`, `v0-2-*`).

Next roadmap (`v0-3-*`, per [[DEC-013 External Compendium Packs and Offline Character Import]]):
1. `v0-3-dnd5e-edition-presets` — Add `5e (2014)` / `5.5e (2024)` setup presets inside `"dnd5e"`.
2. `v0-3-external-compendium-packs` — System-agnostic external JSON compendium schema, local loader, and snapshot-on-use storage (`rpg-atelier-source` contract).
3. `v0-3-offline-character-vault` — Standalone offline character builder with persistent campaign actor linking.
4. `v0-3-dndbeyond-importer` — D&D Beyond Public URL and local JSON import into the offline character vault.
