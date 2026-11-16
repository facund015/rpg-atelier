# Design

## Context

`atelier-core` already persists user-local JSON indexes (`SavedCampaignsStore` under `default_data_dir()`) and generates 32-byte cryptographic keys with `rand`. `atelier-net` accepts client connections via `WireMessage::Hello` and publishes `PeerInfo` lists, while `run_client_with_preset` currently binds an ephemeral `iroh::Endpoint` with no persistent key and sends a raw `nickname` string typed into `AtelierApp::nickname_input` on every launch.

## Goals / Non-Goals

**Goals:**
- Provide multi-profile local persistence (`UserProfilesStore` in `atelier-core`) with deterministic, crash-safe JSON storage next to `saved_campaigns.json`.
- Bind outgoing P2P client endpoints to the active profile's persistent `[u8; 32]` secret key so hosts observe a consistent `PeerInfo.id` per profile across reconnects.
- Keep Launcher UX clean and compact with a top Active Profile bar + modal and zero extra per-join nickname boilerplate.

**Non-Goals:**
- Global account servers, passwords, encrypted keychains, or cloud sync (forbidden by cloudless architecture).
- Replacing campaign-scoped GM `host_secret_key` (campaigns retain independent persistent Lobby IDs).
- Full TTRPG character sheet linkage (`DEC-008` / `DEC-009` character ownership will later bind cleanly to `PeerInfo.id` / profile identity).

## Decisions

1. **Profile storage module in `atelier-core::profiles`**
   - *Choice*: Store `{ active_profile_id: String, profiles: Vec<UserProfile> }` in `<data_dir>/user_profiles.json` via `UserProfilesStore`, where each `UserProfile` holds `id`, `display_name`, `accent_color` (default palette hex matching existing token swatches plus custom swatch choices), `secret_key: [u8; 32]`, `created_at`, and `updated_at`.
   - *Rationale*: `atelier-core` already owns `SavedCampaignsStore::default_data_dir()` and `rand`, and both `atelier-net` and `atelier-app` depend on `atelier-core`. No new crate dependencies are required.
   - *Alternative considered*: Putting profiles inside `atelier-net::lobbies` — rejected because profiles are user identity shared across storage/UI and belong in `atelier-core` like `campaigns.rs`.

2. **First-launch bootstrapping & invariant maintenance**
   - *Choice*: On opening a missing or empty `user_profiles.json`, `UserProfilesStore` guarantees at least one default profile exists (name `"Player"`, sapphire `"#3b82f6"`, freshly generated `secret_key`) and selects it as `active_profile_id`. Deleting the active profile falls back to the next profile, or creates a fresh default if deleting the last one.
   - *Rationale*: Both manual `Join Lobby` and one-click `Saved Lobbies` `Join` always have a valid active profile without forcing a blocking onboarding wizard.

3. **Backwards-tolerant P2P protocol extension**
   - *Choice*: Extend `WireMessage::Hello` and `PeerInfo` with `#[serde(default)] pub accent_color: String` (defaulting to `""` -> UI falls back to sapphire `"#3b82f6"` if empty), and pass `(nickname, accent_color, secret_key)` into `NetBridge::join_lobby` / `run_client_with_preset`. Bind the client `Endpoint::builder(...).secret_key(SecretKey::from_bytes(&secret_key))`.
   - *Rationale*: Reuses the exact `SecretKey::from_bytes(&[u8; 32])` pattern already proven for GM `host_secret_key`, and keeps JSON serde backwards-tolerant for older frames.

4. **Compact Launcher UI (`Active Profile` bar + modal)**
   - *Choice*: Place a compact `Active Profile` subcard/bar above the two-column Launcher grid showing the active profile's colored badge, display name, a quick profile switcher dropdown (`ComboBox`), and `Manage` / `New` buttons opening an `egui::Window` modal to Create, Edit (name + preset color swatches), Set Active, inspect/copy each profile's full P2P ID via a persistent selectable hover popup (`Copy ID`), or Remove profiles. Keep raw P2P IDs off the main Launcher and modal row summaries. Remove the redundant `Nickname` text box from `Join P2P Session` and pass the active profile automatically for both manual `Join Lobby` and `Saved Lobbies` `Join`.
   - *Rationale*: Matches `DEC-012` Modern Dark Atelier density and keeps long P2P identifiers behind an on-demand hover popup matching Lobby IDs.

## Risks / Trade-offs

- **Local profile file stores raw `[u8; 32]` P2P secret key in JSON** → Matches how campaign SQLite stores `host_secret_key` today; acceptable for v0.1 cloudless desktop storage with zero account credentials. Documented as client device-local identity.
- **Test isolation in `atelier-app`** → Follow the exact `cfg!(test)` temp-path pattern used for `saved_campaigns_path` so headless `AtelierApp::default()` unit tests never mutate the developer's local `user_profiles.json`.
