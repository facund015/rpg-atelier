# Tasks

## 1. Typography, Icons & Theme Foundation (`atelier-app`)

- [x] 1.1 Add `egui-phosphor = "0.7"` (`MIT OR Apache-2.0`) to `Cargo.toml` and `crates/atelier-app/Cargo.toml`, bundle `Inter` and `JetBrains Mono` (`OFL-1.1`) font assets with `OFL.txt` under `crates/atelier-app/assets/fonts/`, and verify `cargo check -p atelier-app` resolves dependencies cleanly.
- [x] 1.2 Create `crates/atelier-app/src/theme.rs` implementing Modern Dark Atelier palette tokens, custom `egui::Visuals` / spacing setup, font registration (`Inter`, `JetBrains Mono`, `egui-phosphor`), and frame/pill/badge helpers, plus unit tests verifying font initialization on `egui::Context`.

## 2. Launcher Workspace (`atelier-app`)

- [x] 2.1 Replace the unstyled top-bar + empty canvas placeholder when `snapshot.is_none()` with a centered Launcher workspace featuring Campaign (`Create` / `Open`), Join Lobby (`Nickname` / `Lobby ID`), and `Saved Lobbies` cards (`Join` / `Remove`), verifying controller tests cover Launcher/idle return behavior on closing or leaving a lobby.

## 3. Floating Tabletop HUD, Collapsible Drawer & Canvas Polish (`atelier-app`)

- [x] 3.1 Update `crates/atelier-app/src/main.rs` so active sessions render a full-bleed battlemap `CentralPanel`, top-left campaign bar pill (`Close` / `Import Map` / `Spawn Token` / `Drawer Toggle`), top-right P2P lobby & peer status pill (`Host` / `Copy ID` / `Peers`), bottom-center tool pill (`Select`, `Ruler`, `Snap`, zoom percentage, `Reset View`), and a collapsible right `SidePanel` drawer (`Selected Token`, `Scene & Grid`, `Dice Roller`, `Session Log`), verifying `cargo test -p atelier-app` passes.
- [x] 3.2 Update `crates/atelier-app/src/canvas.rs` to consume `theme` canvas/grid/ruler/token tokens, render a high-contrast ruler distance badge backdrop, refine selection halo styling, and guard pointer input when hovering HUD overlays, verifying existing and updated canvas unit tests pass.

## 4. Integration Check

- [x] 4.1 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` and verify zero warnings or test failures.
