# Tasks

## 1. Centralized Layout Tokens & Uniform Helpers (`theme.rs`, `canvas.rs`)

- [x] 1.1 Add centralized corner radius, margin, role card height, and swatch tokens (`RADIUS_CARD`, `RADIUS_SUBCARD`, `RADIUS_CONTROL`, `MARGIN_CARD`, `MARGIN_SUBCARD`, `MARGIN_PANEL`, `ROLE_CARD_MIN_HEIGHT`, `SWATCH_SIZE`), solid `ScrollStyle` configuration, `show_full_width_card`, `show_full_width_subcard`, and `color_swatch_button` in `crates/atelier-app/src/theme.rs`, and reuse `theme` radii in `crates/atelier-app/src/canvas.rs` token/ruler pills.

## 2. Uniform Sidebar/Launcher Forms & Non-Overlapping HUD (`main.rs`)

- [x] 2.1 Update `render_hud_overlays` in `crates/atelier-app/src/main.rs` to measure `hud_top_right` and clamp/reflow `hud_top_left` without hardcoded reserve guesses so top HUD pills never overlap, and update Launcher (`render_role_selector`, `render_gm_launcher`, `render_player_launcher`, `render_profile_modal`) and `session_panel` (`Lobby Peers`, `render_scene_controls`, `Selected Token`, `Dice & Session Log`, and roll log cards) to use `theme` full-width containers, shared swatches, and aligned remaining-width input rows.

## 3. Verification

- [x] 3.1 Add headless `egui` layout tests in `crates/atelier-app/src/main.rs` verifying non-overlapping top HUD pills at narrow/wide viewports and uniform card widths across sidebar sections and variable-length dice roll entries, then run `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict "v0-1-ui-layout-polish"`.

## Workflow follow-up

- Sync `desktop-shell` spec, archive `v0-1-ui-layout-polish`, commit, push, and open a PR onto `main` referencing issues #11 and #12.
