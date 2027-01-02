# Spec Delta

## ADDED Requirements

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
