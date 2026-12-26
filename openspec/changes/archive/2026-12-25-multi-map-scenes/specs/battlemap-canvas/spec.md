# Spec Delta

## ADDED Requirements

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
