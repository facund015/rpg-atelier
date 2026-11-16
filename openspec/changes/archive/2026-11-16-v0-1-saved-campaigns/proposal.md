# Proposal

## Why

Creating or reopening a local campaign currently forces the Game Master to type a SQLite filename every time, making multi-campaign management cumbersome. Auto-generating campaign storage paths and persisting created/opened campaigns as clickable Launcher cards lets GMs jump back into any campaign in one click, matching the ergonomics of `Saved Lobbies`.

## What Changes

- Add a cloudless local campaign index (`SavedCampaignsStore`, `SavedCampaign`) in `atelier-core` stored as `saved_campaigns.json` alongside an auto-managed default `campaigns/` folder.
- Automatically generate unique `.sqlite` paths inside the local `campaigns/` directory from the campaign name when creating a campaign without manually specifying a path, while retaining an optional custom file path toggle for external databases.
- Automatically record created and opened campaigns (name, file path, last opened timestamp) in `SavedCampaignsStore`, deduplicated by path and sorted newest-first.
- Render a `Saved Campaigns` section in the Launcher (`atelier-app`) displaying saved campaign cards with one-click `Open` and non-destructive `Remove` actions (removing the Launcher card without deleting the `.sqlite` file on disk).

## Capabilities

### New Capabilities

### Modified Capabilities
- `campaign-storage`: Persist a local saved-campaigns bookmark index and provide managed campaign file path generation alongside explicit path creation/opening.
- `desktop-shell`: Simplify campaign creation to require only a campaign name by default (with an optional custom path toggle) and display `Saved Campaigns` Launcher cards for one-click opening and bookmark removal.

## Impact

- `crates/atelier-core/Cargo.toml`, `crates/atelier-core/src/lib.rs`, `crates/atelier-core/src/campaigns.rs`: Add `serde_json` dependency (already in workspace) and implement `SavedCampaignsStore`.
- `crates/atelier-app/src/main.rs`: Integrate `SavedCampaignsStore`, automatic path generation on campaign creation, collapsible custom-path controls, and `Saved Campaigns` Launcher UI cards.
- Zero changes to SQLite schema (`SCHEMA_VERSION = 3`), `atelier-net` P2P protocol, or `SavedLobbiesStore`.
