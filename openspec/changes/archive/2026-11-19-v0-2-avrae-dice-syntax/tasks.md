## 1. Avrae Syntax Parser & Evaluator

- [x] 1.1 Replace flat term list in `crates/atelier-core/src/dice.rs` with recursive-descent `ExprNode` supporting `(...)`, unary `+`/`-`, `*`, `/`, `//`, `%`, `+`, `-`, `[tag]` annotations, and `#` comments.
- [x] 1.2 Implement left-to-right `NdS` modifier chains (`k`, `kh`, `kl`, `dh`, `dl`, `p`, `ro`, `rr`, `e`, `ra`, `mi`, `ma`) and `ValueSelector` predicates (`N`, `<N`, `>N`, `<=N`, `>=N`, `=N`) with bounds checks.
- [x] 1.3 Preserve `pool(<expr>; ...)` compatibility with upgraded inner and `extra=` expressions.

## 2. Verification & Sync

- [x] 2.1 Add unit tests covering all Avrae operators, math precedence, annotations, comments, `pool(...)` interop, and error cases.
- [x] 2.2 Sync delta spec to `openspec/specs/dice-roller/spec.md` and pass `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`.
