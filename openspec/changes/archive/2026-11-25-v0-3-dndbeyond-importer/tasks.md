# Tasks

## 1. D&D Beyond v5 JSON Parser & Modifier Reducer

- [x] 1.1 Implement URL/ID normalization in `crates/atelier-core/src/importers/dndbeyond.rs` accepting numeric IDs, standard sheet URLs, and `character-service/v5` URLs and emitting only the fixed `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true` target; verify valid and invalid/non-D&D-Beyond inputs with unit tests.
- [x] 1.2 Implement `parse_dndbeyond_json(&[u8])` supporting wrapped (`{ "data": ... }`) and unwrapped payloads, `2014` vs. `2024` edition detection, base + bonus + override ability score reduction, level/HP/AC/save/skill proficiency mapping into a `"dnd5e"` `LocalCharacter`, and structured non-fatal warning collection; verify with synthetic `2014` and `2024` JSON fixtures via `cargo test -p atelier-core importers::dndbeyond`.

## 2. Non-Blocking Public URL Fetch & Local JSON Import UI

- [x] 2.1 Add an async HTTP client helper (fixed host, 15s timeout, no cookie/session handling, cancellation + stale-generation guard) for fetching public D&D Beyond JSON off the UI thread; verify cancellation, HTTP 401/403 private-character error messaging, and invalid-JSON handling via unit tests.
- [x] 2.2 Add the `Import from D&D Beyond` modal inside the `Local Characters` workspace in `crates/atelier-app/src/main.rs` supporting Public URL/ID fetch with `Cancel`, local `.json` file picker, and an editable post-import review screen (name, edition override, core stat preview, warnings list, `Save to Vault`); verify end-to-end modal state transitions and vault persistence with `cargo test -p atelier-app`.

## 3. Workspace Verification

- [x] 3.1 Confirm zero copyrighted game text or external session-cookie code exists in the repository, and run `cargo clippy --workspace --all-targets -- -D warnings` plus workspace unit tests.
