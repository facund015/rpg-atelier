# Change: Human-Readable Roll Messages in Session Log (#25)

## Why

Roll entries in the Dice & Session Log currently render as one dense, pipe-delimited string packed with raw ASCII sigils (`!d8:1!`, `~d6:2~`), bracketed metadata prefixes, and trailing target notes, making multi-die pool rolls and challenges difficult to scan at a glance.

## What Changes

- Update `RollOutcome::summary()` (and add `RollOutcome::summary_with_target`) in `crates/atelier-core/src/dice.rs` to format a headline-first, plain-text summary (total/all-excluded and target outcome first, followed by effect dice, grouped kept/extra/unkept/excluded dice without `!..!` or `~..~` sigils, modifier, and raw expression).
- Add `ParsedRollSummary` and `parse_roll_log_content` in `crates/atelier-core/src/dice.rs` to parse both the updated summary format and legacy `=> [...]` log entries cleanly.
- Update `trigger_actor_check` and `RemoteRollActorCheck` in `crates/atelier-app/src/main.rs` to pass queued challenge targets directly to `summary_with_target` instead of appending trailing `[vs ...]` text.
- Update `render_log_entry_contents` in `crates/atelier-app/src/main.rs` to render structured visual hierarchy (action/challenge header, primary total/verdict/effect badges, styled kept/extra/unkept/excluded die chips, and secondary raw expression) while keeping collapsed HUD bar previews compact.

## Impact

- `crates/atelier-core/src/dice.rs`
- `crates/atelier-app/src/main.rs`
- `openspec/specs/dice-roller/spec.md`
- `openspec/specs/desktop-shell/spec.md`
