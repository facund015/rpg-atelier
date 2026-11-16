# Design

## Context

Currently, `crates/atelier-app/src/main.rs` pre-fills a static `campaign_path_input = "campaign.sqlite"` text field next to `Create` and `Open`. Creating multiple campaigns requires manually renaming the path to avoid overwriting `campaign.sqlite`, and reopening an older campaign requires remembering its file path. Meanwhile, `SavedLobbiesStore` (`crates/atelier-net/src/lobbies.rs`) already provides a clean JSON bookmark pattern for remote players. See `proposal.md` for motivation.

## Goals / Non-Goals

**Goals:**
- Provide `SavedCampaignsStore` and `SavedCampaign` in `crates/atelier-core/src/campaigns.rs` mirroring `SavedLobbiesStore` (`open`, `default_path`, `default_campaigns_dir`, `next_path_for_name`, `list`, `upsert`, `remove`).
- Auto-generate slugified `<campaigns_dir>/<slug>.sqlite` paths (suffixing `-2`, `-3`, ... if a file already exists on disk) so creating a campaign in the UI requires only typing a campaign name.
- Keep an optional collapsible `"Custom File Path"` toggle inside the Launcher's `Campaign Workspace` card so power users can still open or create `.sqlite` databases at arbitrary disk paths.
- Record created and opened campaigns automatically in `SavedCampaignsStore`, and render a `Saved Campaigns` card section in the Launcher with one-click `Open` and `Remove` controls (and a subtle missing-file warning if the `.sqlite` file was moved or deleted externally).

**Non-Goals:**
- Deleting `.sqlite` campaign files from disk via the `Remove` button (`Remove` unbookmarks the card only to prevent accidental data loss).
- OS native file-picker dialogs (`rfd` crate) — one-click cards plus the optional custom path input solve the workflow cleanly with zero new dependencies.
- Cloud sync or altering the campaign SQLite schema (`SCHEMA_VERSION = 3`).

## Decisions

1. **Place `SavedCampaignsStore` in `atelier-core` (`crates/atelier-core/src/campaigns.rs`)**:
   - Rationale: Keeps all campaign storage logic cleanly inside `atelier-core` alongside `CampaignStore`, mirroring `SavedLobbiesStore` in `atelier-net` and keeping `atelier-app` focused on UI/controller orchestration. Uses `serde_json` (already in workspace `Cargo.toml`).
   - Alternatives considered: Implementing JSON persistence directly in `atelier-app` (mixes storage concerns into the UI crate).
2. **Managed directory at `<data_dir>/rpg-atelier/campaigns/` + index at `<data_dir>/rpg-atelier/saved_campaigns.json`**:
   - Rationale: Uses `LOCALAPPDATA` (Windows), `XDG_DATA_HOME` / `~/.local/share` (Linux/macOS fallback), and `std::env::temp_dir()`, keeping campaign `.sqlite` files out of the working directory (`campaign.sqlite` clutter) while preserving custom explicit paths when provided.
   - Alternatives considered: Saving `.sqlite` files in the current working directory (fails or litters workspace/shortcuts).
3. **Deduplicate `SavedCampaign` entries by normalized path string (`path.to_string_lossy()`)**:
   - Rationale: Reopening the same `.sqlite` updates `name` and `last_opened_at` cleanly without duplicate cards; removing a card leaves the `.sqlite` file untouched on disk.
4. **Slugify campaign names to lowercase ASCII `[a-z0-9-]` with `"campaign"` fallback and collision counter**:
   - Rationale: Ensures safe filenames across macOS APFS, Windows NTFS, and Linux ext4 even for titles with punctuation or spaces (e.g., `"Curse of Strahd!"` -> `curse-of-strahd.sqlite`).

## Risks / Trade-offs

- **External file move/deletion leaves stale bookmark** -> Clicking `Open` surfaces the existing `"Open error: ..."` status message without crashing, and marking missing files cleanly (`!entry.path.is_file()`) lets the user `Remove` the stale card in one click.
- **Concurrent app tests writing to user-local `saved_campaigns.json`** -> Keep unit tests in `atelier-core` and `atelier-app` pointed at unique `std::env::temp_dir()` store/campaign paths so tests never pollute real user data.
