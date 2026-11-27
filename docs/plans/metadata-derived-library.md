# Metadata-derived library and immutable revisions

Signed documents and content-addressed media are the public records. File names, folder placement, revision indexes and SQLite are rebuildable views. Private journals retain publication permission and local state, never inferred from file placement.

- [x] Add signed v2 revision metadata while preserving every v1 signature.
- [x] Derive account/root/revision paths without dates or visibility; scan arbitrary Markdown/MDT filenames and retain legacy paths.
- [x] Validate revision ancestry, handle missing parents and branches, and rebuild derived indexes independently of arrival order.
- [x] Add idempotent revisions and history to the CLI/API; support flat/nested collection import, export and organization.
- [x] Present edits/history/conflicts in the monochrome app and verify v2 signatures on the public web reader.
- [ ] Test flat round trips, media, lost indexes, legacy migration, out-of-order peers, unauthorized revisions and concurrent branches.
- [ ] Document the protocol/layout and run Rust, CLI, frontend, mobile compile and desktop build checks.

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
