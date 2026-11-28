## Tasks
- [x] 1. Sync `main`, create branch `feat/inventory-currency-and-notifications`, and scaffold OpenSpec change `v0-4-inventory-currency-and-notifications`
- [x] 2. Implement `crates/atelier-core/src/inventory.rs`, wire `compendium.rs` (`apply_entry_to_sheet`), and wire `combat.rs` (`extract_defense_profile` equipped/attuned gating) with unit tests
- [x] 3. Add `ClientRequest::TransferInventory`, `ServerBroadcast::Notification` (targeted peer delivery), `NetEvent::RemoteTransferInventory`, and P2P test in `crates/atelier-net`
- [x] 4. Implement HUD toast overlay, GM/player inventory & currency notifications, `Inventory & Currency` sheet UI, GM coin grants, actor-to-actor transfers, and headless lifecycle test in `crates/atelier-app/src/main.rs`
- [x] 5. Verify `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `git diff --check`
