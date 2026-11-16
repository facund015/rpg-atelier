# battlemap-canvas Specification

## Purpose

Provides an interactive 2D tabletop canvas with smooth pan/zoom camera navigation, imported battlemap rendering, configurable square or hex grid overlays, a distance measurement ruler, and token manipulation.

## Requirements

### Requirement: Pan and zoom the battlemap camera
The application SHALL allow users to pan across the 2D tabletop canvas and zoom smoothly around the cursor position, plus reset the view to default framing.

#### Scenario: Zooming around the cursor
- **WHEN** the user scrolls the mouse wheel over the battlemap canvas
- **THEN** the canvas scales smoothly within configured zoom bounds while keeping the world point under the cursor anchored

#### Scenario: Panning and resetting the camera
- **WHEN** the user drags with the pan gesture or activates the reset view control
- **THEN** dragging shifts the viewport offset smoothly and resetting restores the default zoom and origin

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
The application SHALL provide a ruler tool that measures the straight-line distance between a start point and pointer position in grid cells and scaled tabletop units.

#### Scenario: Measuring distance across the grid
- **WHEN** the user activates the ruler tool and drags between two positions on the canvas
- **THEN** the canvas draws a measurement line and displays the distance in both grid cells and configured tabletop units

### Requirement: Spawn, drag, snap, edit, and delete tokens
The application SHALL allow creating tokens on the active scene, dragging them across the canvas with an optional snap-to-grid toggle, editing their label, size, and color, and deleting them.

#### Scenario: Dragging a token with grid snap enabled
- **WHEN** the user spawns a token and drags it across the canvas while grid snapping is enabled
- **THEN** the token moves interactively and settles snapped to the nearest grid cell center when released

#### Scenario: Updating and deleting an existing token
- **WHEN** the user selects a token, changes its label, size, or color, or deletes it
- **THEN** the canvas immediately reflects the updated token appearance or removes it from the scene
