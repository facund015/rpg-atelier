# Spec Delta

## ADDED Requirements

### Requirement: Display a compact selected-token canvas overlay
When a GM or Co-GM selects tokens with no placed map selected, the shell SHALL render a compact overlay (`hud_selected_token_menu`) reusing the selected-map overlay position, clear of other HUD overlays with scroll clamping, and omit duplicate cards from the Play tab. Single selection SHALL show full token controls with `Done` and `Open Sheet`; multi-selection SHALL show only `Done`, visibility summary, and toggles. Regular players SHALL NOT see it.

#### Scenario: Editing a single token and opening its linked character sheet from the canvas overlay
- **WHEN** the GM selects a single token on the active scene while the right drawer is closed (or showing the `Play` tab), edits its properties, toggles visibility, or clicks `Open Sheet` on a linked actor token
- **THEN** the floating canvas overlay—not the `Play` tab sidepanel—shows a truncated label header with `Done`, actor-synced `Label` (disabled when linked), `World`/`Zone`-bounded `Size`, duplicate-safe `Actor` link selector, linked HP/Temp HP quick controls with `Open Sheet`, color swatches, `Set Image`/`Clear`, `Visibility` toggle, and `Delete Token`; edits persist and sync immediately, and `Open Sheet` opens the right drawer directly to that actor on `Characters`

#### Scenario: Managing visibility for multi-selected tokens and dismissing via Done
- **WHEN** the GM selects two or more tokens via `Area` marquee selection, clicks `Hide from Players` or `Show to Players`, and then clicks `Done`
- **THEN** the floating overlay displays only the `Selected Tokens (2)` header with `Done`, visibility summary, and visibility toggle actions (omitting `Label`, `Size`, `Actor`, `Set Image`, `Damage`, `Heal`, and `Delete Token`), toggling updates all selected tokens' visibility, and `Done` clears the selection and hides the overlay

#### Scenario: Shared overlay position, non-overlapping layout, and role gating across viewport sizes
- **WHEN** either a placed map or a token is selected across narrow and wide viewports with the dice & session log bar collapsed or expanded, or when viewed by a Host GM, promoted Co-GM, or regular remote player
- **THEN** `hud_selected_token_menu` occupies the exact same floating slot and width as `hud_selected_map_menu` (staying clear of the top-left HUD bar, top-right HUD bar, dice & session log bar, and bottom tool bar with scroll clamping above the bottom bar), suppresses itself when a map placement is selected, displays for Host GMs and Co-GMs, and stays hidden for regular remote players and after live Co-GM revocation
