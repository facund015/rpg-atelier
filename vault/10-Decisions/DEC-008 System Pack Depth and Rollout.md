---
id: DEC-008
type: decision
status: decided
scripting_crate: proposed
tags:
  - decision
  - multi-system
  - architecture
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-002 System Pack Depth]]"
  - "[[REQ-001 Multi-System TTRPG Support]]"
  - "[[DEC-006 MVP v0.1 Scope]]"
---

# DEC-008: System Pack Depth and Rollout

## Choice
- **End Goal**: Support full **scripted rules engines** via data-driven system packs (declarative sheet/data schemas plus sandboxed scripting, e.g., `mlua` or `Rhai` proposed, for derived stats, roll mechanics, conditions, and automation).
- **Architectural Rule**: Keep the core engine strictly system-agnostic—never hardcode system rules into core Rust structs.
- **Implementation Order**:
  1. **D&D** first.
  2. **Cortex** second (validates non-d20 pack generality).
  3. **Pathfinder** third.

## Rationale
- Delivering one pack archetype at a time prevents overbuilding before real playtests while proving generality across diverse system structures.
