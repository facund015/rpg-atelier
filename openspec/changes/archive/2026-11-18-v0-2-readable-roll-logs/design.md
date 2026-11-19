# Design: Human-Readable Roll Messages in Session Log

## Architecture

1. **Headline-First Plain-Text Summaries (`crates/atelier-core/src/dice.rs`)**
   - Keep `LogEntry` SQLite schema (`id, kind, actor, content, created_at`) and P2P wire format unchanged.
   - `RollOutcome::summary_with_target(&self, fallback_target: Option<i32>) -> String` formats:
     `<total_or_all_excluded> [(vs <target>: ...)] | [Effect ...] | [Dice|Kept: ...] | [Extra: ...] | [Mod: ...] | [Unkept: ...] | [Excluded(...): <count> [...]] | Expr: <expr>`
   - Remove `!..!` and `~..~` ASCII markers in favor of explicit `Kept:`, `Unkept:`, and `Excluded(...):` groups with `dS:V` notation.
   - `RollOutcome::summary(&self)` delegates to `self.summary_with_target(None)`.

2. **Structured Parsing & Legacy Fallback (`crates/atelier-core/src/dice.rs`)**
   - `parse_roll_log_content(content: &str) -> Option<ParsedRollSummary>` extracts optional `[Header]` prefixes, headline total, target verdict, effect dice, kept/unkept/excluded/extra die lists, modifier, excluded note, and raw expression, with fallback parsing for legacy `=> [...]` log entries.

3. **Session Log UI Hierarchy (`crates/atelier-app/src/main.rs`)**
   - `render_log_entry_contents(ui, entry, compact)` renders:
     1. Actor + local timestamp (with `[kind]` and full datetime on hover).
     2. Optional action/challenge header without raw square brackets.
     3. Primary result row: prominent total (or `All Excluded`), pass/fail/margin verdict badge, and `Effect` pill.
     4. Die breakdown: styled chips differentiating kept, extra, modifier, unkept (dimmed), and excluded (danger-tinted) dice. When `compact` (collapsed HUD bar) has more than 4 dice, renders a concise one-line breakdown so the collapsed bar stays compact and never overlaps top HUD pills.
     5. Secondary details (expanded mode): excluded count note and wrapped muted monospace raw expression.
