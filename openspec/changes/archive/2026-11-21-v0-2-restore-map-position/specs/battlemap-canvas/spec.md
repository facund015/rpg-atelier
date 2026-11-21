## MODIFIED Requirements

### Requirement: Pan and zoom the battlemap camera
The application SHALL allow users to pan and zoom smoothly with `Auto`/`Trackpad`/`Mouse` detection, restore each scene's last saved camera center and zoom when reopening a campaign or switching scenes (defaulting to centered `1.0` zoom when unset), flush pending camera changes on idle, scene switch, reset, and close, and reset cleanly via the Reset View control.

#### Scenario: Zooming around the cursor
- **WHEN** the user pinches to zoom, scrolls with `Ctrl`/`Cmd`, or scrolls the mouse wheel in `Mouse` mode (or auto-detected mouse input in `Auto` mode) over the battlemap canvas
- **THEN** the canvas scales smoothly within configured zoom bounds while keeping the world point under the cursor anchored

#### Scenario: Panning and resetting the camera
- **WHEN** the user drags with the pan gesture, two-finger scrolls in `Trackpad` or `Auto` mode, or activates the reset view control
- **THEN** dragging or trackpad scrolling shifts the viewport offset smoothly and resetting restores the default zoom and origin

#### Scenario: Auto-detecting mouse vs trackpad input with gesture latching
- **WHEN** the user switches between diagonal/continuous trackpad swipes (`MouseWheelUnit::Point` or pinch) and discrete mouse wheel ticks (`MouseWheelUnit::Line`) in `Auto` mode
- **THEN** the canvas automatically selects trackpad panning or mouse-wheel zooming while latching per gesture so swipes do not flicker mid-gesture, and manual `Trackpad`/`Mouse` overrides stay selectable

#### Scenario: Restoring last saved map position on reopen and scene switch
- **WHEN** a GM pans and zooms a map scene, switches to another scene or closes the campaign to Launcher, and then reopens the campaign
- **THEN** reopening restores the active scene's saved center and zoom instead of resetting to the default origin

#### Scenario: Resetting the camera clears prior offset
- **WHEN** the user activates the Reset View control on a panned or zoomed map and closes and reopens the campaign
- **THEN** the view centers at default zoom and subsequent reopening restores that reset position

### Requirement: Spawn, drag, snap, edit, and delete tokens
The application SHALL allow creating, dragging, editing, and deleting tokens with minimum screen hit targets, allowing `World` map tokens to scale down to `0.05` while keeping `Zone` map tokens scaled between `0.5` and `4.0`.

#### Scenario: Dragging a token with grid snap enabled
- **WHEN** the user presses and drags a token across the canvas (including fast drags, perimeter clicks, or zoomed-out views) while grid snapping is enabled
- **THEN** the client acquires the token on initial press with anchored offset and hover/grab feedback, moves it smoothly with the pointer, and settles snapped to the nearest grid cell center when released

#### Scenario: Updating and deleting an existing token
- **WHEN** the user selects a token, changes its label, size, or color, or deletes it
- **THEN** the canvas immediately reflects the updated token appearance or removes it from the scene

#### Scenario: Scaling tokens smaller on a world map
- **WHEN** a token on a `World` map is scaled below `0.5` down to `0.05`
- **THEN** the canvas renders and hit-tests the token cleanly at `0.05` scale without distorting `Zone` grid token minimum bounds
