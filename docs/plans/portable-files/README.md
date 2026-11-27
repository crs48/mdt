# Portable MDT files

Implement the accepted first rollout of the [file proposal](../../explorations/0001_[_]_PORTABLE_MDT_FILE_FORMAT_AND_REBUILDABLE_FILESYSTEM.md): preserve the deployed v1 signing protocol and JSON front matter, make retained documents portable and durable, and make the core SQLite database rebuildable. Folder name inferred from this scope.

## Current state and goal

`mdt-core::Document` already signs/verifies Markdown and attachment manifests. `Store` currently owns posts and private publication state in `mdt.sqlite`; `Catalog` supplies read-only queries. CLI and desktop share these components. Existing media storage verifies hashes. Implement the file lifecycle in this shared core so UI, peers, imports, and agents use the same authority.

The signed protocol remains `mdt.post.v1`. Arbitrary YAML, delegated identity/key recovery, signed edits/tombstones, and historical provider evidence require independently versioned specifications. These are not prerequisites for portable v1 files. `.md` is canonical; `.mdt` is an accepted filename for the same bytes.

```mermaid
flowchart LR
 Draft[Draft / ready outbox] --> Publish[Existing publish API]
 Publish --> Files[Signed post.md + adjacent media]
 Publish --> Journal[Private durable mutation journal]
 Files --> Rebuild[Verify and rebuild]
 Journal --> Rebuild
 Rebuild --> DB[Disposable SQLite projection]
 DB --> UI[App / queries / peer serving]
 Files <--> Bundle[Bounded ZIP bundle]
```

## Steps

1. [Durable files and recoverable index](01-storage.md)
2. [Portable workflows and agent commands](02-workflows.md)
3. [Integration, recovery tests, documentation](03-validation.md)

## Risks and decisions

- Keep legacy signatures/IDs byte-compatible. Never rewrite sealed body links during migration.
- A public directory alone is not publication authorization for v1: the private journal records existing visibility. Ordinary ingestion remains local.
- Commit files and a flushed journal entry before the index transaction; replay interrupted commits idempotently. Detect damaged or missing journal records.
- Core state is reconstructible from files and journal. Provider connection databases, private contacts, OAuth grants and signing keys have independent backups and are not reconstructible from public posts.
- Keep `mdt.sqlite` at its current location for compatibility; document it as a disposable index after migration completes.
- Large libraries require bounded scanning and batch rebuilds. No UI scan on every render. Watchers are explicit and require complete requests.

## Implementation checklist

- [x] Inspect existing store, signing, media, outbox, CLI and app integration.
- [x] Research SQLite durability and ZIP/file commit APIs.
- [ ] Install immutable files and durable journal; migrate existing profiles.
- [ ] Rebuild core index and preserve visibility, idempotency and delivery uncertainty.
- [ ] Implement bounded bundle ingest/export and explicit draft publication.
- [ ] Add optional outbox watcher and machine-readable commands.
- [ ] Integrate shared export/import into desktop and document recovery.

## Validation checklist

- [ ] Existing protocol fixtures and tests remain valid.
- [ ] File/database interruption recovery and fresh-profile reconstruction agree.
- [ ] Damaged documents/media/journal and unsafe paths are rejected or reported.
- [ ] Private imports and ambiguous delivery results survive rebuild safely.
- [ ] CLI round trip, agent schema, repeated watcher requests and peer media work.
- [ ] Workspace tests, clippy, web checks and iOS core compile pass.

## References

- [SQLite WAL](https://www.sqlite.org/wal.html)
- [tempfile persistence](https://docs.rs/tempfile/latest/tempfile/struct.NamedTempFile.html)
- [ZIP reader](https://docs.rs/zip/latest/zip/read/struct.ZipArchive.html)
- [JCS](https://www.rfc-editor.org/rfc/rfc8785.html)
