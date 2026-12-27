# Spec Delta

## ADDED Requirements

### Requirement: Select target character via inline dropdown in the Compendium Browser
In both `Installed Packs` and `Campaign Snapshots` previews, whenever an entry is applicable to characters and at least one writable target exists, the Compendium Browser SHALL render a fused split button labeled `Add to <target>` with a dropdown arrow extension on its far right, defaulting to the selected editable character. Choosing a target SHALL apply entries to it without closing the browser or altering background selection, keeping the choice while browsing until reset or invalidated.

#### Scenario: Switching campaign target characters inside the Compendium Browser
- **WHEN** a GM or multi-character player opens the Compendium Browser with `Kestrel` selected, opens the dropdown arrow extension on `Add to Kestrel` to choose `Rowan`, and clicks `Add to Rowan` on both an installed pack item and a campaign snapshot entry
- **THEN** both entries apply to `Rowan` (syncing snapshots and notifications as normal), `Kestrel` remains unchanged and stays selected behind the modal, and the split button remains `Add to Rowan` while switching entries and tabs

#### Scenario: Respecting permissions, actor labels, and non-applicable entries
- **WHEN** a remote player opens the Compendium Browser alongside actors owned by others, or a GM views NPCs, monsters, duplicate-named actors, non-applicable entries, or a stale deleted target
- **THEN** remote players see only actors they own, GMs see all campaign actors with non-PC kind tags (`(NPC)`, `(Monster)`) and duplicate-name disambiguation (`#{id}`), non-applicable categories and zero-target states hide the split button and arrow extension, and deleted or non-editable targets fall back to the default writable actor

#### Scenario: Selecting compatible Character Vault targets outside an open campaign
- **WHEN** a user browses outside an open campaign with multiple Character Vault characters (`Aria` for `dnd5e`, `Bram` for `dnd5e`, and `Tamsin` for `pathfinder`) and previews a `dnd5e` entry
- **THEN** the dropdown arrow menu lists only compatible `dnd5e` vault characters (`Aria` and `Bram`), defaults to `Add to Aria`, and switching to `Bram` updates the button to `Add to Bram` and applies the entry directly to `Bram` without exiting the browser
