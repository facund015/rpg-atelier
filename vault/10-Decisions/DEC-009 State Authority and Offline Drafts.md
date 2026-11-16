---
id: DEC-009
type: decision
status: decided
tags:
  - decision
  - sync
  - authority
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-003 State Authority and Offline Edits]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[REQ-002 GM-Hosted Desktop Lobby]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
---

# DEC-009: State Authority and Offline Drafts

## Choice
- **Live Authority**: GM client holds the canonical campaign state (`SQLite`).
- **Offline Player Drafts**: Players may edit their local cached copy **only for characters owned by/assigned to them** while the GM lobby is offline.
- **Conflict Resolution**: On reconnect, the player client submits changes against its last synced base revision (`base_rev`); if a conflict exists, the **GM reviews and resolves** (accept, merge, or reject) the proposed draft.

## Constraints
- Offline drafts never mutate shared world state, maps, tokens, or other players' sheets.
- Server/GM enforces ownership checks before applying any player diff.
