# battlemap-canvas Specification

## Purpose

Provides an interactive 2D tabletop canvas with smooth pan/zoom camera navigation, imported battlemap rendering, configurable square or hex grid overlays, a distance measurement ruler, and token manipulation.

## Requirements

### Requirement: Pan and zoom the battlemap camera
The application SHALL allow users to pan across the 2D tabletop canvas and zoom smoothly around the cursor position using `Auto` device detection (`MouseWheelUnit::Point` / 2D scroll / pinch zoom -> trackpad pan; `MouseWheelUnit::Line` discrete vertical wheel -> mouse zoom, latched per gesture) as well as manual `Trackpad` and `Mouse` overrides, drag panning, and view reset.

#### Scenario: Zooming around the cursor
- **WHEN** the user pinches to zoom, scrolls with `Ctrl`/`Cmd`, or scrolls the mouse wheel in `Mouse` mode (or auto-detected mouse input in `Auto` mode) over the battlemap canvas
- **THEN** the canvas scales smoothly within configured zoom bounds while keeping the world point under the cursor anchored

#### Scenario: Panning and resetting the camera
- **WHEN** the user drags with the pan gesture, two-finger scrolls in `Trackpad` or `Auto` mode, or activates the reset view control
- **THEN** dragging or trackpad scrolling shifts the viewport offset smoothly and resetting restores the default zoom and origin

#### Scenario: Auto-detecting mouse vs trackpad input with gesture latching
- **WHEN** the user switches between diagonal/continuous trackpad swipes (`MouseWheelUnit::Point` or pinch) and discrete mouse wheel ticks (`MouseWheelUnit::Line`) in `Auto` mode
- **THEN** the canvas automatically selects trackpad panning or mouse-wheel zooming while latching per gesture so swipes do not flicker mid-gesture, and manual `Trackpad`/`Mouse` overrides stay selectable

### Requirement: Import and display battlemap images
The application SHALL allow loading PNG, JPEG, or WebP map images onto the active scene and render them behind the grid and token layers.

#### Scenario: Importing a valid map image
- **WHEN** the user selects a valid PNG, JPEG, or WebP image file for the active scene
- **THEN** the system decodes the image, stores it as a content-addressed asset on the active scene, and renders it on the canvas

#### Scenario: Rejecting an invalid or unreadable map file
- **WHEN** the user attempts to import a missing or corrupted image file
- **THEN** the system reports a clear error message and leaves the active scene map unchanged

### Requirement: Render configurable square, hex, or hidden grid overlays
The application SHALL render a grid overlay over the battlemap configurable between `square`, `hex`, and `none`, with adjustable cell size and pixel offsets.

#### Scenario: Switching grid mode and adjusting cell size
- **WHEN** the user changes the active scene grid mode to `hex` or updates the grid cell size
- **THEN** the canvas immediately redraws the matching grid geometry aligned with the configured offset

### Requirement: Measure distances with an interactive ruler
The application SHALL provide a ruler tool that snaps endpoints to grid cell centers or grid vertices when grid snapping is enabled on square or hex grids (with free-form measurement when snap is disabled, `GridKind::None`, or `Alt` is held) and displays straight-line distance in grid cells and scaled tabletop units.

#### Scenario: Measuring distance across the grid
- **WHEN** the user activates the ruler tool and drags between two positions on the canvas
- **THEN** the canvas snaps endpoints to the selected target (`Center` or `Vertex`, flippable via `Shift` or the bottom HUD pill) when grid snap is active, draws a measurement line, and displays distance in grid cells and tabletop units

#### Scenario: Measuring free-form when snap is disabled or Alt is held
- **WHEN** `snap_to_grid` is off, `GridKind::None` is active, or the user holds `Alt` while measuring
- **THEN** ruler endpoints track raw world pointer coordinates without grid snapping

### Requirement: Spawn, drag, snap, edit, and delete tokens
The application SHALL allow creating tokens on the active scene, acquiring and dragging them reliably from initial pointer press with a minimum screen-space hit target and hover/grab feedback, snapping to grid optionally, editing their label, size, and color, and deleting them.

#### Scenario: Dragging a token with grid snap enabled
- **WHEN** the user presses and drags a token across the canvas (including fast drags, perimeter clicks, or zoomed-out views) while grid snapping is enabled
- **THEN** the client acquires the token on initial press with anchored offset and hover/grab feedback, moves it smoothly with the pointer, and settles snapped to the nearest grid cell center when released

#### Scenario: Updating and deleting an existing token
- **WHEN** the user selects a token, changes its label, size, or color, or deletes it
- **THEN** the canvas immediately reflects the updated token appearance or removes it from the scene
