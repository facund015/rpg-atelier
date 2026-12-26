# Spec Delta

## REMOVED Requirements

### Requirement: Manage and switch World and Zone maps from a Play tab popup with thumbnail previews
**Reason**: Single-map display switching in the `Maps` popup is replaced by separating the campaign map library (`Maps`) from multi-map scene switching (`Scenes`) per `DEC-015`.
**Migration**: Use the `Maps` popup to import, preview, rename, delete, and place maps with `Add to Scene`, and use the new `Scenes` popup beside `Maps` to create, switch, rename, and delete scenes.

## ADDED Requirements

### Requirement: Manage the campaign map library from the Maps popup
The desktop shell SHALL provide a `Maps` button in the `Play` tab opening a modal for the campaign map library, showing `World`/`Zone` maps with compressed thumbnails (`<= 160x160`), an OS file picker (`Browse...`), renaming, an `Edit` button for default grid settings used by new placements, deletion with confirmation, and `Add to Scene`.

#### Scenario: Adding, previewing, placing, renaming, and deleting campaign maps from the Maps popup
- **WHEN** the GM clicks `Maps` in the `Play` tab, imports a gridless `World` map and a gridded `Zone` map via `Browse...` or path/drop, deletes the original files from disk, clicks `Add to Scene` on both maps, renames one, and deletes an unused map
- **THEN** the modal displays cached compressed thumbnails (`<= 160x160`), cloned map assets stay intact after original deletion, both placed maps render on the active scene, and renames and deletions persist across reopen

### Requirement: Manage named multi-map scenes and selected-map controls in the desktop shell
The desktop shell SHALL add a `Scenes` button beside `Maps` opening a modal to create, rename, switch, delete with confirmation (keeping at least one scene), and reorder, focus, or remove active placements. Double-clicking a placed map as GM SHALL open a floating menu offering `Move tokens with map`, `Bring Forward`/`Send Back`, `Scale`, per-placement `Grid`, `Remove from Scene`, and `Done`.

#### Scenario: Creating, switching, renaming, and deleting multi-map scenes from the Scenes popup
- **WHEN** the GM opens `Scenes` beside `Maps`, creates named scenes `Tavern Hall` and `Lower Vault`, places maps into them, switches between scenes, renames one, and deletes another with confirmation
- **THEN** switching isolates each scene's placed maps, tokens, and saved camera, renaming persists immediately, and deleting removes only the selected scene while preserving at least one remaining scene

#### Scenario: Adjusting layer order, scale, grid calibration, and placement removal from the selected-map menu
- **WHEN** the GM double-clicks a placed map on the canvas and adjusts `Scale`, clicks `Bring Forward` or `Send Back`, edits `Grid` settings, and finally clicks `Remove from Scene`
- **THEN** the canvas reflects updated scale, draw order, and grid calibration only for that placed copy without altering other copies or the library map defaults, and `Remove from Scene` removes only that placement while keeping the map in the library
