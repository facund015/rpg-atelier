---
id: DEC-007
type: decision
status: decided
tags:
  - decision
  - workflow
  - openspec
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-006 MVP v0.1 Scope]]"
---

# DEC-007: Feature Specification Workflow (OpenSpec)

## Choice
Use **OpenSpec** (`@fission-ai/openspec`, schema `spec-driven`) for all feature implementations, initialized with Antigravity skills under `.agents/skills/openspec-*` and artifacts under `openspec/`.

## Boundary with `vault/`
- `vault/` holds cross-cutting architectural decisions (`DEC-NNN`), product requirements (`REQ-NNN`), and open design questions (`OPEN-NNN`).
- `openspec/` holds feature-level proposals, capability specs, technical designs, and implementation task checklists.
- See `../GEMINI.md` and `../openspec/config.yaml`.
