# battlemap-canvas Specification

## Purpose

Provides an interactive 2D tabletop canvas with smooth pan/zoom camera navigation, imported battlemap rendering, configurable square or hex grid overlays, a distance measurement ruler, and token manipulation.

## Requirements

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
The application SHALL provide a ruler tool that dynamically snaps each endpoint independently to the nearest grid cell center or grid vertex based on pointer position when grid snapping is enabled on square or hex grids (with a live hover snap preview indicator and free-form measurement when snap is disabled, gridless, or `Alt` is held) and displays straight-line distance in grid cells and scaled tabletop units.

#### Scenario: Measuring distance across the grid
- **WHEN** the user activates the ruler tool with grid snap enabled and drags between positions near a cell center or grid vertex on a square or hex map
- **THEN** each endpoint independently snaps to the nearest cell center or grid vertex without a manual `Center`/`Vertex` toggle pill, draws the measurement line, and displays distance in grid cells and tabletop units

#### Scenario: Hovering with the ruler previews the dynamic snap point
- **WHEN** the user hovers over a gridded map with the ruler tool active, grid snap enabled, and `Alt` not held
- **THEN** the canvas renders a snap preview marker at the nearest cell center or grid vertex updating live as the pointer moves

#### Scenario: Measuring free-form when snap is disabled or Alt is held
- **WHEN** `snap_to_grid` is off, `GridKind::None` is active, or the user holds `Alt` while measuring
- **THEN** ruler endpoints track raw world pointer coordinates without grid snapping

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

### Requirement: Render multi-map scenes with per-map grids and GM double-click editing
The canvas SHALL render active-scene map placements in ascending z-order with per-map clipped grids (`World` gridless, `Zone` scaled/offset square or hex) and resolve token sizing, snapping, and ruler measurement from the topmost map under the pointer (free-form when gridless or empty). Only the GM MAY quickly double-click a placed map to select, highlight, and drag it, with `Move tokens with map` defaulting to off and resetting on deselection (`Esc`, outside click, or token click).

#### Scenario: Rendering overlapping maps with distinct grids and topmost-map snap precedence
- **WHEN** a scene places a gridded `Zone` map with a `50 px` grid above a gridless `World` map or another `Zone` map with a `80 px` grid
- **THEN** each map's grid clips strictly to its own transformed bounds, token snapping and ruler snapping use the topmost map under the pointer, and empty canvas space measures free-form without snapping

#### Scenario: GM double-clicks a placed map to move it while keeping tokens stationary by default
- **WHEN** a GM single-click drags on a placed map, then quickly double-clicks the map to select it and drags it, and finally presses `Esc` or clicks empty canvas (while a remote player attempts the same double-click)
- **THEN** single-click drag does not move the map, GM double-click highlights and drags the map while tokens keep their world positions, `Esc` or outside click deselects, and remote players cannot select or move maps

#### Scenario: Enabling Move tokens with map translates contained tokens alongside the map
- **WHEN** the GM double-clicks a placed map, enables `Move tokens with map`, drags the map by `(dx, dy)`, and then deselects the map
- **THEN** tokens located inside the map's pre-drag world bounds translate by `(dx, dy)` alongside the map, tokens outside remain stationary, and deselection resets `Move tokens with map` back to off

### Requirement: Edit and render per-scene GM-controlled Fog of War layers
The canvas SHALL expose a GM/Co-GM-only `Fog` tool and floating `Fog of War` controls for each scene (`Enable Fog`, `Reveal`/`Hide` mode, `Rect`/`Polygon`/`Brush` shapes, brush radius, optional grid-vertex snap with `Alt` bypass, `Hide All`, `Reveal All`, `Undo`, GM opacity `15%..=90%`, and `Preview as Player`). Standard players SHALL see opaque fog when enabled and no Fog controls.

#### Scenario: GM or Co-GM edits fog shapes, snaps to grid vertices, and uses undo or bulk actions
- **WHEN** a GM or Co-GM enables Fog of War on a scene, draws `Rect`, `Polygon`, and `Brush` reveal or hide operations (optionally snapping corners/vertices with `Alt` free-form bypass), then clicks `Undo`, `Hide All`, and `Reveal All`
- **THEN** each operation updates the scene's ordered fog mask immediately, `Undo` reverts the last operation, `Hide All` sets the scene to fully fogged with cleared ops, and `Reveal All` sets the scene to fully revealed with cleared ops

#### Scenario: GM adjusts semi-transparent opacity while standard players see opaque fog
- **WHEN** the GM drags the GM fog opacity slider (default `55%`) on an active fogged scene while a standard player views the same scene
- **THEN** the GM sees unrevealed areas tinted at the chosen semi-transparent opacity without re-rasterizing fog geometry, while standard players see fully opaque fog and no `Fog` tool or controls

### Requirement: Occlude unrevealed non-owned tokens while keeping players' own tokens visible
When a scene's Fog of War is enabled, player views and GM `Preview as Player` mode SHALL conceal non-owned tokens whose centers lie inside fogged areas while keeping owned tokens visible and draggable above the fog layer. While `Preview as Player` is active outside the `Fog` tool, an exit banner SHALL remain visible.

