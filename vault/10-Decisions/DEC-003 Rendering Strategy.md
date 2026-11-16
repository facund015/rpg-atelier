---
id: DEC-003
type: decision
status: decided
crate_status: proposed
tags:
  - decision
  - rendering
  - ui
related:
  - "[[_Decisions-MOC]]"
  - "[[REQ-004 Zero WebView Native GPU Rendering]]"
  - "[[DEC-002 Core Language]]"
  - "[[OPEN-001 MVP v0.1 Scope]]"
---

# DEC-003: Rendering Strategy

## Choice
- **Decided**: Native OS GPU rendering without any WebView.
- **Proposed UI stack**: `egui` via `eframe` + `wgpu` (plus `egui_dock` for panels).
- **Alternatives**: `Iced` (`wgpu`), `Slint`, `Bevy + bevy_egui`.

## Rejected
- WebView-based frameworks (`Tauri`, `Electron`, `Dioxus` WebView) per user requirement.

## Rationale
- `egui` + `wgpu` draws natively via Metal (macOS), DirectX 12 (Windows 11), and Vulkan (Linux).
- Immediate-mode UI accelerates dynamic, schema-driven multi-system character sheets and custom 2D battlemap canvases.
