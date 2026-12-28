# Contributing to RPG Atelier

Thank you for your interest in contributing to RPG Atelier. Please follow the guidelines below so pull requests stay focused, safe, and easy to review.

## License

RPG Atelier is licensed under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`). By submitting a contribution, you agree that it is intentionally submitted for inclusion under `AGPL-3.0-or-later` unless you explicitly state otherwise.

## Strict Legal and IP Hygiene (Required)

For legal reasons, **never** add, copy, summarize, or link to:

- Copyrighted tabletop RPG rules text, mechanics explanations, or SRD/compendium content.
- Copyrighted adventure, campaign, or setting names.
- External rules-reference websites or proprietary data dumps.

Mentions of system identifiers (such as `dnd5e`, `cortex`, or `pathfinder`) are allowed only to identify architecture or pack schemas. Always use synthetic placeholder names (for example, `"Example Class"`, `"Test Spell"`, `"Synthetic Item"`) in tests, fixtures, examples, and documentation. External compendium packs belong outside this repository; see [`schemas/README.md`](schemas/README.md).

## Architectural Constraints

Changes must preserve the project's core constraints (see [`vault/00-Home.md`](vault/00-Home.md)):

- **Rust workspace** (`atelier-core`, `atelier-net`, `atelier-app`).
- **Native OS GPU rendering** via `eframe` and `wgpu`. Do not embed a WebView runtime into the main VTT window. (The only exception is the opt-in, short-lived sign-in WebView subprocess documented in `DEC-014`.)
- **Cloudless, local-first storage**. Campaign state, assets, and character vaults are stored locally and hosted directly from the GM's desktop client over P2P (`iroh`).
- **Cross-platform support** targeting macOS ARM (`aarch64-apple-darwin`), Windows 11 (`x86_64-pc-windows-msvc`), and Linux (`x86_64-unknown-linux-gnu`).

## Development Workflow

1. Check [`vault/00-Home.md`](vault/00-Home.md) for current architecture decisions and requirements.
2. For new features or behavior changes, create or update a specification under `openspec/` before or alongside implementation. Keep `openspec/specs/` in sync with any delta specs.
3. Work on a dedicated branch created from `main`. Do not push directly to `main`.
4. Keep changes minimal, scoped to the task, and free of unrelated formatting churn.
5. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit subjects (for example, `feat(app): ...`, `fix(core): ...`, `docs: ...`, `chore: ...`).

## Required Checks Before Opening a PR

Run these checks locally and ensure they pass with zero warnings:

```bash
RUSTFLAGS="-D warnings" cargo test --workspace
RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features
```

If you added or modified specs under `openspec/`, also run:

```bash
openspec validate --specs
```

## Security and Secret Hygiene

- Never commit API tokens, session cookies, credentials, `.env` files, `.sqlite` campaign databases, or absolute local machine paths (such as `/Users/<name>/...`).
- Do not log or print secrets or user session tokens in runtime output, errors, or tests.
- Report security vulnerabilities privately via **GitHub Security Advisories** rather than opening a public issue.
