## 1. Shared Roll Summary Rendering

- [x] 1.1 Extract `render_parsed_roll_summary` and add `render_roll_summary_str` in `crates/atelier-app/src/main.rs`.
- [x] 1.2 Update Characters **Opposition Queue** (`#1` full, `#2..#N` compact) and GM **Opposition Queue** cards to render structured roll summaries.

## 2. Verification & Sync

- [x] 2.1 Add `opposition_queue_renders_structured_roll_summaries_in_character_and_gm_views` test.
- [x] 2.2 Sync delta spec to `openspec/specs/desktop-shell/spec.md` and pass tests, clippy, and strict OpenSpec validation.
