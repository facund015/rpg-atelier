# Tasks

## 1. Role-Separated Launcher (`atelier-app`)

- [x] 1.1 Add `LauncherRole` (`Gm`, `Player`) and `launcher_role: Option<LauncherRole>` defaulting to `None` in `crates/atelier-app/src/main.rs`, render a two-card startup role chooser (`Game Master` and `Player / Co-GM` with future Co-GM text), scope GM view to `Campaign Workspace` + `Saved Campaigns` and Player/Co-GM view to `Active Profile` + `Join P2P Session` + `Saved Lobbies`, and add a `Change Role` back action disabled while joining a lobby; verify with `cargo test -p atelier-app --offline` covering startup role selection, role-scoped rendering, `Change Role` reset, and modal closing on role switch.

## 2. Workspace Verification

- [x] 2.1 Run `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict "v0-1-role-launcher"` and confirm zero failures or warnings.

## Workflow follow-up

- Review generated artifacts, apply with `/openspec-apply-change v0-1-role-launcher`, sync `desktop-shell` spec, archive, commit, push, and open a PR onto `main`.
