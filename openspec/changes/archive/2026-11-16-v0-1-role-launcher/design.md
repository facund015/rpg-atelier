# Design

## Context

`AtelierApp::render_launcher` (`crates/atelier-app/src/main.rs`) currently draws `Active Profile`, `Campaign Workspace`, `Join P2P Session`, `Saved Campaigns`, and `Saved Lobbies` in a single Launcher screen. See `proposal.md` for motivation.

## Goals / Non-Goals

**Goals:**
- Introduce an explicit in-memory `Option<LauncherRole>` (`Gm` | `Player`) initialized to `None` on app startup so users explicitly pick a role on launch without touching disk persistence or networking.
- Keep GM and Player/Co-GM Launcher layouts uncluttered and single-purpose, reusing existing `render_active_profile_bar`, campaign cards, and lobby cards.
- Preserve clear navigation back to the role selector (`Change Role`) from either role's Launcher header.

**Non-Goals:**
- Implementing live Co-GM permissions or role delegation in `atelier-net` (explicitly deferred; UI displays informational copy that Co-GM support is planned for a future release).
- Persisting the selected Launcher role across restarts (startup always offers the `GM` vs `Player / Co-GM` choice per request).

## Decisions

1. **In-memory `Option<LauncherRole>` state on `AtelierApp`**
   - *Choice*: Add `enum LauncherRole { Gm, Player }` and `launcher_role: Option<LauncherRole>` defaulting to `None`. Selecting `GM` sets `Some(LauncherRole::Gm)` (`profile_modal_open = false`); selecting `Player / Co-GM` sets `Some(LauncherRole::Player)`. Clicking `Change Role` clears `launcher_role = None` and closes any open `profile_modal_open` / `profile_id_popup` (and is disabled or cancels safely if a join attempt is not active; if `!is_joining_lobby()`, returns cleanly).
   - *Rationale*: Zero disk state or migrations, cleanly satisfies both "when the app first opens" and "go back and change roles".
   - *Alternative considered*: Persisting last role in a JSON preferences file — rejected because the user explicitly requested choosing `GM` vs `Player/CO-GM` when the app first opens.

2. **Modals & session return transitions**
   - *Choice*: On `User Profiles` modal, gate rendering (`if self.snapshot.is_none() && self.profile_modal_open && self.launcher_role == Some(LauncherRole::Player)`). When creating/opening a campaign (`create_campaign` / `open_campaign_at`), ensure `launcher_role = Some(LauncherRole::Gm)`; when entering a remote lobby (`NetEvent::ClientConnected`), ensure `launcher_role = Some(LauncherRole::Player)` so `Main Menu` / `Leave` returns straight to that role's clean Launcher view, where `Change Role` lets them switch.
   - *Rationale*: Prevents a user returning from a GM campaign from being forced through the role picker again, while still offering one-click `Change Role`.

## Risks / Trade-offs

- **Attempted role switch while P2P join is connecting** → Disable or guard `Change Role` while `self.is_joining_lobby()` is true (or label tooltip `"Waiting for connection..."`) so an in-flight dial never surprises the user by opening a session right after switching to GM.
