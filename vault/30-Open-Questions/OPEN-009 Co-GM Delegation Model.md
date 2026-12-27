---
id: OPEN-009
type: open-question
status: resolved
order: 9
tags:
  - open-question
  - p2p
  - authority
  - co-gm
  - networking
related:
  - "[[_Open-Questions-MOC]]"
  - "[[DEC-017 Co-GM Delegation in GM-Hosted Lobbies]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[DEC-010 Asset Sync and Caching]]"
  - "[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]"
---

# OPEN-009: Co-GM Delegation Model

## Question
How should Co-GM delegation work in GM-hosted P2P lobbies (GitHub issue #107), covering persistence across reconnects, access to player characters and offline draft conflicts, new image asset uploads, and strict Host-only boundaries?

## Resolution
Resolved into [[DEC-017 Co-GM Delegation in GM-Hosted Lobbies]]:
- **Campaign-persisted promotion by peer ID**: Store delegated Co-GM peer IDs (`EndpointId`), last-known nickname, and grant timestamp in the campaign SQLite database (`co_gms` table, schema v16). Promoted Co-GMs automatically resume Co-GM permissions when reconnecting with the same persistent profile key until explicitly revoked by the Host. New or unlisted peers always join as standard Players.
- **Full GM actor and encounter parity**: Promoted Co-GMs receive full GM-level campaign visibility (hidden tokens, exact token HP bars, all actors, unsanitized initiative, full GM opposition queue, and pending offline draft conflicts) and may manage scenes, placed maps, the campaign map library, tokens, monsters/NPCs/PCs (create, edit including `gm_only`, reassign owner, delete, grant currency), offline draft conflict resolution, initiative tracker, GM opposition queue, and non-derived compendium snapshots.
- **Co-GM battlemap and token portrait uploads**: Promoted Co-GMs can import and upload battlemap image files (`<= 32 MiB`) and token portrait images (`<= 5 MiB`) to the Host over a dedicated multiplexed QUIC bidirectional stream on the existing peer `Connection`.
- **Strict Host-only boundaries**: Only the Host retains the SQLite campaign database file lifecycle, `host_secret_key`, lobby Start/Stop and Lobby ID controls, Co-GM Promote/Revoke (for both live and offline saved Co-GMs), and the campaign D&D Beyond link (`ddb_campaign_id`). A Co-GM cannot promote or revoke any peer (including themselves) and cannot access Host D&D Beyond credentials or trigger outbound D&D Beyond writes for another peer's strictly owned character.

## Tracking
- GitHub issue: #107
