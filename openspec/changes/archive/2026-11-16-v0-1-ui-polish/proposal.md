# Proposal

## Why

The core v0.1 tabletop mechanics, P2P lobby, and persistent bookmarks are complete, leaving an unstyled default `egui` interface with crowded static top rows and plain text controls. Applying the Modern Dark Atelier design language (`DEC-012`) gives the native desktop client a cohesive, battlemap-first layout, legible typography, and crisp monochrome icons across macOS, Windows, and Linux.

## What Changes

- Apply a centralized `Modern Dark Atelier` theme (`crates/atelier-app/src/theme.rs`) configuring obsidian slate surfaces (`#13151B` canvas, `#1A1D26` panels, `#242834` cards), brass/amber (`#D4A34F`) and sapphire (`#4F8CF5`) accents, semantic status colors, consistent corner radii, and spacing tokens.
- Bundle `Inter` (sans UI), `JetBrains Mono` (Lobby IDs, dice rolls, coordinates), and `egui-phosphor` (`0.7`) icon glyphs via `egui::FontDefinitions` at app startup.
- Replace the empty central placeholder and top-bar clutter with a dedicated Launcher view (side-by-side Campaign and Join Lobby cards plus the `Saved Lobbies` bookmark list) when no campaign or remote lobby is active.
- Redesign the in-session workspace around a full-bleed battlemap canvas overlaid with non-obstructive floating HUD pills (top-left campaign/close pill, top-right P2P lobby & peer pill, bottom-center canvas toolbar pill with `Select`, `Ruler`, `Snap`, zoom readout, and `Reset View`) plus a collapsible right drawer (`SidePanel`) for Scene/Grid, Selected Token Inspector, Dice Roller, and Session Log.
- Refine canvas token and ruler visual presentation (token initials/rings and high-contrast ruler distance badge) in `crates/atelier-app/src/canvas.rs`.

## Capabilities

### New Capabilities

### Modified Capabilities
- `desktop-shell`: Transition the workspace layout to a Launcher view when idle and a full-bleed battlemap with floating HUD pills and a collapsible right drawer in-session, styled with the Modern Dark Atelier theme, monospace data typography, and Phosphor icons (`DEC-012`).

## Impact

- `Cargo.toml`, `crates/atelier-app/Cargo.toml`: Add `egui-phosphor = "0.7"` (`MIT OR Apache-2.0`).
- `crates/atelier-app/assets/fonts/`: Add `OFL-1.1` font assets (`Inter`, `JetBrains Mono`) and license notice.
- `crates/atelier-app/src/theme.rs`, `crates/atelier-app/src/main.rs`, `crates/atelier-app/src/canvas.rs`: Centralized theme/font initialization, Launcher screen, floating HUD overlays, collapsible drawer, and polished token/ruler painting.
- Zero changes to `atelier-core` schemas, `atelier-net` wire protocol, or cloudless P2P behavior.
