# External Compendium Pack Contract (`rpg-atelier-source`)

External system compendium packs live outside `rpg-atelier` (for example in the companion private repository `rpg-atelier-source`) so core application source remains free of third-party system content and rules text.

## Directory Layout

The local loader in `atelier-core` discovers either a single pack directory containing `pack.json`, a parent directory tree (up to 4 levels deep) containing multiple `pack.json` folders or `.zip` archives, or a `.zip` archive directly.

Expected multi-pack layout for `rpg-atelier-source` (starting with `dnd5e` `2014` core book categories):

```text
rpg-atelier-source/
  packs/
    <system_id>/
      <edition>/
        <pack-folder>/
          pack.json
          classes.json
          subclasses.json
          species.json
          backgrounds.json
          feats.json
          items.json
          spells.json
          actions.json
          monsters.json
          traits.json
          tables.json
```

For `dnd5e` (`2014`), packs split cleanly by source tag:

```text
rpg-atelier-source/packs/dnd5e/2014/
  core-phb/   # pack.json (source: "core-phb") + player handbook category files
  core-mm/    # pack.json (source: "core-mm")  + monster stat block category files
  core-dmg/   # pack.json (source: "core-dmg") + magic items, traits, and GM table files
```

Each pack need only declare the categories it provides.

## Manifest (`pack.json`)

Validated against `#/$defs/PackManifest` in [`compendium-pack.schema.json`](./compendium-pack.schema.json):

```json
{
  "schema_version": 2,
  "id": "example-system-2014-core",
  "name": "Example Core Pack",
  "system_id": "dnd5e",
  "version": "2.0.0",
  "edition": "2014",
  "source": "core-phb",
  "description": "External compendium pack example.",
  "categories": {
    "classes": "classes.json",
    "items": "items.json"
  }
}
```

Rules enforced by `atelier-core`:

- `schema_version` must be `2` (`schema_version: 1` manifests and deprecated v1 keys are rejected on import).
- `id` must match `^[a-z0-9][a-z0-9_-]*$` and be unique across installed packs.
- `categories` must map non-empty category keys to safe relative `.json` paths within the pack root (no `..` or absolute paths).
- Canonical v2 payload keys: `spell_level` (replaces `level` on spells), `activation` (replaces `casting_time`), `range` (replaces `reach_or_range`), `uses_max` (replaces `uses` and `charges`), `recharge`, `upcast_scaling`, `upcast_note` (replaces `higher_levels`), canonical `attack_type` (`"melee_spell"` / `"ranged_spell"` on spells), canonical `save_ability` (`"str"`..`"cha"`), and symbolic formula tokens (`str_mod`, `dex_mod`, `finesse_mod`, `spell_mod`, `prof_bonus`).

## Category Entry Files

Each referenced category `.json` file contains a JSON array matching `#/$defs/CategoryFile`:

```json
[
  {
    "id": "example_class_guardian",
    "name": "Example Guardian",
    "category": "classes",
    "tags": ["synthetic", "tier1"],
    "summary": "Short description displayed in the Compendium Browser.",
    "data": {
      "hit_die": 10
    },
    "sheet_patch": {
      "class_name": "Example Guardian"
    }
  }
]
```

Notes:

- `id` must be non-blank and unique across the entire pack.
- `category` is optional in individual entries and defaults to the category key under which the file is listed in `pack.json`.
- `sheet_patch` (optional) merges arrays and writes scalar fields into character sheets when using **Add to Character**. When omitted, `atelier-core` routes structured spells, weapons, charged/effect items, feats, traits, actions, classes, species, and backgrounds directly into canonical sheet fields without writing `inventory_notes`, `spell_notes`, or `feats_notes`, and always records `_compendium_refs` provenance.

## Validating External Packs

Run the offline Rust pack validator included in `atelier-core` against any local folder or `.zip` archive:

```bash
cargo run -p atelier-core --example validate_pack -- /path/to/rpg-atelier-source/packs
```
