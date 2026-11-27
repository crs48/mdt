# 03 — Validation and rollout

Use isolated temporary profiles, never test publication against the user's social accounts. Keep inherited in-progress mobile and OAuth fixes separate from the file migration commits.

- [ ] Round-trip Unicode and exact body bytes through Markdown, directory and bundle.
- [ ] Fresh-profile rebuild from retained files plus private state.
- [ ] Crash after journal persistence but before SQLite commit; repeated recovery.
- [ ] Private archives, follows, blocks, import deduplication, idempotency and sent/uncertain deliveries retained.
- [ ] Corrupt/missing files and media reported without signatures being silently replaced.
- [ ] Malicious archive paths, duplicates, symlinks, oversized inputs rejected.
- [ ] Watcher incomplete writes, repeated notifications, changed request IDs and cancelled runs.
- [ ] Agent CLI and peer sync end-to-end; workspace tests and platform compile.
- [ ] Update protocol/CLI/filesystem documentation and implementation checklists with actual support and limits.
