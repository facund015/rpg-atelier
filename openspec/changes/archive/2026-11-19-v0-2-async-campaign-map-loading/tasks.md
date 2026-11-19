## 1. Core & Canvas Separation

- [x] 1.1 Store database path on `CampaignStore` with `CampaignStore::path(&self) -> &Path` in `crates/atelier-core/src/campaign.rs`.
- [x] 1.2 Extract `DecodedMapImage`, `decode_map_image`, and `CanvasState::upload_decoded_map` in `crates/atelier-app/src/canvas.rs`.

## 2. Async Worker Pipeline & UI

- [x] 2.1 Update `open_campaign_at`, `poll_async_loads`, `cancel_campaign_load`, `sync_active_map_texture`, and `cancel_map_decode` in `crates/atelier-app/src/main.rs` with generation-guarded background threads and `RepaintFn` wakeups.
- [x] 2.2 Render spinner + Cancel controls in `render_gm_launcher` and `render_hud_overlays`, locking conflicting role/campaign actions while loading.

## 3. Verification & Sync

- [x] 3.1 Update existing synchronous reopen tests and add `async_campaign_and_map_loading_cancels_and_ignores_stale_generations`.
- [x] 3.2 Sync delta spec to `openspec/specs/desktop-shell/spec.md` and pass tests, clippy, and strict OpenSpec validation.
