# Proposal

## Why

Playing with D&D Beyond characters in RPG Atelier currently requires public sheets or manual `.json` exports in a browser tab, because existing specifications forbid both user sign-in credentials and any WebView runtime. To support a zero-tab, zero-extension experience without sacrificing native GPU rendering or permissive licensing, the project policy and living specifications must reflect the scoped exceptions recorded in `DEC-014` after the macOS ARM Phase 0 verification spike.

## What Changes

- Record the policy amendment aligning `desktop-shell` and `dndbeyond-importer` living specifications with `DEC-014`:
  - Keep the main desktop application (`Launcher`, battlemap canvas, HUD, drawers, and character sheets) strictly native GPU-accelerated with no embedded WebView, while permitting an optional, short-lived, feature-gated native OS WebView subprocess strictly for third-party sign-in.
  - Keep zero-auth public URL/ID and local `.json` import unchanged, while permitting opt-in, user-initiated D&D Beyond sign-in (or explicit user-provided session cookie fallback) stored exclusively in the OS keychain and exchanged in memory for short-term bearer JWTs.
  - Explicitly prohibit scraping cookies from external browser profiles and storing credentials in profiles, vault JSON, campaign SQLite, logs, CLI arguments, stdout, or P2P frames.
- **Out of scope**: Rust implementation code, `Cargo.toml` dependency additions, and feature work for Phases 1 through 5 (each phase receives its own OpenSpec change).

## Capabilities

### New Capabilities
*(None — this change amends policy requirements on two existing capabilities.)*

### Modified Capabilities
- `desktop-shell`: Allow an optional, short-lived, feature-gated native OS WebView subprocess launched strictly for third-party sign-in before `eframe::run_native`, while keeping the main VTT window native GPU-accelerated with zero embedded WebView.
- `dndbeyond-importer`: Preserve zero-auth public character fetching while permitting opt-in, user-initiated local D&D Beyond sign-in (via temporary native WebView or explicit user-provided session cookie fallback) with OS keychain storage and in-memory short-term bearer token exchange.

## Impact

- Living specs updated when synced/archived: `openspec/specs/desktop-shell/spec.md` and `openspec/specs/dndbeyond-importer/spec.md`.
- Related vault and repository policy files already amended on the same branch: `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md`, `DEC-003`, `DEC-013`, `REQ-004`, MOCs, `vault/00-Home.md`, `GEMINI.md`, and `openspec/config.yaml`.
- No Rust source files, `Cargo.toml`, or runtime behavior change until Phases 1–5 are implemented.
