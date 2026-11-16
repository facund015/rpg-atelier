# Tasks

## 1. Profile Persistence (`atelier-core`)

- [x] 1.1 Create `crates/atelier-core/src/profiles.rs` and export `pub mod profiles;` in `crates/atelier-core/src/lib.rs`, implementing `UserProfile`, `ProfileError`, and `UserProfilesStore` (`default_path`, `open`, `active`, `list`, `create`, `update`, `set_active`, `remove`, auto-bootstrapping a default profile on empty/missing file, rejecting blank display names, and preserving existing secret keys on edit); verify with `cargo test -p atelier-core --offline` covering CRUD, validation, active fallback on deletion, and restart persistence.

## 2. Persistent Peer Identity & Handshake (`atelier-net`)

- [x] 2.1 Extend `WireMessage::Hello` and `PeerInfo` in `crates/atelier-net/src/protocol.rs` with `#[serde(default)] pub accent_color: String`, and update `AtelierProtocol::accept`, `NetBridge::join_lobby`, and `run_client_with_preset` in `crates/atelier-net/src/session.rs` to bind client endpoints with `SecretKey::from_bytes(&secret_key)` and echo profile accent color in `PeerInfo`; verify with `cargo test -p atelier-net --offline` proving backwards-tolerant protocol decoding, stable peer `EndpointId` across reconnects with the same profile key, and distinct `EndpointId` when switching keys.

## 3. Launcher Active Profile Bar, Modal & Session UI (`atelier-app`)

- [x] 3.1 Integrate `UserProfilesStore` into `AtelierApp` (`crates/atelier-app/src/main.rs`) with `cfg!(test)` temp-path isolation, add the Launcher `Active Profile` bar (color badge, display name, switcher dropdown, `Manage...` modal for creating/editing/activating/removing profiles), remove manual per-join `Nickname` entry from `Join P2P Session`, route manual `Join Lobby` and one-click `Saved Lobbies` `Join` through the active profile, and display peer accent colors in the connected HUD pill and `Lobby Peers` drawer; verify with `cargo test -p atelier-app --offline` covering profile creation/switching/removal flows and join wiring.

## 4. Workspace Verification

- [x] 4.1 Run `cargo test --workspace --offline` and `cargo clippy --workspace --all-targets --offline -- -D warnings` plus `npx --offline @fission-ai/openspec validate --strict "v0-1-user-profile"` and confirm zero failures or warnings.

## Workflow follow-up

- Review generated artifacts, implement with `/openspec-apply-change v0-1-user-profile`, sync specs, archive, commit, push, and open a PR onto `main`.
