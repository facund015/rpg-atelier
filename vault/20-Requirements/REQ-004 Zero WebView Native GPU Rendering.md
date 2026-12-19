---
id: REQ-004
type: requirement
status: decided
priority: core
tags:
  - requirement
  - rendering
related:
  - "[[_Requirements-MOC]]"
  - "[[DEC-003 Rendering Strategy]]"
  - "[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]"
---

# REQ-004: Zero WebView Native GPU Rendering

## Description
The desktop app must not rely on a WebView or browser runtime; rendering must use each OS's native GPU backend directly. Scoped exception: an optional, short-lived, on-demand native OS WebView subprocess is permitted strictly for third-party sign-in ([[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]), keeping the main VTT process free of any embedded WebView.
