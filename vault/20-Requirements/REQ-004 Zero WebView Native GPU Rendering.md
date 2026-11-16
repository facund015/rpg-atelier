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
---

# REQ-004: Zero WebView Native GPU Rendering

## Description
The desktop app must not rely on a WebView or browser runtime; rendering must use each OS's native GPU backend directly.
