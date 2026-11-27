# Metadata-derived library and immutable revisions

Signed documents and content-addressed media are the content records. File names, folder placement, revision indexes and SQLite are rebuildable views. Private journals retain publication permission and local state, never inferred from file placement.

- [x] Add signed v2 revision metadata while preserving every v1 signature.
- [x] Derive account/root/revision paths without dates or visibility; scan arbitrary Markdown/MDT filenames and retain legacy paths.
- [x] Validate revision ancestry, handle missing parents and branches, and rebuild derived indexes independently of arrival order.
- [x] Add idempotent revisions and history to the CLI/API; support flat/nested collection import, export and organization.
- [x] Present edits/history/conflicts in the monochrome app and verify v2 signatures on the public web reader.
- [x] Test flat round trips, media, lost indexes, legacy migration, out-of-order peers, unauthorized revisions and concurrent branches.
- [x] Document the protocol/layout and run Rust, CLI, frontend, mobile compile and desktop build checks.

```mermaid
flowchart LR
  Flat[Unordered signed files + media] --> Verify[Verify signature and media hashes]
  Verify --> Paths[Derive author / root / revision paths]
  Verify --> Graph[Validate signed ancestry]
  Paths --> Library[Organized library view]
  Graph --> Cache[Rebuildable SQLite index]
  Private[Private publication records] --> Cache
  Cache --> UI[Latest versions / branches / history]
```

Originals have no revision field and identify themselves as their root. Revisions name a root and one to eight unique sorted parents. Same-author, same-root ancestry is required before a revision can supersede anything. Missing ancestry remains pending; invalid ancestry never hides legitimate content. Full snapshots keep individual revisions portable. Cross-platform social edits are not implied by editing MDT history.

## Validation — 2026-11-27

- Rust all-feature tests passed for core, API, network, social, tracker and Vibe; targeted revision/collection tests also verify that sharing a revision cannot publish private ancestors implicitly.
- Workspace Clippy passed with all targets/features and warnings denied; Rust formatting and TypeScript checks passed.
- Actual CLI integration passed through a running daemon: edits, branches, merges, editable drafts, idempotency, arbitrary flat filenames, adjacent media and reconstruction after deleting all four SQLite indexes.
- Browser verification accepted legacy v1 and new v2 signatures and rejected body, ancestry and signature tampering.
- Desktop and public web frontend builds passed. The macOS debug app bundle built; the shared Rust app compiled for the iOS simulator target.
- An isolated native app served authenticated history, version reads and a branch merge through the same API used by the UI. Visual interaction remains unverified because the Mac was locked. No physical mobile test was performed.

Existing signed files remain unchanged until explicitly organized, and organization retains old copies. New v2 posts require upgraded peers/trackers; hosted services were not deployed by this change. Per-profile scan/storage limits still apply; this work does not establish billion-peer performance.
