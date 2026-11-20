# Change: Structured Roll Display in Opposition Queue (#31)

## Why

The Character view's **Opposition Queue** (`crates/atelier-app/src/main.rs`) previously rendered `front.summary` with raw monospace text (`theme::mono(&front.summary)`), breaking visual consistency with the general session roll log's parsed total headlines, target/effect pills, and die chips.

## What Changes

- Extract `render_parsed_roll_summary` and add `render_roll_summary_str` in `crates/atelier-app/src/main.rs` so roll summary rendering is shared between log entries and opposition queue items without duplication.
- Render `front.summary` in full structured format and secondary queued challenge summaries (`#2..#N`) as well as GM `Opposition Queue` item summaries in compact structured format.
- Add headless UI test coverage verifying both Character and GM opposition queue views render structured pool and static-target summaries cleanly.

## Impact

- `crates/atelier-app/src/main.rs`
- `openspec/specs/desktop-shell/spec.md`
