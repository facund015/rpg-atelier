# Proposal

## Why

Top HUD bars (`hud_top_left` and `hud_top_right`) currently render as independent overlays with hardcoded reserve guesses and can overlap or clip on narrower viewports (GitHub issue #11). Meanwhile, sidebar sections, dice roll log cards, form inputs, and color swatches use inconsistent ad-hoc widths, margins, and roundings across `theme.rs`, `canvas.rs`, and `main.rs` (GitHub issue #12), causing ragged card widths in the campaign sidebar.

## What Changes

- Replace fixed `right_reserved` HUD assumptions with exact same-frame right-pill measurement: truncate overflowing status/campaign text within remaining top-row space or cleanly wrap the left pill onto a second row when horizontal budget is tight.
- Centralize corner radii, margins, swatch dimensions, and full-width card/row helpers in `theme.rs`.
- Make all campaign sidebar cards (`Lobby Peers`, `Scene & Tokens`, `Selected Token`, `Dice & Session Log`, and every session log card) span uniform full panel width, reserve non-overlapping `ScrollArea` scrollbar spacing, align labeled inputs cleanly edge-to-edge, match height across side-by-side role cards, and reuse `theme` radii in `canvas.rs` pills.

## Capabilities

### New Capabilities
*(none — fixes HUD layout collision and UI sizing consistency in `desktop-shell`)*

### Modified Capabilities
- `desktop-shell`: Guarantee non-overlapping responsive top HUD pills at any supported window size or drawer state, and enforce standardized widths, form alignment, margins, and corner radii across Launcher, modal, HUD, and side panel controls.

## Impact

- `crates/atelier-app/src/theme.rs`: Layout/radius/swatch constants, solid non-overlapping scrollbar style, `show_full_width_card`, `show_full_width_subcard`, and `color_swatch_button` helpers.
- `crates/atelier-app/src/main.rs`: Collision-free `render_hud_overlays`, full-width sidebar sections and roll log cards, edge-aligned form rows across Launcher, profile modal, and side panel, plus headless layout geometry tests.
- `crates/atelier-app/src/canvas.rs`: Reuse `theme` rounding constants on token label and ruler pills.
