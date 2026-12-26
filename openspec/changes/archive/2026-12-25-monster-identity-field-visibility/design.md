# Design

## Context

See `proposal.md` for motivation and issue #96. `render_dnd5e_identity_and_notes` in `crates/atelier-app/src/main.rs` is shared by both Campaign Characters and standalone Character Vault views and currently hardcodes a 4-element `pairs` array split evenly into `ui.columns(2, ...)` whenever `ui.available_width() >= 460.0`.

## Goals / Non-Goals

**Goals:**
- Omit blank player-only identity fields (`class_name`, `background`, and 2024 `origin_feat`) on `"dnd5e"` monsters (`actor_kind == "monster"`) across both Campaign and Vault views.
- Keep column layout balanced when 1, 2, 3, or 4 identity fields are visible.

**Non-Goals:**
- Changing monster statblock serialization or `build_creature_sheet_from_compendium`.
- Changing PC/NPC identity layout or `offline` draft views.

## Decisions

### 1. Inline filter via `visible_dnd5e_identity_pairs`
Extract a small pure helper `visible_dnd5e_identity_pairs(sheet, is_2024) -> Vec<(&'static str, &'static str)>` inside `crates/atelier-app/src/main.rs`:
- Determine `is_monster` via `sheet.get("actor_kind").and_then(Value::as_str).is_some_and(|k| k.trim().eq_ignore_ascii_case("monster"))`.
- Keep all four pairs for non-monsters.
- For monsters, skip `class_name`, `background`, and `origin_feat` when missing or whitespace-only.

### 2. Dynamic column split
Render `visible_pairs`:
- In `ui.columns(2, ...)` split at `visible_pairs.len().div_ceil(2)` when `visible_pairs.len() >= 2 && ui.available_width() >= 460.0`.
- In a single full-width column otherwise (avoiding an empty right column when only 1 field such as `Species` remains).

## Risks / Trade-offs

- **Editing a monster's `class_name`/`background` from blank** → Monsters typically leave those blank; GMs who want class/background on a creature can switch `actor_kind` to `NPC` or `PC`, which keeps all four fields editable.
