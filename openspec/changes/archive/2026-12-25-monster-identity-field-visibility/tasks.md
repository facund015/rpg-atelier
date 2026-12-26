# Tasks

## 1. Monster Identity Field Filtering

- [x] 1.1 Add `visible_dnd5e_identity_pairs` in `crates/atelier-app/src/main.rs` and update `render_dnd5e_identity_and_notes` to omit blank `class_name`, `background`, and 2024 `origin_feat` fields on `"dnd5e"` monster cards while splitting wide drawers dynamically using `div_ceil(2)` (or single full-width column when `<= 1` field remains).
- [x] 1.2 Add headless UI tests in `crates/atelier-app/src/main.rs` verifying 2014 and 2024 monster cards hide blank player-only fields, display populated `class_name`/`background`/`origin_feat` values, and leave PC sheets showing all four identity fields in Campaign and Vault views; verify with `cargo test -p atelier-app`.

## 2. Integration Verification

- [x] 2.1 Run `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, `cargo build --workspace`, and `openspec validate --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Archive the change with `openspec-archive-change` and sync main specs after implementation passes.
- Commit, push, and open a PR onto `main` closing GitHub issue #96.
