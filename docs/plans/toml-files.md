# TOML files and editable settings

Keep the v1 data model, canonical signing bytes, network JSON, and private transaction journals stable. New human-facing files use TOML. Existing signed files remain valid and are not rewritten on open.

- [x] Add bounded TOML front matter with legacy JSON input, preserving exact bodies and signatures.
- [x] Generate TOML drafts and support both draft encodings through publishing and outbox workflows.
- [x] Migrate editable social and Vibe settings atomically, retaining legacy backups and rejecting damaged authoritative files.
- [x] Test signature compatibility, migration, bundles, CLI publication and database-free recovery.
- [x] Update protocol documentation and examples; run checks and build the desktop app.

```mermaid
flowchart LR
  TOML[TOML header + exact Markdown] --> Model[Typed v1 document]
  JSON[Legacy JSON header + exact Markdown] --> Model
  Model --> Canonical[Existing canonical JSON signing bytes]
  Canonical --> Verify[Same post ID and signature]
  Model --> Files[New TOML files]
```

Validation completed:

- Core, networking, social, API, Vibe and tracker tests with all features.
- Actual CLI/daemon publication, media bundles and recovery after deleting all four local SQLite indexes.
- Workspace Clippy with all targets/features and warnings denied.
- iOS simulator compile check and macOS debug app bundle.
- Converted the committed Markdown/ZIP example with the CLI; its original ID and signature still verify. Retained the original JSON as a compatibility fixture.

No live user profile was opened or migrated during verification. Settings migrate when the upgraded app/CLI opens the profile; existing signed post files remain untouched.
