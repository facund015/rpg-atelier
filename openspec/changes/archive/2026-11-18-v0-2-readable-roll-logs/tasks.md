# Tasks

- [x] 1.1 Refactor `RollOutcome::summary()` (via `summary_with_target`) in `crates/atelier-core/src/dice.rs` to produce headline-first plain text without `!..!` / `~..~` ASCII markers, and add `ParsedRollSummary` + `parse_roll_log_content` with legacy `=> [...]` fallback.
- [x] 1.2 Update `trigger_actor_check` and `RemoteRollActorCheck` in `crates/atelier-app/src/main.rs` to use `summary_with_target` for queued challenge targets.
- [x] 1.3 Update `render_log_entry_contents` in `crates/atelier-app/src/main.rs` to render structured headers, primary total/verdict/effect badges, styled die chips (kept, extra, modifier, unkept, excluded), and secondary expression details while keeping collapsed previews compact.
- [x] 1.4 Add unit tests in `crates/atelier-core/src/dice.rs` and `crates/atelier-app/src/main.rs` covering summary formatting, parser round-trip + legacy fallback, and collapsed/expanded HUD rendering without overlap.
- [x] 1.5 Run `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict "2026-11-18-v0-2-readable-roll-logs"`, then sync specs and archive.
