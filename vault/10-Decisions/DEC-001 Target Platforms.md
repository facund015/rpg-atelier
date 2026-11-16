---
id: DEC-001
type: decision
status: decided
tags:
  - decision
  - platform
related:
  - "[[_Decisions-MOC]]"
  - "[[REQ-003 Cross-Platform Native Clients]]"
  - "[[DEC-002 Core Language]]"
---

# DEC-001: Target Platforms

## Choice
Target **macOS ARM** (`aarch64-apple-darwin`), **Windows 11**, and **Linux** (`x86_64-unknown-linux-gnu`).

## Constraints
- Build native binaries per OS using CI runners (such as GitHub Actions matrix: `macos-latest`, `windows-latest`, `ubuntu-latest`).
- Avoid cross-compiling macOS ARM binaries from Windows or Linux due to Apple SDK and code-signing requirements.
