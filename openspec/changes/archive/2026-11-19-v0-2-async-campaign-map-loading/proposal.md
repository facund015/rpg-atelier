# Change: Asynchronous Campaign Loading and Map Texture Decoding (#33)

## Why

Opening campaigns containing large battlemaps or decoding battlemap textures previously executed synchronous SQLite asset reads and `image::load_from_memory` decoding directly on the `eframe`/`egui` UI thread, causing visible window freezes.

## What Changes

- Store the opened/created database `path` on `CampaignStore` and expose `CampaignStore::path(&self) -> &Path` in `crates/atelier-core/src/campaign.rs`.
- Extract `DecodedMapImage`, `decode_map_image`, and `CanvasState::upload_decoded_map` in `crates/atelier-app/src/canvas.rs` so CPU image decoding to RGBA runs off the UI thread while GPU texture upload stays on the `egui::Context` thread.
- Update `open_campaign_at` and `sync_active_map_texture` in `crates/atelier-app/src/main.rs` to run SQLite opens, snapshot/asset reads, and RGBA decoding on background worker threads with generation counters (`campaign_load_gen`, `map_decode_gen`) that discard stale results after cancellation or subsequent requests, invoking `repaint()` upon completion.
- Add loading indicators (`egui::Spinner`) with **Cancel** controls (`cancel_campaign_load`, `cancel_map_decode`) in the GM Launcher and active-session HUD while background work runs.

## Impact

- `crates/atelier-core/src/campaign.rs`
- `crates/atelier-app/src/canvas.rs`
- `crates/atelier-app/src/main.rs`
- `openspec/specs/desktop-shell/spec.md`
