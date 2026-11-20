## Context

Issue #29 requests adopting Avrae (`d20`-style) dice notation across `crates/atelier-core/src/dice.rs` while keeping existing `pool(...)` system-pack templates working seamlessly.

## Goals / Non-Goals

- **Goals**:
  - Parse and evaluate chained `NdS` modifiers (`k`, `kh`, `kl`, `dh`, `dl`, `p`, `ro`, `rr`, `e`, `ra`, `mi`, `ma`) with value selectors (`N`, `<N`, `>N`, `<=N`, `>=N`, `=N`).
  - Support full arithmetic precedence (`()` > unary `+`/`-` > `*`/`/`/`//`/`%` > `+`/`-`) with zero-divisor bounds checks.
  - Strip trailing `# comment` text and skip inline `[tag]` annotations cleanly while keeping `raw` readable.
  - Keep `pool(<expr>; ...)` directives and legacy `pool(...)` unit tests working cleanly alongside the new syntax.
- **Non-Goals**:
  - Do not change the SQLite `log_entries` schema or P2P wire protocol.
  - Do not remove `pool(...)` directives used by system packs.

## Decisions

- **Recursive-Descent AST + Term-Eligible Mask for Pools**: Non-pool expressions evaluate directly over `ExprNode` and record additive constant offsets in `outcome.modifier`. Pool expressions collect term-level active dice indices after term modifiers (`ro`, `rr`, `dh`, `dl`, etc.) so `apply_pool_directives_filtered` excludes, keeps, and picks effect dice only over surviving active dice while keeping `apply_pool_directives` intact for synthetic unit tests.
- **Safety Caps**: `rr` caps at 100 rerolls per die and `e` caps at 100 explosions per term, in addition to parse-time rejection when a selector matches every face `1..=sides`.
