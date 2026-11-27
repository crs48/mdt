# Filesystem authority

The signed Markdown library, media, and private versioned records must retain every durable local data item. SQLite is a query projection that may be discarded. Private credentials remain in the OS credential store; public exports never contain account credentials or address books.

- [x] Audit database-only state: social relationships/jobs, private contacts, discovery preferences/matches/cursors.
- [x] Add a reusable private file-backed transaction store with explicit collections, bounded records, checksums and rebuildable SQLite projections.
- [x] Migrate each legacy database once, preserve existing state and route every subsequent mutation through durable files.
- [x] Preserve core file authority when an indexed signed post has been removed or altered.
- [x] Expose complete rebuild/recovery through the agent CLI and app bridge.
- [x] Verify recovery after deleting all local SQLite indexes, interrupted writes, corrupt caches and changed/missing source files.
- [x] Document authoritative paths, disposable caches, credential boundaries and filesystem edit semantics.
- [x] Run relevant tests, CLI integration, builds and commit completed work.

```mermaid
flowchart LR
  Commands[App / CLI commands] --> Validation[Validate domain changes]
  Validation --> Files[Signed Markdown + private JSON transactions]
  Files --> Projection[Disposable SQLite projections]
  Projection --> Views[Feeds / graph / contacts / discovery views]
  Files --> Recovery[Rebuild without databases]
  Recovery --> Projection
```

The public tracker is a cache of expiring signed peer/provider records and public posts held authoritatively by participating libraries. It does not define identity or authorship. Rebuilding local data does not contact providers, publish posts, or replay uncertain external sends.
