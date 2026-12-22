# two-column-drawer-ui Specification

## Purpose

Adapts the right session drawer (`Play` and `Characters` tabs) as well as standalone Character Vault and Offline Draft sheet views into balanced two-column layouts when wide horizontal space is available, while preserving compact single-column rendering on narrow viewports.

## Requirements

### Requirement: Render responsive two-column Play and Character sheet layouts in wide side drawers
The right drawer SHALL support wide desktop widths and switch `render_play_tab`, unified Campaign and Vault character views, and standalone `render_pack_sections` to two columns at `>= 580.0 px` (single column below). Wide character views place a full-width header/context band above balanced columns: stats/checks left and play cards right on `"dnd5e"`, or contiguous halves otherwise.

#### Scenario: Widening the right drawer arranges Play and Characters cards into two columns
- **WHEN** `render_play_tab`, `render_characters_tab`, `render_local_character_vault`, or `render_pack_sections` renders inside a container with available width >= `580.0 px`
- **THEN** left-column and right-column cards occupy non-overlapping horizontal regions (`right.left() > left.right()`), `"dnd5e"` character sheets place `Checks & Rolls`, `Vitals & Resources`, `Abilities`, `Saving Throws`, and `Skills` on the left while `Rests`, `Actions & Features`, `Spellcasting`, and `Inventory & Currency` sit on the right, and narrowing below `580.0 px` restores the single-column vertical layout

#### Scenario: Splitting non-dnd5e character pack sections in contiguous halves
- **WHEN** a non-`"dnd5e"` character sheet renders in a wide Campaign Characters or Vault container (`>= 580.0 px`)
- **THEN** the first contiguous half of visible pack sections sits in the left column below `Checks & Rolls` and the remaining contiguous half sits in the right column below `Inventory & Currency`
