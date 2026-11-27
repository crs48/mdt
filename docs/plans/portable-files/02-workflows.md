# 02 — Files and agents

Build shared core operations for reading a standalone post, importing an adjacent-media directory, and importing/exporting a standard ZIP. Read only explicitly declared media; bound compressed size, expanded size, member count and paths. Reject duplicate entries, symlinks, unsupported members and digest mismatches. Ingestion never grants publication authorization.

A draft is plain Markdown or a small explicitly tagged JSON-front-matter document. Resolve relative attachment paths within its own directory; reject escape/symlink paths. Create a stable request ID for a draft. Publish through Host so account checks, mention resolution, frozen delivery plans and idempotency remain shared. A watcher processes only ready request directories under the profile outbox and only while explicitly enabled; it reports one JSON result per request and records completion. Markdown does not execute hooks or plugins.

- [x] Standalone and bundle export/ingest, accurate missing-media reports.
- [x] Draft create/validate/publish and path lookup.
- [x] Index rebuild/refresh and portable library metadata in CLI schema.
- [x] Opt-in ready-outbox watcher; frozen account/destination policy.
- [x] Desktop uses the same portable export/ingest functions.
