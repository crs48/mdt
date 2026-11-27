# 03 — Validation and rollout

Use isolated temporary profiles, never test publication against the user's social accounts. Keep inherited in-progress mobile and OAuth fixes separate from the file migration commits.

- [x] Round-trip Unicode and exact body bytes through Markdown, directory and bundle.
- [x] Fresh-profile rebuild from retained files plus private state.
- [x] Crash after journal persistence but before SQLite commit; repeated recovery.
- [x] Private archives, follows, blocks, import deduplication, idempotency and sent/uncertain deliveries retained.
- [x] Corrupt/missing files and media reported without signatures being silently replaced.
- [x] Malicious archive paths, duplicates, symlinks, oversized inputs rejected.
- [x] Watcher incomplete writes, repeated notifications, changed request IDs and cancelled runs.
- [x] Agent CLI and peer sync end-to-end; workspace tests and platform compile.
- [x] Update protocol/CLI/filesystem documentation and implementation checklists with actual support and limits.
