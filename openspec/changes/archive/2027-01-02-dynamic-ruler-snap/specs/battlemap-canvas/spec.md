# Spec Delta

## MODIFIED Requirements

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
