## ADDED Requirements

### Requirement: Manage and switch World and Zone maps from a Play tab popup with thumbnail previews
The desktop shell SHALL provide a `Maps` button in the `Play` tab opening a full-screen dimmed-backdrop modal overlay above all HUD bars listing World Maps (gridless) and Zone Maps (gridded) with compressed thumbnail previews, an OS-native file explorer picker (`Browse...`) that clones chosen files into campaign storage, renaming, display switching, and deletion while isolating displayed tokens and grid overlays per active map.

#### Scenario: Adding, previewing, switching, and deleting World and Zone maps from the Play tab popup
- **WHEN** the GM clicks `Maps` in the `Play` tab, selects files via `Browse...` (OS file explorer) or path/drop to add a gridless World Map and a gridded Zone Map, deletes the original files from disk, views compressed previews, switches maps, renames one, and deletes a secondary map
- **THEN** the full-screen modal renders cached compressed previews (`<= 160x160`), cloned maps remain intact after original deletion, switching displays only the active map's image, grid state (hidden on World Maps), and tokens, and changes persist across reopen
