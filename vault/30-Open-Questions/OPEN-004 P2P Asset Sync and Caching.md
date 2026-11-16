---
id: OPEN-004
type: open-question
status: resolved
order: 4
tags:
  - open-question
  - assets
  - networking
related:
  - "[[_Open-Questions-MOC]]"
  - "[[DEC-010 Asset Sync and Caching]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
---

# OPEN-004: P2P Asset Sync and Caching

## Question
How should large battlemaps, tokens, and audio files be transferred and cached across players without saturating the GM's upload bandwidth?

## Resolution
Resolved in [[DEC-010 Asset Sync and Caching]]: **Smart P2P sync** (optional import optimization, content-addressed deduplication, active-scene priority, and bounded LRU local cache).
