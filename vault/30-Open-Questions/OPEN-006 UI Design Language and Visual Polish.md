---
id: OPEN-006
type: open-question
status: open
order: 6
tags:
  - open-question
  - ui
  - design-language
related:
  - "[[_Open-Questions-MOC]]"
  - "[[DEC-003 Rendering Strategy]]"
  - "[[DEC-006 MVP v0.1 Scope]]"
---

# OPEN-006: UI Design Language and Visual Polish

## Question
Which visual design language, typography, color palette, iconography, and layout polish should define the RPG Atelier UI once core v0.1 functionality is complete?

## Context & Timing
- Current `egui` UI is intentionally bare-bones to validate core mechanics first.
- **Deferred until after core v0.1 functionality** (such as `iroh` P2P lobby/sync) is finished.

## Topics to Investigate
- Cohesive theme & palette (dark slate tabletop vs warm parchment/atelier aesthetic, contrast, spacing tokens).
- Custom `egui` styling, typography (bundled readable UI + monospace fonts), and vector/SVG icons instead of plain text buttons.
- Floating/collapsible HUD polish, crisp token/ruler overlays, and campaign launcher screen.
