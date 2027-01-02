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

[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]] Phases 0–5 (including `2026-12-21-ddb-inbound-gamelog-and-sheet-sync`, locking `tokio-tungstenite` behind `atelier-net/ddb-auth` for live inbound Game Log events and echo-suppressed sheet sync) are implemented, synced, and archived. Roadmap bug fixes (#92 spell upcasting via PR #97, #93 macOS Keychain session cache via PR #98, and #96 monster identity field visibility via PR #99), multi-map scenes (#94, [[DEC-015 Multi-Map Scenes]], `2026-12-25-multi-map-scenes` via PR #100, resolving [[OPEN-007 Multi-Map Scene Data Model and Canvas Semantics]]), character-derived campaign compendium snapshots (#95, [[DEC-016 Character-Derived Campaign Compendium Snapshots]], `2026-12-26-character-compendium-snapshots` via PR #102, resolving [[OPEN-008 Character-Derived Compendium Snapshot Lifecycle]]), compendium schema v2 standardization (`2026-12-26-compendium-schema-v2-standardization` via PR #103), compendium browser target selector (`2026-12-26-compendium-browser-target-selector` via PR #104), passive item stat bonuses (`2026-12-27-passive-item-stat-bonuses`, Issue #105, PR #110), cantrip scaling and monster actions (`2026-12-27-cantrip-scaling-and-monster-actions`, Issue #106, PR #111), [[DEC-017 Co-GM Delegation in GM-Hosted Lobbies]] (resolving [[OPEN-009 Co-GM Delegation Model]], `2026-12-27-co-gm-delegation`, Issue #107, PR #113), deterministic combat test seeding and vault refresh (Issue #108, PR #115), selected-token canvas overlay (`2026-12-27-selected-token-canvas-overlay`, Issue #112, PR #116), background host processing (`2026-12-27-background-host-processing`, Issue #114, PR #117), cross-platform release packaging (`2026-12-27-cross-platform-release-packaging`, Issue #109, PR #118), housekeeping (`saved_lobbies.json` data path, PR #119), compact Characters sidebar toolbar (`2026-12-27-compact-characters-sidebar-toolbar`, PR #120), `rust-cache` + 3-OS release verification (PR #121), initial `v0.1.0` GitHub Release, and public `AGPL-3.0-or-later` launch with `CONTRIBUTING.md`, `CODEOWNERS`, and `Protect main` ruleset (PRs #122–#123) are complete. All open questions (`OPEN-001`–`OPEN-009`) are resolved. Signed auto-updates and P2P handshake version notices (`2026-12-29-auto-updater`), General Settings and unified Launcher top bar (`2026-12-29-general-settings`), compact Launcher campaign/lobby modals (`2026-12-29-compact-launcher-campaigns-and-lobbies`), unified Offline Sheet Vault UI parity (`2026-12-29-offline-sheet-vault-ui-parity`), shared D&D Beyond accounts with the Main Menu Account Manager (`2026-12-30-ddb-shared-accounts-manager`), D&D 5e automated roll effects (`2027-01-02-dnd5e-automated-roll-effects`, Issue #132), GM-controlled Fog of War (`2027-01-02-fog-of-war`, Issue #126), dynamic ruler center/vertex snapping (`2027-01-02-dynamic-ruler-snap`, Issue #135), and canvas AoE templates, freehand drawing, ephemeral map pings, and OS-aware read-only Keybinds (`2027-01-02-canvas-overlays-and-pings`, Issue #127) are implemented, synced, and archived, with no active OpenSpec change pending.
