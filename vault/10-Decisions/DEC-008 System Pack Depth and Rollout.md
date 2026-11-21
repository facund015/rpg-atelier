---
id: DEC-008
type: decision
status: decided
scripting_crate: decided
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
- **End Goal**: Support full **scripted rules engines** via data-driven system packs (declarative sheet/data schemas plus sandboxed scripting with **`rhai`**, selected for pure-Rust portability across Windows 11, macOS ARM, and Linux with built-in execution limits) for derived stats and roll formulas.
- **Architectural Rule**: Keep the core engine strictly system-agnostic—never hardcode system rules into core Rust structs.
- **Implementation Order** (all starter archetypes implemented):
  1. **D&D** (`"dnd5e"`) — implemented; supports `5e (2014)` and `5.5e (2024)` editions via declarative `setup` presets inside the single `"dnd5e"` pack (matching `"cortex"` and `"pathfinder"`).
  2. **Cortex** (`"cortex"`) — implemented (validates non-d20 pack generality and modular setup).
  3. **Pathfinder** (`"pathfinder"`) — implemented (validates five-tier proficiency, MAP, and four-degree resolution).

## Rationale
- Delivering one pack archetype at a time prevents overbuilding before real playtests while proving generality across diverse system structures.
