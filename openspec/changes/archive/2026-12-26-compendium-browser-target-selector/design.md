# Design

## Context

See `proposal.md` for motivation. Inside `crates/atelier-app/src/main.rs`:
- `open_compendium_browser` opens the modal overlay (`compendium_browser_open = true`) and initializes system/edition filters.
- `render_compendium_browser_modal` resolves a single `writable_actor_name` (from `selected_actor_id` with fallback to the first editable actor) or `writable_vault_char_name` (when `!has_campaign && self.local_vault_view_open`), renders `Add to Character` in both `draw_snapshot_preview` and `draw_entry_preview`, and dispatches to `add_compendium_entry_to_selected_character` or `add_compendium_entry_to_selected_vault_character`.
- Existing headless UI tests set `app.selected_actor_id` after `open_compendium_browser` and assert on the exact button text `"Add to Character"`.

## Goals / Non-Goals

**Goals:**
- Let users switch target characters directly inside the Compendium Browser without closing the modal or mutating background sheet selection.
- Support both open campaigns (`Installed Packs` and `Campaign Snapshots`) and standalone Character Vault browsing outside a campaign.
- Keep target lists permission-safe, system-compatible, unambiguous when names collide, and resilient to deleted or invalidated targets.

**Non-Goals:**
- Mutating `selected_actor_id` or `local_vault_selected_id` when the user picks a target in the browser.
- Supporting offline lobby drafts or multi-target batch apply.
- Modifying `atelier-core`, `atelier-net`, SQLite schemas, or external pack schemas.

## Decisions

### 1. Browser-scoped target state (`None` means follow default)
Add two fields on `AtelierApp` next to `compendium_selected_key`:
- `compendium_browser_target_actor_id: Option<i64>`
- `compendium_browser_target_vault_id: Option<String>`

Reset both to `None` inside `open_compendium_browser` (and reset `compendium_browser_target_actor_id = None` on campaign open/close/leave if stale). Using `None` to mean "follow current editable `selected_actor_id` / compatible `local_vault_selected_id`, else first writable target" keeps opening behavior intuitive and preserves existing tests that mutate `selected_actor_id` after `open_compendium_browser`.

Alternative considered: copying `selected_actor_id` into a concrete field inside `open_compendium_browser`. Rejected because it breaks callers/tests that adjust `selected_actor_id` afterward and creates unnecessary stale-ID state.

### 2. Target list resolution and label disambiguation
- **Campaign mode (`has_campaign`)**: collect `(i64, String)` from `self.visible_actors().into_iter().filter(|a| self.can_edit_actor(a))`. Remote players naturally receive only actors passing `can_edit_actor`. Format base label as `"{name} (NPC)"` for `"npc"`, `"{name} (Monster)"` for `"monster"`, and `"{name}"` otherwise. If two or more entries share the exact same formatted label, append `" #{id}"` to colliding entries. Resolve active ID: `compendium_browser_target_actor_id` if present in list, else `self.selected_actor_id` if present, else first entry.
- **Vault mode (`!has_campaign && (self.local_vault_view_open || self.launcher_role.is_some())`)**: collect `(String, String)` from `self.character_vault.list_for_profile(&profile_id)` filtered to characters whose `system_id` is empty or matches the previewed entry's `system_id` (case-insensitive). Disambiguate duplicate names with edition label when distinct, else a short ID suffix. Resolve active ID: `compendium_browser_target_vault_id` if present, else `self.local_vault_selected_id` if present, else first entry.

### 3. Explicit target apply helpers
Refactor apply logic in `crates/atelier-app/src/main.rs`:
- Extract `add_compendium_entry_to_actor(&mut self, actor_id: i64, pack_id: &str, entry: &CompendiumEntry) -> bool`, validating the actor is in `self.visible_actors()` and passes `self.can_edit_actor(&actor)`. Keep `add_compendium_entry_to_selected_character` delegating to it.
- Extract `add_compendium_entry_to_vault_character(&mut self, local_id: &str, pack_id: &str, entry: &CompendiumEntry) -> bool`. Keep `add_compendium_entry_to_selected_vault_character` delegating to it.
- Replace `add_character_target: Option<(String, CompendiumEntry)>` inside `render_compendium_browser_modal` with `Option<(CompendiumApplyTarget, String, CompendiumEntry)>` where `CompendiumApplyTarget` is `CampaignActor(i64)` or `VaultCharacter(String)`.

### 4. Shared fused split button helper
Add optional `corner_radius(CornerRadius)` and `wrap_mode(egui::TextWrapMode)` builders to `theme::ThemedButton` (`crates/atelier-app/src/theme.rs`) and extract `render_compendium_target_apply_controls` used by both `draw_snapshot_preview` and `draw_entry_preview`:
- Render inside `ui.horizontal(|ui| ...)` with `item_spacing.x = 0.0` so the main button and arrow extension fuse flush with a 1 px subtle vertical seam divider painted along the shared edge.
- Left segment: `theme::primary_button(icons::PLUS, &format!("Add to {active_label}"))` with left-only `RADIUS_CONTROL` corners, `TextWrapMode::Truncate`, width capped to `(ui.available_width() - 26.0).clamp(96.0, 230.0)`, and hover text `"Apply to '<target_label>'"`.
- Right segment: `theme::primary_button(icons::CARET_DOWN, "")` with right-only `RADIUS_CONTROL` corners, `min_size(vec2(26.0, main_resp.rect.height()))`, and hover text `"Choose target character"`.
- Target list menu: attach `egui::Popup::menu(&arrow_resp)` with `RectAlign::BOTTOM_END`, `PopupCloseBehavior::CloseOnClick`, scrollable options using `selectable_label`, and `ctx.set_sublayer(parent_layer, ui.layer_id())` so reopened menus remain above `compendium_browser_modal_overlay`.
- Hide both segments whenever `!is_entry_applicable_to_character(entry)` or the resolved target list is empty.

## Risks / Trade-offs

- [Stale selected target after actor deletion or ownership revocation] → Live resolution checks membership in the current writable target list every frame and falls back automatically; `add_compendium_entry_to_actor` re-validates visibility and `can_edit_actor` before mutating.
- [Background sheet selection vs. browser target mismatch] → Intentional so users can distribute entries across characters without moving their drawer view; button tooltip explicitly names the target character.
- [Narrow modal width causing dropdown clipping] → Grouping button + truncated `150.0`-wide `ComboBox` inside `ui.horizontal` within `horizontal_wrapped` keeps both readable without overlapping `Spawn Monster`, `Add to Campaign`, or `Remove`.
