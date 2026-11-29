# two-column-drawer-ui Specification

## Purpose

Adapts the right session drawer (`Play` and `Characters` tabs) as well as standalone Character Vault and Offline Draft sheet views into balanced two-column layouts when wide horizontal space is available, while preserving compact single-column rendering on narrow viewports.

## Requirements

### Requirement: Render responsive two-column Play and Character sheet layouts in wide side drawers
The right session drawer SHALL allow resizing up to wide desktop widths and switch `render_play_tab` (for GM sessions), `render_characters_tab` (balancing pack sections alternately across left and right columns alongside combat/inventory cards), and standalone `render_pack_sections` (Character Vault and Offline Draft views) into two side-by-side columns when available width is at least `580.0 px`, while preserving the single-column vertical stack at narrower widths.

#### Scenario: Widening the right drawer arranges Play and Characters cards into two columns
- **WHEN** `render_play_tab`, `render_characters_tab`, or `render_pack_sections` renders inside a container with available width >= `580.0 px`
- **THEN** left-column cards and right-column cards occupy non-overlapping horizontal regions (`right.left() > left.right()`), and narrowing the container below `580.0 px` restores the single-column vertical layout
