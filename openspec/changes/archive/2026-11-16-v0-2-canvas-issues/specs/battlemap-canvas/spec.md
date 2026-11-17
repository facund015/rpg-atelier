# Spec Delta

## MODIFIED Requirements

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

### Requirement: Measure distances with an interactive ruler
The application SHALL provide a ruler tool that snaps endpoints to grid cell centers or grid vertices when grid snapping is enabled on square or hex grids (with free-form measurement when snap is disabled, `GridKind::None`, or `Alt` is held) and displays straight-line distance in grid cells and scaled tabletop units.

#### Scenario: Measuring distance across the grid
- **WHEN** the user activates the ruler tool and drags between two positions on the canvas
- **THEN** the canvas snaps endpoints to the selected target (`Center` or `Vertex`, flippable via `Shift` or the bottom HUD pill) when grid snap is active, draws a measurement line, and displays distance in grid cells and tabletop units

#### Scenario: Measuring free-form when snap is disabled or Alt is held
- **WHEN** `snap_to_grid` is off, `GridKind::None` is active, or the user holds `Alt` while measuring
- **THEN** ruler endpoints track raw world pointer coordinates without grid snapping
