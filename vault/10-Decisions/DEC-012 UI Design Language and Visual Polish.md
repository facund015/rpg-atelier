---
id: DEC-012
type: decision
status: decided
crate_status: decided
tags:
  - decision
  - ui
  - design-language
  - rendering
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-006 UI Design Language and Visual Polish]]"
  - "[[DEC-003 Rendering Strategy]]"
  - "[[DEC-011 Open-Source License]]"
---

# DEC-012: UI Design Language and Visual Polish

## Choice
- **Theme ("Modern Dark Atelier")**:
  - Neutral obsidian slate surfaces (`#13151B` canvas, `#1A1D26` panels/HUD surfaces, `#242834` cards/elevated widgets, `#323846` subtle 1 px hairlines) so the UI stays genre-neutral across fantasy, sci-fi, and modern TTRPGs.
  - Warm brass/amber primary accent (`#D4A34F`) paired with crisp sapphire secondary (`#4F8CF5`) and semantic status tones (`#48B884` success, `#E56B6F` danger).
  - Optional user-selectable theme presets (`Dark Atelier` default, `Midnight`, `Atelier Light`) and accent presets (`Brass` default, `Sapphire`, `Emerald`, `Crimson`, `Amethyst`, `Copper`) available live via `General Settings` and persisted locally in `DATA_DIR/settings.json`.
  - Consistent corner radii (6–10 px on cards/HUD pills, 5 px on buttons/inputs), generous button/input padding, and clean section dividers.
- **Layout Architecture ("Launcher + Floating Tabletop HUD")**:
  - **Launcher view** (no active campaign or remote lobby): Centered clean workspace featuring side-by-side Campaign (`Create` / `Open`) and Join Lobby (`Nickname` / `Lobby ID`) cards plus the `Saved Lobbies` bookmark list with one-click `Join` and `Remove`.
  - **In-session tabletop workspace**: Full-bleed interactive battlemap canvas (`CentralPanel`) overlaid with non-obstructive floating HUD pills (top-left campaign/Main Menu/status pill expanding with available width, top-right P2P lobby pill with `Copy ID` and a persistent hover popup for manual Lobby ID selection, bottom-center canvas toolbar pill with `Select` / `Ruler` / `Snap` / zoom indicator / `Reset View`), plus a collapsible right drawer (`SidePanel`) containing Token Inspector, Scene Grid Settings, Dice Roller, and Session Log. Returning via `Main Menu`, `Leave`, or closing the window while in a campaign defers teardown to the next pre-paint frame to return safely to the Launcher.
- **Typography & Iconography**:
  - Bundle **`Inter`** (UI sans-serif, `OFL-1.1`) and **`JetBrains Mono`** (Lobby IDs, dice expressions/totals, ruler measurements, coordinates, `OFL-1.1`) as static font bytes via `egui::FontDefinitions`.
  - Use **`egui-phosphor` (`0.12`)** (`MIT OR Apache-2.0`, matching `egui 0.34`) registered in an isolated `FontFamily` (avoiding PUA collisions with `Inter`) alongside clear labels and tooltips across tools, lobby controls, and inspector actions.

## Rationale
- Obsidian slate keeps bright battlemap art, fog/token rings, and multi-system sheets readable without clashing with a single setting's aesthetic.
- Floating HUD pills maximize battlemap screen real estate—matching modern VTT ergonomics while staying 100% native `eframe`/`egui` (`DEC-003`) with zero WebView overhead.
- `OFL-1.1` fonts plus `MIT OR Apache-2.0` `egui-phosphor` align cleanly with `DEC-011` and work identically across macOS ARM, Windows 11, and Linux.

## Rejected
- Warm parchment/fantasy theme as default (visually clashes with sci-fi/cyberpunk/modern TTRPG campaigns).
- Static 2-row top toolbar crowding the battlemap viewport.
- Built-in default `egui` fonts without a dedicated monospace or monochrome vector icon set.
