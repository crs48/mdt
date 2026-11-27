# TOML files and editable settings

Keep the v1 data model, canonical signing bytes, network JSON, and private transaction journals stable. New human-facing files use TOML. Existing signed files remain valid and are not rewritten on open.

- [x] Add bounded TOML front matter with legacy JSON input, preserving exact bodies and signatures.
- [x] Generate TOML drafts and support both draft encodings through publishing and outbox workflows.
- [x] Migrate editable social and Vibe settings atomically, retaining legacy backups and rejecting damaged authoritative files.
- [ ] Test signature compatibility, migration, bundles, CLI publication and database-free recovery.
- [ ] Update protocol documentation and examples; run checks and build the desktop app.

```mermaid
flowchart LR
  TOML[TOML header + exact Markdown] --> Model[Typed v1 document]
  JSON[Legacy JSON header + exact Markdown] --> Model
  Model --> Canonical[Existing canonical JSON signing bytes]
  Canonical --> Verify[Same post ID and signature]
  Model --> Files[New TOML files]
```
