# Change: Adopt Avrae-style Dice Syntax (#29)

## Why

The dice roller previously supported only `NdS`, `+`/`-` integer modifiers, `khK`/`klK`, and `pool(<expr>; ...)` directives. Adopting Avrae (`d20`-style) notation gives players and GMs standard keep/drop, reroll, explode, clamp, arithmetic grouping, inline annotation, and comment capabilities while preserving existing system-pack `pool(...)` expressions.

## What Changes

- Replace the flat term parser in `crates/atelier-core/src/dice.rs` with a recursive-descent arithmetic AST supporting `(...)`, unary `+`/`-`, `*`, `/`, `//`, `%`, `+`, `-`, inline `[tag]` annotations, and trailing `# ...` comments.
- Extend `NdS` dice terms with left-to-right chained modifiers: `kN`/`khN`/`klN`/`dhN`/`dlN`, selector filters `k<sel>`/`p<sel>`, rerolls `ro<sel>`/`rr<sel>`, explosions `e[sel]`/`ra[sel]`, and face bounds `miN`/`maN` (with `<sel>` supporting `N`, `<N`, `>N`, `<=N`, `>=N`, `=N`).
- Keep `pool(<inner>; ...)` directives backward-compatible while evaluating `<inner>` and `extra=<expr>` with the new parser.
- Add bounds validation for impossible keeps/drops, out-of-range `mi`/`ma`, infinite `rr`/`e` selectors, and zero divisors/modulo.

## Impact

- `crates/atelier-core/src/dice.rs`
- `openspec/specs/dice-roller/spec.md`
