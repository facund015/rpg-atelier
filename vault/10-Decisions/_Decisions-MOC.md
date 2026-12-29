---
id: MOC-DECISIONS
type: moc
status: active
tags:
  - moc
  - decision
related:
  - "[[00-Home]]"
---

# Decisions MOC

Status values: `decided` | `proposed` | `superseded`

## Decided Constraints
- [[DEC-001 Target Platforms]] — macOS ARM, Windows 11, Linux (`decided`)
- [[DEC-002 Core Language]] — Rust (`decided`)
- [[DEC-003 Rendering Strategy]] — Native GPU rendering (`eframe` + `wgpu`), no WebView in VTT; sign-in subprocess exception per [[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]] (`decided`)
- [[DEC-004 Hosting and Networking]] — Cloudless GM-hosted client (`iroh` + `iroh-blobs`) (`decided`)
- [[DEC-005 Distribution and Monetization]] — Non-commercial public open-source release under `AGPL-3.0-or-later` (`decided`)
- [[DEC-006 MVP v0.1 Scope]] — Map-first Owlbear-style vertical slice (`decided`)
- [[DEC-007 Feature Specification Workflow]] — OpenSpec (`spec-driven`) for feature implementations (`decided`)
- [[DEC-008 System Pack Depth and Rollout]] — Full scripted system packs; D&D (`5e` 2014 / `5.5e` 2024 presets), then Cortex, then Pathfinder (`decided`)
- [[DEC-009 State Authority and Offline Drafts]] — GM canonical authority; own-character offline drafts with GM conflict resolution (`decided`)
- [[DEC-010 Asset Sync and Caching]] — Smart P2P sync: hash dedup, active-scene priority, LRU cache (`decided`)
- [[DEC-011 Open-Source License]] — `AGPL-3.0-or-later` copyleft license (`decided`)
- [[DEC-012 UI Design Language and Visual Polish]] — Modern Dark Atelier palette, Launcher + Floating HUD, bundled `Inter` + `JetBrains Mono` + `egui-phosphor` (`decided`)
- [[DEC-013 External Compendium Packs and Offline Character Import]] — External JSON content packs (`rpg-atelier-source`), standalone offline character vault with persistent campaign link, and D&D Beyond JSON/URL import; opt-in sign-in added by [[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]] (`decided`)
- [[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]] — Opt-in D&D Beyond sign-in via short-lived native WebView subprocess, OS keychain storage, Bearer sync, and Game Log; clean-room Rust (`decided`)
- [[DEC-015 Multi-Map Scenes]] — Replace single-map scenes with multi-map scenes, double-click GM map moving, and dedicated `Scenes` HUD button (`decided`)
- [[DEC-016 Character-Derived Campaign Compendium Snapshots]] — Auto-populate campaign `compendium_snapshots` from every player character in the campaign (`decided`)
- [[DEC-017 Co-GM Delegation in GM-Hosted Lobbies]] — Host-granted, campaign-persisted Co-GM role with full GM gameplay/actor/conflict parity, Co-GM map/token asset uploads, and strict Host-only admin boundaries (`decided`)
