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
Map-first v0.1 core (`DEC-006`), UI polish (`DEC-012`), all three starter system packs (`"dnd5e"`, `"cortex"`, `"pathfinder"` per [[DEC-008 System Pack Depth and Rollout]]), offline character drafts with GM conflict resolution ([[DEC-009 State Authority and Offline Drafts]]), the `v0-3-*` roadmap ([[DEC-013 External Compendium Packs and Offline Character Import]]: edition presets, external compendium packs, offline character vault, and D&D Beyond importer), and the `v0-4-*` features (compendium replacement and schema, monsters and token health bars, actions/targeting/combat math, initiative tracker, inventory/currency/notifications, two-column drawer UI, and upgraded D&D Beyond importer) are implemented and archived.

[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]] Phases 0–5 (including `2026-12-21-ddb-inbound-gamelog-and-sheet-sync`, locking `tokio-tungstenite` behind `atelier-net/ddb-auth` for live inbound Game Log events and echo-suppressed sheet sync) are implemented, synced, and archived. There are currently no active OpenSpec changes open.

Documented next steps:
- **Bug Fixes**: Spell upcasting and D&D Beyond scaling import (GitHub #92); macOS Keychain prompt storm from uncached session reads and ad-hoc dev signatures (GitHub #93); hide empty `Class` and `Background` identity fields on monster cards (GitHub #96).
- **Major Features**: Multi-map scenes ([[DEC-015 Multi-Map Scenes]], [[OPEN-007 Multi-Map Scene Data Model and Canvas Semantics]], GitHub #94); character-derived campaign compendium snapshots ([[DEC-016 Character-Derived Campaign Compendium Snapshots]], [[OPEN-008 Character-Derived Compendium Snapshot Lifecycle]], GitHub #95).
