# Spec Delta

## ADDED Requirements

### Requirement: Standardize Compendium Browser v2 previews, edition-safe apply, and vault roll parity
The desktop shell SHALL render v2 compendium fields (falling back on pre-v2 saved snapshots), show feat `effects` alongside `description`, provide dedicated `"traits"` and `"actions"` previews, and format `damage_parts`/`upcast_scaling`. It SHALL group `spell_level: None` under `"Other Spells"`, keep 2014 sheets out of 2024 UI, render populated `subclass`, align editable-actor fallback, and apply roll mode in vault rolls.

#### Scenario: Previewing v2 entries and separating missing spell levels from cantrips
- **WHEN** a user previews a v2 feat with both `description` and `effects`, an `"actions"` or `"traits"` entry with `damage_parts`, or a spell carrying `upcast_scaling`, and views a sheet containing a spell whose `spell_level` is `None`
- **THEN** the preview displays both feat `description` and `effects`, renders formatted `damage_parts`/`upcast_scaling` and dedicated `"traits"`/`"actions"` sections, and the spellcasting card places the `None`-level spell under `"Other Spells"` rather than `"Cantrips"`

#### Scenario: Edition-safe species apply, writable-actor fallback, and vault roll mode parity
- **WHEN** a user applies a species entry to a 2014 sheet, clicks `Add to Character` while a read-only actor is selected alongside an editable actor, or rolls an attack from the standalone Character Vault with Advantage selected
- **THEN** the 2014 sheet retains 2014 identity UI (`race`, `alignment`, `inspiration`) and renders populated `subclass`, `Add to Character` applies to the displayed fallback editable actor, and the standalone vault roll uses `2d20kh1`
