# Design

## Context

`atelier-core::system_pack` currently loads declarative JSON + Rhai manifests for `"dnd5e"` (`DEC-008`), synced across P2P via `CampaignMetadata.system_id`. However, three d20-era assumptions remain:
1. `RollMode` (`Normal / Advantage / Disadvantage`) is hardcoded in Rust (`system_pack.rs` and `main.rs`).
2. `CampaignStore::create` silently defaults to `DEFAULT_SYSTEM_ID` (`"dnd5e"`), initializes a hardcoded `5.0 ft` square scene, only stores `actors.sheet_json` without system-formatted SQL tables, and offers no GM system selector in the Launcher.
3. `atelier-core::dice` evaluates heterogeneous sums (`d8+d10+d6`) by summing every die, lacking pool-wide keep-highest selection, excluded-face handling (hitches on `1`), and unkept effect-die calculation.

## Goals / Non-Goals

**Goals:**
- Validate `DEC-008` non-d20 generality by bundling `"cortex"` without hardcoding system rules in Rust structs (`dice.rs`, `system_pack.rs`, `campaign.rs`, `main.rs`) or storing rules text in repository docs.
- Require explicit GM system pack selection on campaign creation and format the `.sqlite` database (Schema v5) strictly from the chosen `SystemPack` manifest (`system_config`, `scene_defaults`, and typed `<system_id>_sheets` table).
- Keep P2P wire protocol (`protocol.rs`, `session.rs`) untouched by retaining `actors.sheet_json` alongside the SQL `<system_id>_sheets` table and encoding pool directives in the roll expression string emitted by `build_roll`.
- Preserve full backward compatibility for existing `"dnd5e"` campaigns (v1–v4 -> v5 migration) and manual dice expressions (`2d6+3`, `2d20kh1+5`, `d8+d10+d6`).

**Non-Goals:**
- External zip/folder pack loading from disk or user pack editor (deferred beyond built-in validation packs).
- Interactive post-roll pool-die swapping dialogs; roll modes and die-step selectors cover basic pool rolling cleanly for v0.2.
- Third system pack (`"pathfinder"`, third step in `DEC-008`).

## Decisions

### 1. System-Agnostic Pool Expression Syntax in `atelier-core::dice`
- **Choice**: Extend `dice::parse_expression` and `evaluate_with_rng` with an explicit pool wrapper:
  `pool(<inner_expr>; keep=<K>; exclude=<V>; effect)`
  where `;keep=<K>`, `;exclude=<V>`, and `;effect` are optional, order-independent directives over `<inner_expr>` (any valid standard expression such as `d8+d10+d6`).
- **Behavior**:
  - Rolls every die in `<inner_expr>`.
  - Marks dice rolling `exclude=<V>` (for Cortex, `exclude=1`) as excluded; excluded dice cannot be kept for `total` and cannot be selected as the effect die.
  - When `keep=<K>` is set, selects up to `K` highest-value non-excluded dice across the entire pool. When `effect` is also set, face-value ties break by **smallest `sides` first** so larger dice remain unkept and maximize the effect die without sacrificing total.
  - When `effect` is set, computes `effect_sides` as the maximum `sides` among remaining unkept non-excluded dice, falling back to `4` (`d4`) when no non-excluded unkept dice remain.
  - Formats `RollOutcome::summary()` cleanly with `[...]` dice breakdown, `= <total>`, optional `| Effect d<N>`, and `| Excluded(<V>): <count>` (keeping plain expressions unchanged).
- **Alternative Considered**: Adding a second Rhai callback on the host (`RemoteRollActorCheck`) to re-interpret dice results. Rejected because `ClientRequest::RollActorCheck` only sends `(actor_id, action_label, expression)`, and supporting `pool(...)` directly in `dice.rs` requires zero network schema churn and works identically from the manual Dice input bar.

