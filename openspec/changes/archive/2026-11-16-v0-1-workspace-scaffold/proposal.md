# Proposal

## Why

The project currently has only design documentation and no Rust codebase, build automation, or runnable desktop shell. Scaffolding the Cargo workspace together with local SQLite campaign storage, a system-agnostic dice roller, and a native GPU desktop shell establishes the minimal runnable foundation for the Map-first v0.1 release (`DEC-006`).

## What Changes

- Initialize the root Rust Cargo workspace (`atelier-core`, `atelier-net`, `atelier-app`) dual-licensed under `MIT OR Apache-2.0` (`DEC-011`).
- Implement local SQLite campaign storage (`rusqlite`) in `atelier-core` for creating and opening campaigns and storing initial scene, token, and log schemas (`DEC-006`, `REQ-005`).
- Implement a system-agnostic dice expression parser and evaluator in `atelier-core` supporting standard modifiers (`2d20kh1+5`) and multi-die pools (`d8+d10+d6` for Cortex) (`DEC-006`, `DEC-008`).
- Create the `atelier-net` crate shell reserving the P2P networking boundary (`iroh` + `iroh-blobs` added in the next networking change).
- Build a minimal native GPU desktop shell (`eframe` + `wgpu`) in `atelier-app` that creates or opens a local campaign and evaluates dice rolls interactively (`DEC-003`).
- Add a GitHub Actions CI workflow verifying `cargo test` and `cargo build` across macOS ARM, Windows 11, and Linux (`DEC-001`).

## Capabilities

### New Capabilities
- `campaign-storage`: Local SQLite campaign file creation, opening, schema migrations, and basic scene/token/log persistence on the host machine.
- `dice-roller`: System-agnostic dice expression parsing and evaluation supporting arithmetic modifiers, keep-highest/lowest, and heterogeneous dice pools.
- `desktop-shell`: Native OS GPU desktop application window (`eframe` + `wgpu`) providing campaign creation/loading and an interactive dice-log panel.

### Modified Capabilities

## Impact

- Adds root `Cargo.toml`, `LICENSE-MIT`, `LICENSE-APACHE`, `.github/workflows/ci.yml`, and crates under `crates/atelier-core/`, `crates/atelier-net/`, and `crates/atelier-app/`.
- Introduces core dependencies: `eframe` (with `wgpu` backend), `rusqlite` (bundled SQLite for clean Windows/macOS/Linux builds), `serde`, `thiserror`, and `rand`.
