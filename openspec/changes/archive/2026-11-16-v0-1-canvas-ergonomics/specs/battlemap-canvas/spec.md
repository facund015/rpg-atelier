# Spec Delta

## MODIFIED Requirements

### Requirement: Pan and zoom the battlemap camera
The application SHALL allow users to pan across the 2D tabletop canvas and zoom smoothly around the cursor position on both mice and trackpads (via pinch gestures, `Ctrl`/`Cmd` + scroll, or `Mouse` wheel zoom, alongside drag panning and a `Trackpad` / `Mouse` navigation toggle), plus reset the view to default framing.

#### Scenario: Zooming around the cursor
- **WHEN** the user pinches to zoom, scrolls with `Ctrl`/`Cmd`, or scrolls the mouse wheel in `Mouse` mode over the battlemap canvas
- **THEN** the canvas scales smoothly within configured zoom bounds while keeping the world point under the cursor anchored

#### Scenario: Panning and resetting the camera
- **WHEN** the user drags with the pan gesture, two-finger scrolls in `Trackpad` mode, or activates the reset view control
- **THEN** dragging or trackpad scrolling shifts the viewport offset smoothly and resetting restores the default zoom and origin

### Requirement: Spawn, drag, snap, edit, and delete tokens
The application SHALL allow creating tokens on the active scene, acquiring and dragging them reliably from initial pointer press with a minimum screen-space hit target and hover/grab feedback, snapping to grid optionally, editing their label, size, and color, and deleting them.

#### Scenario: Dragging a token with grid snap enabled
- **WHEN** the user presses and drags a token across the canvas (including fast drags, perimeter clicks, or zoomed-out views) while grid snapping is enabled
- **THEN** the client acquires the token on initial press with anchored offset and hover/grab feedback, moves it smoothly with the pointer, and settles snapped to the nearest grid cell center when released

#### Scenario: Updating and deleting an existing token
- **WHEN** the user selects a token, changes its label, size, or color, or deletes it
- **THEN** the canvas immediately reflects the updated token appearance or removes it from the scene
