# 01 — Durable storage

Use a bounded, versioned private journal of changes to the core tables. Capture changes inside SQLite transactions, persist signed documents first, persist a checksummed journal record second, then commit the index. SQLite TEMP triggers capture mutations without duplicating the business rules of every caller. Journal replay uses a fixed table/column allowlist and parameterized SQL; journal text is never executable SQL.

Existing profiles migrate under the existing exclusive profile lock. Retain the old database until all documents and state have durable representations. A migration marker is written last. Recovery replays journal entries beyond the index cursor. A rebuild verifies all retained files and applies private state into a temporary database; invalid/missing documents are reported and never publicly served. Preserve publication sequence numbers and the sync epoch when replay is exact; use a new epoch when rebuilding changes the public sequence.

- [ ] Canonical account/date/content-ID directories; signed bytes unchanged.
- [ ] Safe bounded IO, symlink rejection, atomic/fsynced installs.
- [ ] Journal capture, checksums, sequencing and crash replay.
- [ ] Legacy migration and rebuild with explicit reports.
- [ ] Durable settings/follows/blocks/import keys/publication keys/delivery receipts.
- [ ] Media hydration and digest validation during rebuild.
