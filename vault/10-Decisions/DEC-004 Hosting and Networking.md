---
id: DEC-004
type: decision
status: decided
crate_status: proposed
tags:
  - decision
  - networking
  - p2p
related:
  - "[[_Decisions-MOC]]"
  - "[[REQ-002 GM-Hosted Desktop Lobby]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
  - "[[OPEN-003 State Authority and Offline Edits]]"
  - "[[OPEN-004 P2P Asset Sync and Caching]]"
---

# DEC-004: Hosting and Networking

## Choice
- **Decided**: Cloudless architecture where the GM hosts the lobby and campaign directly from their desktop client.
- **Proposed transport**: `iroh` (pure-Rust QUIC P2P with public-key invite tickets and NAT hole-punching) plus `iroh-blobs` for asset sync.
- **Alternative**: Embedded `quinn` or WebSocket server over LAN or Tailscale.

## Rationale
- Eliminates central campaign servers and cloud hosting costs.
- Handles home router NAT traversal without forcing players to configure port forwarding.
- Encrypted relays only forward opaque packets if direct UDP hole-punching fails.
