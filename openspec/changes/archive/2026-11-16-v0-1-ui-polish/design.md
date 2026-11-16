# Design

## Context

`DEC-012` establishes the `Modern Dark Atelier` visual design language across `atelier-app` (`eframe` / `egui` `0.29`). Currently, `crates/atelier-app/src/main.rs` stacks unstyled `TopBottomPanel`, `SidePanel`, and plain-text buttons, while `crates/atelier-app/src/canvas.rs` uses raw hardcoded colors without shared tokens or crisp HUD chrome. See `proposal.md` for motivation.

## Goals / Non-Goals

**Goals:**
- Centralize color, radius, spacing, and typography tokens in `crates/atelier-app/src/theme.rs` and apply them once via `theme::install(&ctx)` at app startup.
- Embed `Inter` (UI sans, `OFL-1.1`), `JetBrains Mono` (code/Lobby IDs/dice/zoom, `OFL-1.1`), and `egui-phosphor` `0.7` (`MIT OR Apache-2.0`) glyphs via `egui::FontDefinitions`.
- Separate the idle state (`snapshot.is_none()`) into a clean centered Launcher (`Campaign`, `Join Lobby`, `Saved Lobbies` cards) instead of a permanent 2-row top toolbar above an empty screen.
- Switch the in-session workspace (`snapshot.is_some()`) to a full-bleed battlemap `CentralPanel` with floating `egui::Area` HUD pills (top-left campaign bar, top-right P2P lobby/peer popover pill, bottom-center tool/zoom pill) and a collapsible right `SidePanel` drawer (`drawer_open` toggle).
- Upgrade canvas token borders/initials and ruler distance label pill readability in `crates/atelier-app/src/canvas.rs`.

**Non-Goals:**
- Custom shaders, theme switching UI (light mode), or `egui_dock` tiling panes (still deferred per `DEC-003`).
- Any schema, storage, dice engine, or P2P protocol changes (`atelier-core` and `atelier-net` remain untouched).

## Decisions

1. **Dedicated `theme.rs` module in `atelier-app`**:
   - Rationale: Keeps palette constants (`BG_CANVAS`, `BG_PANEL`, `BG_CARD`, `BORDER_SUBTLE`, `ACCENT_BRASS`, `ACCENT_SAPPHIRE`, `STATUS_OK`, `STATUS_DANGER`), font installation, and small frame helpers (`card_frame`, `hud_pill_frame`, `mono_label`) in one file without bloating `main.rs`.
   - Alternatives considered: Inline styling inside `main.rs` (harder to maintain consistently across views).
2. **Bundled `OFL-1.1` TTF fonts + `egui-phosphor = "0.7"`**:
   - Rationale: Embedding static font bytes via `include_bytes!` works hermetically on macOS ARM, Windows 11, and Linux with zero OS font discovery issues, while `egui-phosphor` `0.7` targets `egui 0.29` under `MIT OR Apache-2.0` (`DEC-011`).
   - Alternatives considered: Pure `egui::Painter` geometric icons (more brittle boilerplate for 15+ distinct icons); system font lookup (inconsistent typography across OSes).
3. **`egui::Area` floating HUD pills anchored to the battlemap viewport**:
   - Rationale: Floating overlay pills over the `CentralPanel` preserve maximum map area, avoid shifting canvas coordinates when toggling HUD elements, and match VTT table ergonomics without WebView layers.
   - Alternatives considered: Retaining fixed multi-row `TopBottomPanel` (wastes vertical map space).
4. **Right drawer toggle (`drawer_open: bool`) with tabbed/sectioned cards**:
   - Rationale: Keeps Inspector (`Selected Token` when selected, `Scene & Grid Settings` when GM), `Dice Roller`, and `Session Log` organized inside one collapsible 320 px drawer, leaving room for future System Pack sheets (`DEC-008`).

## Risks / Trade-offs

- **Floating HUD clicks vs. canvas pointer input** -> Render `Area` HUD overlays above the `CentralPanel` canvas layer (`Order::Foreground`) or check `ctx.is_pointer_over_area()` / egui panel capture so dragging near a pill does not pan/measure underneath. Mitigate cleanly by giving the `CentralPanel` canvas zero conflicting raw-input bypasses (`Response` + `Sense::click_and_drag()` respects higher-order `Area` hit-testing, and `ctx.wants_pointer_input()` guards `ui.input(...)` drags cleanly).
- **Binary size with embedded TTF fonts** -> Keep embedded font set minimal (`Inter-Regular.ttf`, `Inter-SemiBold.ttf`, `JetBrainsMono-Regular.ttf`, plus Phosphor Regular from `egui-phosphor`), keeping total font footprint around ~1 MB.
