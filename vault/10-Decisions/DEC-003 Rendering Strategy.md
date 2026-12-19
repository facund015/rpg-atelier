---
id: DEC-003
type: decision
status: decided
crate_status: decided
tags:
  - decision
  - rendering
  - ui
related:
  - "[[_Decisions-MOC]]"
  - "[[REQ-004 Zero WebView Native GPU Rendering]]"
  - "[[DEC-002 Core Language]]"
  - "[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]"
  - "[[OPEN-001 MVP v0.1 Scope]]"
---

# DEC-003: Rendering Strategy

## Choice
- **Decided**: Native OS GPU rendering without any WebView using **`eframe` (`egui` + `wgpu`)**.
- **Scoped exception (sign-in only)**: A temporary, on-demand, feature-gated native OS WebView subprocess is permitted strictly for third-party sign-in per [[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]. The main VTT, Launcher, battlemap canvas, HUD, drawers, and character sheets remain 100% `eframe` + `wgpu` with no embedded WebView.
- **Deferred (v0.1 simplicity)**: `egui_dock` (use simple side panels and canvas in v0.1).
- **Alternatives considered**: `Iced` (`wgpu`), `Slint`, `Bevy + bevy_egui`.

## Rejected
- WebView-based frameworks (`Tauri`, `Electron`, `Dioxus` WebView) per user requirement.

## Rationale
- `egui` + `wgpu` draws natively via Metal (macOS), DirectX 12 (Windows 11), and Vulkan (Linux).
- Immediate-mode UI accelerates dynamic, schema-driven multi-system character sheets and custom 2D battlemap canvases.
