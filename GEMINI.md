# GEMINI.md — Project Instructions (`rpg-atelier`)

Read this file at the start of every session.

## Session Startup
- On every new session, after every `/compact`, and after every `/clear`, run `/caveman` and `/ponytail` (load and follow the `caveman` and `ponytail` skills).

## Project Summary
- **Product**: Cross-platform, cloudless Virtual Tabletop (VTT) supporting multiple TTRPG systems (D&D, Cortex, Pathfinder, etc.), hosted directly from the GM's desktop client.
- **Hard Constraints**: Rust, native OS GPU rendering (no WebView for VTT rendering; temporary on-demand sign-in WebView subprocess permitted per DEC-014), cloudless campaign storage, targeting macOS ARM (`aarch64-apple-darwin`), Windows 11, and Linux.

## Source of Truth (`vault/`)
- The `vault/` directory is an **Obsidian.md vault** and the canonical source of truth for all project decisions, requirements, and open design questions.
- **Start every session** by reading `vault/00-Home.md` to check the current project phase and active open questions.
- **Efficient lookup**: Use `rg` across `vault/` YAML frontmatter (`id:`, `status:`, `type:`) and read only the relevant atomic notes rather than loading the entire vault.

## Obsidian Vault Rules (Permanent)
1. **Atomic notes**: Keep one decision (`DEC-NNN`), requirement (`REQ-NNN`), or open question (`OPEN-NNN`) per file inside its numbered folder (`10-Decisions/`, `20-Requirements/`, `30-Open-Questions/`).
2. **YAML frontmatter**: Every note must start with valid YAML frontmatter containing `id`, `type`, `status`, `tags`, and `related` (or domain-specific link fields).
3. **Obsidian relations**: Link related notes using `[[Note Title]]` wikilinks. Always double-quote wikilinks inside YAML lists (e.g., `- "[[DEC-001 Target Platforms]]"`) so YAML parsers do not treat `[[` as nested arrays.
4. **Keep MOCs current**: Whenever a note is added, renamed, or changes `status`, update `vault/00-Home.md` and the corresponding folder `_*-MOC.md`.
5. **Status discipline**: Distinguish `decided`, `proposed`, `superseded`, and `open` accurately. Never present a `proposed` crate or pattern as `decided` until the user explicitly confirms it.
6. **File naming**: Keep filenames unique across the entire vault and prefixed with their stable ID (e.g., `DEC-001 Target Platforms.md`) so Obsidian's shortest-path wikilinks resolve unambiguously.
7. **Templates**: Follow the templates in `vault/90-Templates/` when creating new notes.

## Feature Specification Workflow (OpenSpec)
- **Use OpenSpec for every feature implementation**: Create and work from change proposals and living specs under `openspec/` (`openspec/specs/`, `openspec/changes/`) using the installed `.agents/skills/openspec-*` skills (`openspec-explore`, `openspec-propose`, `openspec-apply-change`, `openspec-update-change`, `openspec-sync-specs`, `openspec-archive-change`).
- **Vault vs OpenSpec boundary**: `vault/` tracks high-level product/architecture decisions (`DEC-NNN`), requirements (`REQ-NNN`), and open design questions (`OPEN-NNN`); `openspec/` tracks per-feature proposals, specs, design, and implementation tasks. Keep both synchronized without duplicating full specs across them.

## Repository & Git Considerations
- Keep design/feature work on dedicated branches (never commit directly to `main` unless asked).
- Note that Obsidian creates `.obsidian/` when opened; user-local workspace state (`.obsidian/workspace*.json`) should be ignored once `.gitignore` is added.
- Write all persisted files (`GEMINI.md`, `vault/`, code, comments, commits) in clear standard prose/Markdown.

## Legal & IP Hygiene (Permanent)
- **No System Rules or Content in Repository**: Due to legal reasons, **NEVER** write, copy, summarize, or store any TTRPG system rules, mechanics explanations, SRD/compendium content, or rules-reference notes/URLs anywhere in this repository (`GEMINI.md`, `vault/`, `openspec/`, code comments, tests, or docs).
- **Mentions Only**: Naming target systems/pack identifiers (e.g., `D&D`, `Cortex`, `Pathfinder`) is permitted solely to identify architecture or pack IDs; never include explanations of how those systems' rules work or copyrighted adventure/setting names in fixtures or documentation.