### 2. Manifest Schema Extensions (`PackManifest` / `FieldKind`)
- **Choice**:
  - Add `scene_defaults: SceneDefaults` (`grid_kind`, `grid_size`, `unit_per_cell`, `unit_label`) on `PackManifest` (`"dnd5e"`: `square`, `64.0`, `5.0`, `"ft"`; `"cortex"`: `none`, `64.0`, `1.0`, `"zone"`).
  - Add `FieldKind::Die { options: Vec<u32>, default: u32 }`: renders as a compact die-step `ComboBox` (`"None"` when `0`, `"d4"`..`"d12"` otherwise) and passes its integer side count into Rhai.
  - Add `FieldKind::DerivedText`: renders derived string outputs returned by `compute_derived(sheet)`.
  - Add optional `pool_toggle_id: Option<String>` on `PackField`: stores a boolean (`sheet[toggle_id]`) rendered on the **same horizontal row** as the field control (`[x] Agility [d8 v]`) without doubling row count.
  - Add `roll_modes: Vec<RollModeDef>` (`{ id, label }`) on `PackManifest`: `main.rs` renders the roll-mode toggle row dynamically from `pack.manifest.roll_modes` (hidden if empty) and tracks `actor_roll_mode_id: String` rather than Rust enum `RollMode`.
- **Alternative Considered**: Hardcoding a custom Cortex Pool Builder widget inside `main.rs`. Rejected directly by `DEC-008` architectural rule ("never hardcode system rules in core Rust").

### 3. System-Formatted SQLite Storage (Schema v5) & Required `system_id`
- **Choice**:
  - Require explicit valid `system_id` in `CampaignStore::create(path, name, system_id)` (resolved via `builtin_pack(system_id)`). Blank or unknown system IDs fail cleanly (`StorageError::InvalidSystem` / `PackError::UnknownSystem`) before touching disk or committing campaign rows.
  - Format the SQLite database (bump `SCHEMA_VERSION` from `4` to `5`) using the chosen `SystemPack` manifest:
    1. Create `system_config (id INTEGER PRIMARY KEY CHECK (id = 1), system_id TEXT NOT NULL, pack_name TEXT NOT NULL, pack_version TEXT NOT NULL, manifest_json TEXT NOT NULL, script_src TEXT NOT NULL)` populated from the active pack.
    2. Seed the default `scenes` row from `pack.manifest.scene_defaults`.
    3. Sanitize `pack.manifest.id` and every field/toggle ID (`[a-z][a-z0-9_]*`, failing safely if invalid) and dynamically generate `"<system_id>_sheets"` (`actor_id INTEGER PRIMARY KEY REFERENCES actors(id) ON DELETE CASCADE`, plus typed `INTEGER` columns for `Int`/`Bool`/`Die`/`pool_toggle_id` and `TEXT` columns for `Text` fields, ignoring derived display fields).
    4. Sync `"<system_id>_sheets"` on `create_actor`, `update_actor`, and `delete_actor` alongside `actors.sheet_json` so relational SQL queries see clean system-typed columns while P2P snapshots remain backward compatible.
  - On `CampaignStore::open`, migrate v1–v4 DBs -> v5 by reading `campaigns.system_id` (which is `'dnd5e'` on legacy DBs), populating `system_config`, creating `"<system_id>_sheets"`, and backfilling existing `actors` rows.
  - In `main.rs`, initialize `campaign_system_id: Option<String> = None` and render a required `"System"` `ComboBox` (`"Choose a system..."`) above/beside `Create Campaign`, keeping `Create Campaign` disabled until a system is chosen.
- **Alternative Considered**: Eliminating `actors.sheet_json` entirely in favor of reading exclusively from dynamic `<system_id>_sheets` columns. Rejected because P2P `CampaignSnapshot` and `atelier-net` expect `ActorRecord { sheet_json }`; keeping both in sync gives native SQLite formatting with zero wire breakage.

### 4. Built-in `"cortex"` Pack Structure
- **Choice**: Bundle `crates/atelier-core/src/packs/cortex.{json,rhai}` as a purely structural manifest/script example with die-step sections, pool toggles, roll modes (`keep2`, `keep3`), and roll actions (`roll_pool`, `roll_difficulty_2d8`, `roll_crisis_3d6`).

## Risks / Trade-offs

- **Dynamic DDL identifiers from pack manifests** → Strict ASCII `[a-z][a-z0-9_]*` allowlist validation + explicit `ALTER` / table check guarantees safe SQL without injection even if custom packs are loaded later.
- **Signature change on `CampaignStore::create`** → Update all workspace callers (`crates/atelier-app/src/main.rs` and `campaign.rs` tests) in the same change so there is zero silent fallback path.
- **Automated keep-highest tie-breaking** → Breaking equal face ties by smaller die size leaves larger unkept dice intact while logging every rolled, kept, and excluded die clearly.
