## Why

Players and Game Masters currently track spells, weapon attacks, special features, resistances/vulnerabilities/immunities, and saving-throw contests manually outside the action bar, and remote players cannot select specific campaign targets (GM, other PCs, NPCs, or Monsters) when pushing a Contest. Phase 3 turns pulled compendium items/spells/features and creature statblock actions into directly executable sheet actions with target selection, automated damage/healing math, save contest resolution, and full multi-entity Contest routing (#69).

## What Changes

- Add `crates/atelier-core/src/combat.rs` with structured `SheetAction`, `DamagePartSpec`, `DamagePacket`, `PendingSaveEffect`, `DefenseProfile`, resistance/vulnerability/immunity + save-half + temp HP damage resolution, healing math, critical damage dice doubling, action use tracking, and dynamic modifier resolution.
- Extend `apply_entry_to_sheet` in `crates/atelier-core/src/compendium.rs` to populate `sheet_spells`, `sheet_attacks`, `sheet_features`, and damage defense arrays alongside provenance.
- Extend `CampaignSnapshot` with privacy-scoped `PublicTarget` summaries (`compute_public_targets` includes player-accessible PCs and visible-token actors on the active scene, excluding hidden/unrevealed GM actors) and extend `OppositionChallenge` with `target_is_gm` and `pending_save`.
- Add `ClientRequest::ExecuteActorAction` and `ServerBroadcast::PublicTargetsUpdated` in `atelier-net` with server-side ownership checks and `target_is_gm` challenge filtering.
- Add `Actions, Spells & Features` (targeting, attack/cast/heal/use execution, custom action builder, uses tracking, and defense editors), one-click saving-throw contest resolution, and Issue #69 player Contest targeting + GM NPC/Monster responder controls in `atelier-app`.

## Impact

- Modified: `crates/atelier-core/src/lib.rs`, `crates/atelier-core/src/campaign.rs`, `crates/atelier-core/src/compendium.rs`, `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`, `crates/atelier-app/src/main.rs`.
- Added: `crates/atelier-core/src/combat.rs`.
- No SQLite schema migration or cloud dependency required (actions and defenses live inside `ActorRecord.sheet_json` and transient runtime snapshots).
