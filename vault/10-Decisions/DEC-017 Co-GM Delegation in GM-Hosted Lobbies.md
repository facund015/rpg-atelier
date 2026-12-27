---
id: DEC-017
type: decision
status: decided
tags:
  - decision
  - p2p
  - authority
  - co-gm
  - networking
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-009 Co-GM Delegation Model]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[DEC-010 Asset Sync and Caching]]"
  - "[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]"
  - "[[REQ-002 GM-Hosted Desktop Lobby]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
---

# DEC-017: Co-GM Delegation in GM-Hosted Lobbies

## Choice
- **Campaign-persisted Co-GM roster**: Persist Host-granted Co-GM peer IDs (`EndpointId`), last-known nickname, and `granted_at` timestamp in campaign SQLite schema v16 (`co_gms` table). Promoted Co-GMs resume Co-GM permissions automatically on reconnect until revoked by the Host; unlisted peers always join as standard Players.
- **Full GM gameplay, actor, and conflict parity**: Promoted Co-GMs receive full GM visibility (hidden tokens, exact HP bars, all actors, unsanitized initiative, full GM opposition queue, pending offline draft conflicts) and send authorized `ClientRequest::GmAction` mutations routed through the Host to manage scenes, placed maps, the campaign map library, tokens, all actors (create, edit including `gm_only`, reassign owner, delete, grant currency), offline draft conflict resolution, initiative, GM opposition, and non-derived compendium snapshots.
- **Client-to-Host asset uploads**: Promoted Co-GMs may upload new battlemap images (`<= 32 MiB`) and token portraits (`<= 5 MiB`) over a dedicated multiplexed QUIC bidirectional stream on the existing peer `Connection`. The Host validates `is_co_gm` before reading the payload and again before applying, verifies the BLAKE3 hash, decodes/normalizes via `prepare_map_image` or `prepare_token_image`, stores the asset in campaign SQLite, publishes it via `iroh-blobs`, and broadcasts the resulting update.
- **Strict Host-only boundaries**: Campaign SQLite storage ownership/lifecycle, `host_secret_key`, lobby Start/Stop and Lobby ID, Co-GM Promote/Revoke (live and offline saved Co-GMs), and the campaign D&D Beyond link (`ddb_campaign_id`) stay strictly on the Host. Co-GMs never receive `host_secret_key`, the `co_gms` table, or Host D&D Beyond credentials, cannot promote/revoke any peer (including themselves), and cannot trigger outbound D&D Beyond write-backs for another peer's strictly owned character.
- **Immediate enforcement and live resync**: Promoting or revoking a connected peer immediately updates `PeerListUpdated`, pushes a role-appropriate `SnapshotReplaced` and `DraftConflictsUpdated` frame, closes any open GM popups/selections on revocation, and blocks further GM-scoped requests server-side immediately.

## Rationale
- Reuses the existing GM-authoritative `iroh` star topology ([[DEC-004 Hosting and Networking]], [[DEC-009 State Authority and Offline Drafts]]) without introducing cloud infrastructure, split-brain databases, or host key sharing.
- Campaign-persisted peer IDs match the persistent profile identity model already used by `saved_lobbies` and actor ownership, avoiding tedious re-promotion every session.
- Full GM gameplay/actor/conflict parity lets trusted Co-GMs genuinely co-run sessions and prep encounters while preserving single-Host ownership of the campaign file, role roster, and external account links.
- Pushing image uploads over a multiplexed bi-stream on the existing authenticated QUIC `Connection` avoids NAT traversal issues from reverse client-side blob hosting and prevents head-of-line blocking on the control stream.

## Rejected
- **Session-only (ephemeral) promotion**: Rejected because trusted Co-GMs would lose their role on every disconnect or campaign restart.
- **Monsters/NPCs-only Co-GM access**: Rejected because Co-GMs need full parity to help manage PCs, ownership assignments, and offline draft conflicts during live sessions.
- **Host-only battlemap image uploads**: Rejected because Co-GMs need to contribute new battlemaps and token portraits directly during prep and live play.
- **Reverse `iroh-blobs` pull from Co-GM client**: Rejected because it would require inbound connectivity/NAT traversal back to the Co-GM peer, unlike streaming over the already-established `Connection`.
