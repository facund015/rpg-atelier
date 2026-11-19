## Context

Issue #31 notes that `front.summary` in the Characters drawer **Opposition Queue** rendered raw monospace text rather than parsed totals, effect dice, excluded dice, and die chips.

## Decisions

- **Shared Renderer Extraction**: Move the `ParsedRollSummary` rendering block out of `render_log_entry_contents` into `render_parsed_roll_summary(ui, parsed, compact, show_header)` and wrap `dice::parse_roll_log_content` inside `render_roll_summary_str(ui, summary, compact)` so both Session Log entries and Opposition Queue entries share identical formatting and fallback handling.
- **Full vs. Compact Hierarchy**: Render `#1` (`front.summary`) non-compact on the character sheet so players inspect every kept, unkept, excluded, and effect die before rolling against it; render subsequent queued entries (`#2..#N`) and GM queue rows compactly.
