---
id: DEC-002
type: decision
status: decided
tags:
  - decision
  - language
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-001 Target Platforms]]"
  - "[[DEC-003 Rendering Strategy]]"
---

# DEC-002: Core Language

## Choice
Use **Rust** across the application core, networking, and native UI.

## Rationale
- Memory safety and predictable performance.
- Single compiled native binary per target OS.
- Clean workspace split (`core`, `net`, `app`) across all platforms.
