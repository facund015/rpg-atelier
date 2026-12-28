# Spec Delta

## ADDED Requirements

### Requirement: Collapse Characters sidebar selector and creator into a compact toolbar
When at least one character is visible in the `Characters` sidebar, the desktop shell SHALL anchor only a single compact top toolbar containing the active character selector button, a `+` create/import button, and Compendium/Packs quick actions above the sheet scroll area. Character filtering, search, entity selection, and character creation/vault import SHALL open in dismissible popups, while empty campaigns (`0` visible characters) SHALL display inline create/import controls.

#### Scenario: Switching, filtering, and searching characters from the selector popup
- **WHEN** a user opens the `Characters` sidebar with one or more visible characters, clicks the active character selector button, uses inline GM kind filter chips or `Search entities...`, and selects an entity from the vertical list
- **THEN** the popup displays filter chips, focused search input, and a straight vertical list, clicking an entity switches selection and closes the popup, and the anchored top bar remains a single compact row without pinning the list above the sheet

#### Scenario: Creating or importing a character from the compact toolbar and empty-campaign state
- **WHEN** a user clicks `+` to create a character or import a compatible Vault character, opens the sidebar with zero visible characters, or narrows the drawer to `280 px`
- **THEN** submitting inside the `+` popup creates or imports the character and closes the popup, empty campaigns render Create and compatible Vault Import controls inline until the first character exists, and narrow drawers condense Compendium and Packs to icon buttons with tooltips so the selector label never clips behind them
