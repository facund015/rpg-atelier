---
id: DEC-010
type: decision
status: decided
peer_seeding: proposed
tags:
  - decision
  - assets
  - networking
  - caching
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-004 P2P Asset Sync and Caching]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
---

# DEC-010: Asset Sync and Caching (Smart P2P)

## Choice
Use **Smart P2P asset sync**:
- **Import Optimization**: Offer optional WebP conversion and dimension/size limits on asset import to keep transfer sizes practical.
- **Content-Addressed Deduplication**: Identify assets by content hash (e.g., BLAKE3 via `iroh-blobs`) so unchanged assets never re-transfer across sessions.
- **Active-Scene Priority**: Sync the active scene's map and visible tokens first; lazy-load or low-priority prefetch inactive scenes.
- **Bounded Player Cache**: Store downloaded assets locally on player machines under a configurable LRU disk cache cap.
- **Peer Seeding (`proposed`)**: Allow connected session players to serve GM-verified hashes to each other to reduce GM upload bottleneck.
