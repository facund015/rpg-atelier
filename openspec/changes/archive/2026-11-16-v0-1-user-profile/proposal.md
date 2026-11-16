# Proposal

## Why

Players currently re-enter an ad-hoc nickname on every launch (defaulting to `"Player"`) and connect with an ephemeral peer endpoint key, so Game Masters cannot reliably recognize returning players across sessions. Adding local switchable user profiles lets players maintain persistent identities with a display name, accent color, and cryptographic peer key that automatically apply whenever they join or rejoin lobbies.

## What Changes

- Add a user-local `UserProfilesStore` (`user_profiles.json`) supporting multiple profiles (`id`, `display_name`, `accent_color`, persistent `[u8; 32]` P2P `secret_key`, timestamps) and an `active_profile_id` selection.
- Extend `atelier-net` lobby join and handshake (`WireMessage::Hello`, `PeerInfo`) to bind the client's P2P endpoint to the active profile's persistent secret key and share their display name and accent color with the lobby.
- Add a compact `Active Profile` bar on the Launcher with one-click profile switching and a quick Create/Edit/Remove profile modal, replacing the manual per-join `Nickname` field.
- Use the active profile automatically when joining via `Join Lobby` or one-click `Saved Lobbies` bookmarks, and render peer accent colors in the active session HUD and `Lobby Peers` list.

## Capabilities

### New Capabilities
- `user-profiles`: Local persistence and management of multiple switchable user profiles with display names, accent colors, and persistent cryptographic P2P player identity keys.

### Modified Capabilities
- `p2p-lobby`: Bind client endpoints with the active profile's persistent identity key and transmit display name and accent color during the lobby handshake and peer presence updates.
- `desktop-shell`: Replace per-join manual nickname input with a compact Launcher Active Profile bar and Create/Switch/Edit modal used automatically for manual and saved-lobby joins and shown in session peer UI.

## Impact

- `crates/atelier-core`: New `profiles` module (`UserProfile`, `UserProfilesStore`, `ProfileError`).
- `crates/atelier-net`: Updated `WireMessage::Hello`, `PeerInfo`, and `NetBridge::join_lobby` / `run_client` to accept profile identity key and accent color.
- `crates/atelier-app`: Active profile state, Launcher Active Profile bar and modal, updated `Join P2P Session` / `Saved Lobbies` flow, and colored peer badges in session HUD/drawer.
