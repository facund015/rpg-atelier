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
- **Architectural Rule**: Keep the core engine strictly system-agnostic—never hardcode D&D rules into core Rust structs.
- **Implementation Order**:
  1. **D&D** first (d20 + modifiers, advantage/disadvantage, basic sheet & checks).
  2. **Cortex** second (dice pools, hitches, effect die—validates non-d20 generality).
  3. **Pathfinder** third (degrees of success, typed modifier stacking, condition automation).

## Rationale
- Delivering one system at a time prevents overbuilding before real playtests while proving generality across diverse dice/rule models.
