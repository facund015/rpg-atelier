# Tasks

## 1. Policy Review and Spec Synchronization

- [x] 1.1 Review `DEC-014`, amended `DEC-003`/`DEC-013`/`REQ-004`, `GEMINI.md`, `openspec/config.yaml`, and both delta specs in `openspec/changes/ddb-auth-and-webview-policy/specs/`, confirming no personal IDs, tokens, or rules prose appear.
- [x] 1.2 Sync `specs/desktop-shell/spec.md` and `specs/dndbeyond-importer/spec.md` deltas into `openspec/specs/` using `openspec-sync-specs` (or during archive) and verify both living spec files match the reviewed wording.

## 2. Validation

- [x] 2.1 Run `openspec validate "ddb-auth-and-webview-policy"` and verify validation passes with zero errors.
- [x] 2.2 Run `openspec validate --specs` (after syncing) and verify all living specs remain valid.

## Workflow follow-up

- Archive `ddb-auth-and-webview-policy` after review and sync are complete (`openspec-archive-change`).
- Update `vault/00-Home.md` to clear the active OpenSpec change notice and begin Phase 1 in its own OpenSpec change and branch.
