# Tasks

## 1. Dynamic Theme Palette (`theme.rs`)

- [x] 1.1 Add `ThemePreset` (`DarkAtelier`, `Midnight`, `AtelierLight`), `AccentPreset` (`Brass`, `Sapphire`, `Emerald`, `Crimson`, `Amethyst`, `Copper`), `ThemePalette`, thread-local `ACTIVE_PALETTE`, `apply_appearance(ctx, theme, accent)`, and token accessor functions (`bg_canvas()`, `bg_panel()`, `accent()`, `text_primary()`, etc.) in `crates/atelier-app/src/theme.rs`, updating all theme frame/button helpers to read `ACTIVE_PALETTE`; verify with unit tests covering default parity, every `(ThemePreset, AccentPreset)` pair, light-theme contrast separation, and `apply_appearance` updating `egui::Visuals` via `cargo test -p atelier-app theme::`.
- [x] 1.2 Replace direct palette constant reads (`theme::BG_*`, `theme::ACCENT_*`, `theme::TEXT_*`, `theme::BORDER_*`, `theme::STATUS_*`, `theme::GRID_LINE`, `theme::RULER_*`) across `crates/atelier-app/src/canvas.rs` and `crates/atelier-app/src/main.rs` with the corresponding dynamic `theme::*()` accessors so theme and accent switches apply live everywhere; verify zero stale direct palette constant reads remain via `grep` and confirm `RUSTFLAGS="-D warnings" cargo check -p atelier-app` succeeds.

## 2. Unified Settings Persistence (`main.rs` / `canvas.rs`)

- [x] 2.1 Derive `Serialize`/`Deserialize` on `CanvasInputMode` and introduce `AppSettings` (`theme`, `accent`, `canvas_input_mode`, `auto_check_updates`, `skipped_version`) persisted at `DATA_DIR/settings.json` with fallback migration from legacy `DATA_DIR/update_prefs.json` and safe default fallback on corrupt JSON; verify round-trip, legacy migration, and corrupt-file fallback with unit tests via `cargo test -p atelier-app settings_prefs`.

## 3. Gear Button, Update Notification Indicator & `General Settings` Modal (`main.rs`)

- [x] 3.1 Remove `render_launcher_update_footer` and `render_launcher_update_banner` from `render_launcher`, add the top-right Launcher corner gear button (`egui::Area`) with a subtle clickable update notification indicator shown only for `Available`, `Downloading`, or `ManualFallback` states, and add a compact gear icon button to the in-session `hud_top_right` pill (never showing the update indicator in-session); verify Launcher layout height is unchanged and the idle Launcher renders no update bar.
- [x] 3.2 Implement the dismissible `General Settings` modal (`Appearance`, `Controls`, and `Updates` tabs) supporting live theme preset switching, accent swatch selection, canvas input mode selection, `Reset Defaults`, `Escape`/`Close` dismissal, full updater controls on the Launcher, and disabled download/apply controls with explanatory notice during active campaigns/lobbies; verify modal tabs, live theme/accent switching, `Reset Defaults`, update notification click-through to `Updates`, `Skip`/cancel, and active-session gating via `cargo test -p atelier-app settings` and `cargo test -p atelier-app updater`.

## 4. Docs & Full Integration Verification

- [x] 4.1 Update `vault/10-Decisions/DEC-012 UI Design Language and Visual Polish.md` to document optional user-selectable theme and accent presets with `Dark Atelier` + `Brass` as defaults, then run `RUSTFLAGS="-D warnings" cargo test --workspace`, `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features`, and `openspec validate "general-settings" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Sync `desktop-shell` delta spec, archive `general-settings`, and open a PR onto `main` after implementation completes.
- Optionally bump to `v0.2.1` or `v0.3.0` and trigger `release.yml` to verify live `v0.2.0` -> new version auto-updating end-to-end.
