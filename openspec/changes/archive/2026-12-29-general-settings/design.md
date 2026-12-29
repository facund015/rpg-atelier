# Design

## Context

See `proposal.md` for motivation and scope. Current state in `crates/atelier-app`:
- `src/theme.rs` defines the `Modern Dark Atelier` palette (`DEC-012`) as compile-time `pub const Color32` constants (`BG_CANVAS`, `BG_PANEL`, `ACCENT_BRASS`, `TEXT_PRIMARY`, etc.) consumed directly across `src/main.rs` (239 references) and `src/canvas.rs` (47 references).
- `src/main.rs` stores update preferences in `DATA_DIR/update_prefs.json` via `UpdatePrefs`, renders a permanently anchored `render_launcher_update_footer` and `render_launcher_update_banner` inside `render_launcher`, and stores `CanvasInputMode` only in memory on `CanvasState`.
- `render_ui` renders Launcher views when `self.snapshot.is_none()` and the floating tabletop HUD (`hud_top_right` pill) when a campaign or lobby is active.

## Goals / Non-Goals

**Goals:**
- Unify user-local app settings (`theme`, `accent`, `canvas_input_mode`, `auto_check_updates`, `skipped_version`) in `DATA_DIR/settings.json` with seamless fallback migration from `DATA_DIR/update_prefs.json`.
- Make theme and accent changes apply live on the next frame across both Launcher and tabletop canvas without restarting, while preserving parallel `cargo test` isolation.
- Remove permanent update-bar chrome from Launcher views and surface pending updates solely via a subtle clickable notification indicator beside the Launcher gear button.
- Preserve strict active-session safety: active campaigns and lobbies hide the update indicator and disable download/apply controls inside `General Settings`.

**Non-Goals:**
- Arbitrary custom hex color pickers or user-authored CSS/JSON theme files (curated presets keep contrast reliable across all panels and canvas overlays).
- Cloud-synced preferences or per-campaign theme overrides.
- Changes to P2P wire protocol, SQLite schema, or `atelier-net` signing/manifest verification.

## Decisions

### 1. Unified `AppSettings` store (`DATA_DIR/settings.json`) with legacy fallback
- Define `AppSettings` in `crates/atelier-app/src/main.rs` (persisted via `SavedCampaignsStore::default_data_dir().join("settings.json")`) with `#[serde(default)]` fields:
  - `theme: theme::ThemePreset` (default `DarkAtelier`)
  - `accent: theme::AccentPreset` (default `Brass`)
  - `canvas_input_mode: CanvasInputMode` (default `Auto`, adding `Serialize`/`Deserialize` with `#[serde(default)]` safety)
  - `auto_check_updates: bool` (default `true`)
  - `skipped_version: Option<String>` (default `None`)
- On load:
  1. If `settings.json` exists and parses cleanly, return it.
  2. If `settings.json` exists but is corrupt, fall back to `AppSettings::default()` without blocking startup.
  3. If `settings.json` does not exist and legacy `update_prefs.json` exists, read `auto_check_updates` and `skipped_version` from `update_prefs.json` into defaults so existing user update preferences are preserved without deleting the legacy file until they save.
- Keep `UpdatePrefs` fields embedded or delegated directly on `AppSettings` so updater code paths share a single persisted file.

### 2. Thread-local `ThemePalette` for live switching and parallel test safety
- Define `#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]` enums in `crates/atelier-app/src/theme.rs`:
  - `ThemePreset`: `DarkAtelier` (`#13151B` obsidian slate, default), `Midnight` (deep blue-black `#0D1017` / `#131823`), `AtelierLight` (warm neutral light slate `#F2F3F6` / `#FFFFFF` / `#1D2330` text).
  - `AccentPreset`: `Brass` (`#D4A34F`, default), `Sapphire` (`#4F8CF5`), `Emerald` (`#3FB584`), `Crimson` (`#DE5D68`), `Amethyst` (`#9B7BEA`), `Copper` (`#D9824C`).
