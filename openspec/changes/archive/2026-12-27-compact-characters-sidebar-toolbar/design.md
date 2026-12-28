# Design

## Context

See `proposal.md` for motivation. In `crates/atelier-app/src/main.rs`, `render_characters_tab` currently renders a tall `theme::show_full_width_subcard` header containing the title, Compendium/Packs buttons, Create row, optional Vault import row, GM filter `ComboBox`, search bar, and a `140 px` `ScrollArea` entity list before starting `characters_sheet_scroll`. The right drawer allows widths from `280 px` to `960 px` (default `340 px`).

## Goals / Non-Goals

**Goals:**
- Reclaim ~290 px of vertical height inside the `Characters` sidebar so the character sheet fills nearly the entire panel.
- Keep switching, GM kind filtering, search, character creation, Vault import, Compendium, and Packs accessible within one click from a single top toolbar row.
- Preserve smooth zero-click onboarding when a campaign has zero visible characters.
- Avoid nested popup dismissal bugs and narrow-drawer clipping.

**Non-Goals:**
- Changing the character sheet cards, two-column drawer layout (`>= 580 px`), or standalone Character Vault layout.
- Changing any backend storage, P2P protocol, or system pack behavior.

## Decisions

1. **Single compact anchored toolbar row**
   - Render one `theme::show_full_width_subcard` (tight horizontal row via `theme::action_row`) above `characters_sheet_scroll` with fixed right-side controls (`Compendium`, `Packs`, `+`) and a left-filling, truncating active character selector button showing kind badge, optional vault-link icon, name, and dropdown caret.
   - Rationale: Keeps the character context and actions immediately reachable while scrolling a long sheet, cutting anchored chrome from ~330–360 px to ~42 px.

2. **Dismissible `egui::Popup::menu` popups with explicit close on action**
   - Use `egui::Popup::menu` with `CloseOnClickOutside` and explicit `egui::Popup::close_id` after selecting an entity, creating a character, or triggering Vault import/create. Match the existing `compendium_browser_target_menu` `sublayer` pattern so popups render cleanly above drawer scroll content.
   - Rationale: Gives users persistent focus while typing in search or name inputs without leaving menus permanently pinned.

3. **Inline filter chips and inline Vault list instead of nested `ComboBox` widgets**
   - Inside `characters_selector_popup`, render GM kind filters (`All`, `PCs`, `NPCs`, `Monsters` with counts) as `horizontal_wrapped` `selectable_label` chips instead of an `egui::ComboBox`.
   - Inside `characters_add_popup`, render compatible Vault characters as a compact scrollable list of `selectable_label` rows above `Import from Vault` / `Create from Vault` instead of a nested `ComboBox`.
   - Rationale: Nested `ComboBox` dropdowns inside a `CloseOnClickOutside` `egui::Popup` frequently dismiss the parent popup on click; inline chips and lists are faster to scan and immune to premature dismissal.

4. **Responsive Compendium and Packs buttons (`>= 460.0 px` breakpoint)**
   - Show icon + label (`Compendium`, `Packs`) when available width `>= 460.0 px`; below that threshold, render compact icon-only buttons (`icons::SPARKLE`, `icons::FOLDER_OPEN`) with hover tooltips.
   - Rationale: On the minimum `280 px` drawer, icon-only controls leave ~150 px+ for the active character selector button instead of truncating it to a few characters.

5. **Empty-campaign inline fallback**
   - Only when `actors.is_empty()`, render the Create input/button and compatible Vault Import/Create controls inline below the toolbar (and omit the disabled selector popup trigger or show a muted `"No characters"` label).
   - Rationale: Zero-character campaigns have no sheet to maximize anyway, keeps onboarding obvious, and keeps existing empty-campaign Vault import flows/tests direct.

## Risks / Trade-offs

- [Discoverability of search/filter inside the selector popup] → Mitigated by showing a clear dropdown caret, keeping the active entity badge visible, and keeping `Search entities...` and GM filter chips immediately visible at the top of the popup.
- [Popup clipping or focus loss in headless tests / small viewports] → Mitigated by setting sensible `min_width` / `max_height(220.0)` and adding dedicated headless UI assertions across `280 px`, `340 px`, and `640 px` widths.
