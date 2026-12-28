---
id: DEC-011
type: decision
status: decided
tags:
  - decision
  - licensing
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-005 Open-Source License]]"
  - "[[DEC-005 Distribution and Monetization]]"
---

# DEC-011: Open-Source License

## Choice
License the codebase under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`).

## Rationale
- Prevents closed-source desktop forks and closed hosted/SaaS wrappers around `rpg-atelier` (`Cargo.toml`: `license = "AGPL-3.0-or-later"`).
- User-imported external JSON compendium packs remain separate data files.
- Updated from the earlier `MIT OR Apache-2.0` decision prior to public release.
