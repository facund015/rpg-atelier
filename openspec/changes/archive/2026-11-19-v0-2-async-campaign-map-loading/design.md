## Context

Issue #33 moves campaign opening (SQLite open, snapshot load, initial battlemap asset read + RGBA decode) and runtime battlemap asset decoding off the `egui` UI thread to prevent window hangs.

## Decisions

- **Generation-Guarded Channels + Repaint Wakeups**: Use `std::sync::mpsc` channels tagged with monotonic generation counters (`campaign_load_gen`, `map_decode_gen`) paired with the app's `RepaintFn`. Any worker finishing after a cancel (`cancel_campaign_load` / `cancel_map_decode`) or after a newer request starts is discarded cleanly when polled in `render_ui` / `sync_active_map_texture`.
- **Two-Stage Decode & Upload**: Offload `image::load_from_memory` and `ColorImage::from_rgba_unmultiplied` into `canvas::decode_map_image` on background worker threads, keeping only `ctx.load_texture` (`CanvasState::upload_decoded_map`) on the UI thread.
- **Responsive Cancel & Lockout**: Display a spinner and `Cancel` button in `render_gm_launcher` during campaign loading and in `hud_top_left` during map decoding while preventing conflicting role switches or duplicate campaign opens until loading completes or is cancelled.
