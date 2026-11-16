# Spec Delta

## MODIFIED Requirements

### Requirement: Display battlemap canvas alongside session side panel
When a campaign is open or a remote lobby is connected, the application SHALL display a full-bleed interactive battlemap canvas overlaid with non-overlapping floating HUD pills (truncating overflow or stacking cleanly on narrow viewports) and a collapsible right session drawer whose cards, inputs, and session log entries align to uniform panel widths.

#### Scenario: Opening a campaign displays the tabletop workspace
- **WHEN** the user creates or opens a campaign in the desktop application
- **THEN** the central area renders the full-bleed battlemap canvas with floating navigation, lobby, and tool pills while the collapsible right drawer keeps uniform-width inspector, dice roller, and session log cards accessible

#### Scenario: Top HUD bars avoid overlap across narrow and wide viewports
- **WHEN** a hosted or joined session runs across narrow, medium, or wide window sizes with long campaign names, player names, or roll status messages
- **THEN** the top-left and top-right HUD pills never intersect each other and stay bounded within the canvas viewport

### Requirement: Apply the Modern Dark Atelier theme, typography, and monochrome icons
The application SHALL initialize a cohesive dark obsidian slate theme with warm brass primary and sapphire secondary accents, shared layout/sizing/radius tokens, bundled sans and monospace fonts, and monochrome vector icons across all Launcher, HUD, and drawer controls without embedding a WebView.

#### Scenario: Startup initializes design language and monospace data styling
- **WHEN** the desktop window launches on macOS ARM, Windows 11, or Linux
- **THEN** panels, full-width cards, form inputs, color swatches, floating HUD pills, buttons, and monospace technical values (Lobby IDs, dice rolls, zoom/distance readouts) render with uniform margins, radii, and crisp vector glyphs
