# Spec Delta

## ADDED Requirements

### Requirement: Provide a Main Menu D&D Beyond Account Manager and per-role account switcher
When D&D Beyond auth is enabled, the Main Menu top bar SHALL include a `D&D Beyond` button beside Settings gear (without changing bar height) opening a dimmed, scrollable Account Manager modal (`Order::Foreground`). In-role cards, Profile Manager, Import modal, and active sessions SHALL offer an account switcher, scope-only `Disconnect`, and `+ Add Account`.

#### Scenario: Managing saved accounts from the Main Menu top bar without shifting layout
- **WHEN** a user opens the Main Menu Launcher, clicks `D&D Beyond` beside the Settings gear, adds or renames an account, and inspects which roles/profiles use it
- **THEN** the Main Menu top bar keeps the exact same height as the role header bar, the Account Manager modal dims the background and scrolls cleanly, displays `Used by:` references for GM and local profiles alongside `Verify`, `Rename`, `Sign Out & Remove`, and `+ Add Account` (with collapsed cookie-paste fallback and macOS passkey hint), and closes on `Escape`, `Close`, or outside click without closing prematurely during nested popups

#### Scenario: Selecting and switching signed-in accounts inside roles, modals, and active sessions
- **WHEN** a user opens the D&D Beyond Account card or modal inside GM mode, Player/Co-GM mode, the Profile Manager modal, the D&D Beyond Import modal, or an active tabletop session
- **THEN** the user can select any already signed-in account from a dropdown (without dropdown occlusion or accidental modal dismissal), switch between accounts on the fly, disconnect only the current role/profile without signing out other scopes, or sign in a new account auto-bound to that role/profile
