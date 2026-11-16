# Tasks

## 1. Saved Campaigns Store & Auto Path Generation (`atelier-core`)

- [x] 1.1 Add `serde_json.workspace = true` to `crates/atelier-core/Cargo.toml`, create `crates/atelier-core/src/campaigns.rs` (`SavedCampaign`, `SavedCampaignsStore` with `default_path`, `default_campaigns_dir`, `next_path_for_name`, `open`, `list`, `upsert`, `remove`), export `pub mod campaigns;` in `crates/atelier-core/src/lib.rs`, and verify `cargo test -p atelier-core` covers slug generation, collision suffixing, save/dedup/order, and non-destructive removal.

## 2. Launcher Saved Campaigns UI (`atelier-app`)

- [x] 2.1 Update `crates/atelier-app/src/main.rs` to integrate `SavedCampaignsStore`, make `Create` require only a campaign name by default (generating a unique path in `campaigns/` when custom path is omitted/empty, plus a collapsible custom path toggle), record created/opened campaigns automatically, and render `Saved Campaigns` cards with one-click `Open` and `Remove` controls, verifying controller unit tests cover creation without explicit path, card reopen, and bookmark removal without deleting the `.sqlite` file.

## 3. Integration Check

- [x] 3.1 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` and verify zero warnings or test failures.