- Derive a complete `Copy` struct `ThemePalette` containing all surface, border, text, primary accent (plus hover/active/tinted bg/border/on-accent text), secondary accent, status, grid, and ruler tokens tuned per `(ThemePreset, AccentPreset)` pair.
- Store the active palette in `thread_local! { static ACTIVE_PALETTE: Cell<ThemePalette> = Cell::new(ThemePalette::default()); }` rather than a process-global mutex/static so parallel Rust unit tests changing themes on separate threads never race or pollute each other.
- Expose lightweight accessor functions (`theme::bg_canvas()`, `theme::bg_panel()`, `theme::accent()`, `theme::text_primary()`, etc.) and keep existing `pub fn card_frame()`, `subcard_frame()`, `hud_pill_frame()`, `primary_button()`, `chip_button()`, `muted()`, etc. reading from `ACTIVE_PALETTE`.
- Expose `pub fn apply_appearance(ctx: &egui::Context, preset: ThemePreset, accent: AccentPreset)` which updates `ACTIVE_PALETTE` and re-applies `egui::Visuals` onto `ctx` (called once on startup after fonts install, once whenever settings change, and at the top of `render_ui` if the app's settings differ from the current thread's active palette).
- Replace direct palette constant reads (`theme::BG_*`, `theme::ACCENT_BRASS*`, `theme::TEXT_*`, `theme::BORDER_*`, `theme::STATUS_*`, `theme::GRID_LINE`, `theme::RULER_*`) in `src/main.rs` and `src/canvas.rs` with the corresponding `theme::*()` accessors so every custom frame, canvas overlay, and button responds immediately to theme/accent changes.
- **Alternative considered**: Keeping `pub const` colors and requiring an app restart. Rejected because live preview in `General Settings` is core to modern theme/accent selection and `egui::Visuals` already updates instantaneously.

### 3. Unified pinned top Launcher bar and subtle update notification indicator
- **Launcher (`self.snapshot.is_none()`)**: Always render `egui::Panel::top("launcher_top_bar")` with uniform minimum row height so entering or leaving a role never shifts the hero title or cards vertically. On the Role Selector screen (`launcher_role.is_none()`), show only the gear button (`icons::GEAR`) and optional subtle `icons::ARROW_CIRCLE_UP` update notification indicator on the right. Inside GM/Player role menus (`launcher_role.is_some()`), show `Change Role`, `Role: ...`, `D&D Beyond`, `Compendiums`, `Browser`, and the settings/update controls on the right.
- **Active tabletop session (`self.snapshot.is_some()`)**: Add a compact gear icon button (`icons::GEAR`, tooltip `"General Settings"`) inside the existing `hud_top_right` pill next to the drawer toggle button. Never show the update notification indicator while a campaign or lobby is active.
- Remove `render_launcher_update_footer` and `render_launcher_update_banner` from `render_launcher` completely.

### 4. `General Settings` modal layout and active-session safety
- Track `settings_modal_open: bool` and `settings_tab: SettingsTab` (`Appearance`, `Controls`, `Updates`) on `AtelierApp`.
- Render the modal (`egui::Window::new("General Settings")`, centered, collapsible=false, resizable=false, max width `520 px`, `Escape` and `Close` button dismiss) whenever `self.settings_modal_open` is true, on both Launcher and active session frames.
- Tabs:
  - **Appearance**: Theme preset selector cards (`Dark Atelier`, `Midnight`, `Atelier Light`), Accent swatch selector (`Brass`, `Sapphire`, `Emerald`, `Crimson`, `Amethyst`, `Copper`) with crisp live preview row, and `Reset Defaults` button.
  - **Controls**: Canvas input mode selector (`Auto`, `Trackpad`, `Mouse`) mirrored to `self.canvas.input_mode` and persisted immediately.
  - **Updates**: Current version (`v{CARGO_PKG_VERSION}`), `Auto-check on startup` checkbox, `Check for Updates` button (disabled while checking/downloading/applying), inline status for `Checking` / `UpToDate` / `Error` (with `Retry`), `Available` details (`Update & Restart` or `Download Update`, `Release Notes`, `Skip`), `Downloading` progress bar + `Cancel`, `Applying` status, and `ManualFallback` guidance (`Open Download Folder`, `Release Notes`). When `self.snapshot.is_some()`, show a short muted notice (`"Return to the Launcher to download or apply updates."`) and disable download/apply buttons while still allowing checking version info and toggling `Auto-check`.

## Risks / Trade-offs

- **Light theme contrast across custom canvas overlays and tinted buttons** → Mitigation: Define explicit `AtelierLight` tokens for `text_primary`, `text_muted`, `text_on_accent`, `bg_panel_translucent`, `ruler_label_bg`, `grid_line`, and button fills/borders; add unit tests verifying contrast separation (`bg_canvas` vs `text_primary`) and non-empty palette derivation for every `(ThemePreset, AccentPreset)` pair.
- **Overlapping `launcher_settings_corner` on very narrow viewports** → Mitigation: Keep the corner pill compact (~32 px icon-only button, ~56 px when update dot is visible) anchored at the top-right viewport edge where the centered hero title leaves horizontal margin; clamp safely inside `content_rect`.
- **Legacy `update_prefs.json` coexistence** → Mitigation: Read `update_prefs.json` only when `settings.json` does not yet exist; never delete user files automatically, so rolling back to `v0.2.0` still finds the old file intact.