#### Scenario: Owned player token remains visible and draggable inside unrevealed fog
- **WHEN** a player's owned token `Kestrel` and an unowned enemy token `Cave Stalker` both sit inside an unrevealed fog region on an active scene
- **THEN** the player sees `Kestrel` rendered and draggable above opaque fog while `Cave Stalker` is hidden until the GM reveals that region

#### Scenario: GM Preview as Player mirrors occlusion and provides an exit banner
- **WHEN** the GM enables `Preview as Player` on a fogged scene and switches away from the `Fog` tool
- **THEN** the canvas renders opaque fog, hides non-owned fog-occluded tokens to match player sightlines, and displays a persistent `"Player Fog Preview"` banner with an `Exit` button

### Requirement: Place, measure, move, and remove geometric AoE templates
The application SHALL provide an `AoE` tool for placing `Circle`, `Cone` (`53°`, `60°`, `90°`), `Line`, and `Square` templates (organized 2×2 shape grid, color swatches, `Undo`/`Clear Mine`, GM/Co-GM `Clear All`, no ping hints). Clicking or dragging templates in `Select` SHALL select, move (snap or `Alt` free-form), delete, and open a `Selected AoE` edit menu for owned items (or any item for GM/Co-GM). Templates SHALL render below tokens and opaque player Fog of War.

#### Scenario: Placing and measuring templates with snapping and Alt bypass
- **WHEN** a user selects `AoE`, chooses `Circle`, `Cone`, `Line`, or `Square`, and drags on a gridded map (optionally holding `Alt` to bypass snapping)
- **THEN** the tool anchors the origin from press, snaps endpoints to the nearest cell center or grid vertex unless `Alt` is held, previews the shape with live unit and cell dimensions, and commits the template on release

#### Scenario: Selecting, moving, editing, and clearing templates with fog occlusion
- **WHEN** a player selects, drags, edits via `Selected AoE`, deletes, or clears their own template, or a GM/Co-GM edits any template or clicks `Clear All`, while Fog of War is enabled in player view
- **THEN** players can select, move, edit, or remove only owned templates, GM/Co-GM can edit any template or clear all, and unrevealed templates stay hidden beneath opaque player Fog of War

### Requirement: Draw, erase, and clear persistent freehand canvas annotations
The application SHALL provide a `Draw` tool with `Pen` and `Erase` modes, color swatches, world-space stroke width (`2..=16 px`), point decimation, live stroke preview, and owner-scoped `Undo`, `Erase`, and `Clear` controls (GM/Co-GM `Clear All`). Drawings SHALL render below tokens and beneath opaque player Fog of War.

#### Scenario: Drawing decimated freehand strokes with color and width controls
- **WHEN** a user selects `Draw` in `Pen` mode, chooses a color swatch and stroke width, and drags across the canvas
- **THEN** the canvas previews the live stroke, decimates redundant points on commit, persists the stroke for the active scene, and renders it beneath tokens and opaque player Fog of War

#### Scenario: Erasing, undoing, and clearing owned vs all drawings
- **WHEN** a player uses `Erase`, `Undo`, or `Clear Mine` while both player-owned and GM-owned strokes exist, and a GM/Co-GM subsequently uses `Erase` or `Clear All`
- **THEN** player erase, undo, and clear affect only the player's own strokes, while GM/Co-GM erase removes any hit stroke and `Clear All` clears all strokes on the active scene

### Requirement: Emit and animate ephemeral map pings with optional GM camera pull
The application SHALL emit ephemeral animated map pings on `Shift+Click` from any tool or stationary long-press (`>= 0.35 s`) in `Select`, rendering fading concentric rings, peer color, and nickname above fog and tokens for `2.4 s` without idle repaints once expired. GM/Co-GM `Shift+Alt+Click` SHALL pull connected peers' cameras to the ping coordinate on the active scene.

#### Scenario: Triggering and animating an ephemeral ping without disrupting drags
- **WHEN** a user `Shift+Click`s in any tool or holds a stationary primary press for at least `0.35 s` in `Select` (moving less than `6 px`)
- **THEN** an animated ring and peer nickname pill play above tokens and fog for `2.4 s` without triggering token drag, pan, or tool commits, and stop requesting repaints once expired

#### Scenario: GM/Co-GM camera pull ping vs standard player restriction
- **WHEN** a GM or Co-GM performs `Shift+Alt+Click` on the active scene while a standard player attempts the same action
- **THEN** the GM/Co-GM ping smoothly pans connected peers' cameras on the active scene to the pinged world coordinate (canceling on manual pan, zoom, reset, or scene switch), while the standard player action does not pull other peers' cameras

### Requirement: Keep compact canvas bottom toolbar non-overlapping across viewport widths
The canvas bottom toolbar (`Select`, `Area`, `Ruler`, `AoE`, `Draw`, GM-only `Fog`, `Snap`, input mode, zoom, and `Reset`) SHALL fit cleanly within the canvas bounds without overlapping top HUD areas across `900..=1360` window widths.

#### Scenario: Rendering all canvas tools across narrow to wide viewports
- **WHEN** the session canvas HUD renders across window widths from `900 px` to `1360 px` with GM controls visible
- **THEN** the bottom toolbar stays within the canvas area and top HUD overlays do not overlap each other
