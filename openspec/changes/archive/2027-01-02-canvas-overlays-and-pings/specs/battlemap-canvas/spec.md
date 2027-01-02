# Spec Delta

## ADDED Requirements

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
