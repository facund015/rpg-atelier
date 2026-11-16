# Tasks

## 1. Workspace & Licensing Scaffold

- [x] 1.1 Create root `Cargo.toml` workspace (`atelier-core`, `atelier-net`, `atelier-app`), `LICENSE-MIT`, and `LICENSE-APACHE`, and verify `cargo metadata --no-deps` succeeds.
- [x] 1.2 Create minimal `crates/atelier-net` crate boundary with placeholder library target and verify `cargo check -p atelier-net` succeeds.

## 2. Local Campaign Storage (`atelier-core`)

- [x] 2.1 Implement SQLite campaign initialization, open/validation, and `campaigns`/`scenes`/`tokens`/`log_entries` schema in `atelier-core` using `rusqlite` (`bundled`), and verify unit tests cover valid creation, blank-name rejection, reopen persistence, and corrupt-file error handling.

## 3. System-Agnostic Dice Roller (`atelier-core`)

- [x] 3.1 Implement dice expression parser and seeded/random evaluator (`NdS`, `+/-` modifiers, `khK`/`klK`, multi-die pools such as `d8+d10+d6`) in `atelier-core`, and verify unit tests cover standard rolls, advantage/disadvantage, Cortex-style pools, and malformed expression errors.

## 4. Native Desktop Shell (`atelier-app`) & CI

- [x] 4.1 Implement `eframe` + `wgpu` desktop window in `crates/atelier-app` supporting campaign create/open and interactive dice rolls persisted to the campaign log, and verify `cargo build -p atelier-app` succeeds cleanly on Windows 11 and manual window launch works.
- [x] 4.2 Add `.github/workflows/ci.yml` running `cargo test --workspace` and `cargo build --workspace` across `ubuntu-latest`, `windows-latest`, and `macos-latest`, and verify YAML syntax is valid.

## 5. Integration Check

- [x] 5.1 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets` and verify zero errors or test failures across all workspace crates.
