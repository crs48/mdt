# Completing MDT

This checklist tracks the remaining end-to-end work. An unchecked item is not a working feature. Live-provider validation is separate from local integration tests.

- [x] Signed Markdown documents, media verification and peer replication.
- [x] Monochrome desktop/mobile layouts and a local AI workspace.
- [x] Agent-friendly JSON CLI, schemas, idempotent posting and local app bridge.
- [x] Resumable social history and relationship import; private local vCard storage.
- [x] Persist and refresh Bluesky OAuth credentials in the OS credential store.
- [x] Crosspost with previews, media handling, durable delivery state and safe retry (live receipts remain to be validated).
- [x] Run a tracker with expiring signed presence and a verified Bluesky binding endpoint (live account linking remains to validate; X attestation is not implemented).
- [x] Discover imported connections, synchronize their posts and report new matches (verified loopback integration; live provider binding still needs validation).
- [x] Serve public post pages on MDT hosting.
- [x] Export signed personal sites with themes, author recommendations, RSS and follow confirmation. Exercise the snapshot, scheduled build and live refresh locally.
- [ ] Verify deployment on GitHub Pages with a custom domain, Railway, Vercel and a VPS, plus OS-level follow links on packaged clients.
- [ ] Serve production native OAuth metadata/callbacks on MDT hosting.
- [x] Complete the live Bluesky sign-in/import flow for `crs.land`: 157 posts, 11 media files, 42 following and 7 followers.
- [ ] Complete the live X sign-in/import flow (public OAuth Client ID required).
- [x] Compile the shared native app for the iOS simulator target.
- [ ] Validate complete mobile builds, lifecycle and mobile sign-in behavior.
- [ ] Implement opt-in contact discovery with verified enrollment and a reviewed privacy protocol; never upload contacts or ordinary identifier hashes to the public tracker.
- [ ] Verify the complete app, CLI, tracker and provider delivery flows and document limits.

```mermaid
flowchart LR
  UI[Desktop / mobile] --> Core[Signed local library]
  CLI[Agent CLI] --> Core
  Core <--> Peers[Peer posts and media]
  Core --> Outbox[Durable social deliveries]
  Outbox --> Providers[Bluesky / X]
  Core <--> Tracker[Public identity and provider index]
  Private[Private local contacts] --> Discovery[Separate opt-in private discovery]
```

## Portable file storage

- [x] Preserve v1 signed document bytes and migrate existing SQLite profiles into immutable account/root/revision directories; retain legacy date paths on read.
- [x] Persist private transaction records and recover files/index after interrupted writes.
- [x] Rebuild the core index from files and private state, preserving visibility, idempotency, follows/blocks and delivery uncertainty.
- [x] Ingest/export adjacent media and bounded standard ZIP bundles through the CLI and desktop.
- [x] Add unsigned drafts, canonical media links, explicit publication, and account-bound ready-outbox processing.
- [x] Verify actual CLI/daemon round trips, lost/corrupt index recovery, bundle validation, and Rust/browser signatures.
- [x] Build the desktop app and compile the shared Rust app for the iOS simulator.
- [ ] Validate the full file workflow on physical iOS/Android devices and run larger library benchmarks.
- [x] Add signed withdrawals with public suppression and default local retention, including flat-file recovery and tracker deindexing.
- [ ] Specify and implement delegated account keys, optional physical purge and stronger provider evidence.

See [FILES.md](FILES.md), the [implementation plan](plans/portable-files/README.md), and the signed sample under `examples/portable-post/`.


## Bounded network scaling

- [x] Scope peer replication to selected authors and index author cursors; support explicit offline replica retrieval.
- [x] Make tracker capacity accounting incremental and bound expiry/database work.
- [x] Add power-aware upload policies and shared node budgets exposed through CLI/RPC.
- [x] Avoid durable writes for idle sync; retain file/journal durability for changes.
- [x] Record signed 10,000-peer registry fixtures, 33 real loopback endpoints and a separate billion-account capacity model.
- [ ] Implement independent discovery providers, custody/repair and distributed routing.
- [ ] Validate physical mobile power/network/lifecycle behavior and multi-host load at scale.

See [PERFORMANCE.md](PERFORMANCE.md) and the [scale exploration](explorations/0002_[_]_SCALING_MDT_TO_BILLIONS_OF_PEERS.md). The model is not a live billion-peer validation.


## Filesystem as the system of record

- [x] Retain signed post files, adjacent media, private JSON history and editable TOML configuration as authoritative state.
- [x] Write TOML post/draft headers, read legacy JSON headers, preserve v1 signatures and migrate editable settings with backups.
- [x] Derive storage paths and immutable revision ancestry from signed v2 metadata; recover arbitrary flat collections without databases or meaningful filenames.
- [x] Add revision drafts, history, branches/merges, flat collection tools, and consistent local/tracker current-version queries.
- [x] Migrate private contacts, social graph and discovery databases to versioned file records with disposable projections.
- [x] Restore all four local indexes, identity, media and private import state without any SQLite backup.
- [x] Verify source files for explicit reads/serving; rebuild locators after folder moves.
- [x] Fail explicitly on damaged source manifests/history and preserve corrupt database caches for inspection.
- [ ] Add file-history compaction and full-profile backup/restore tooling; current backup uses the documented directory layout.

See [FILES.md](FILES.md) for migration, source/cache boundaries and credential handling.

## Mobile resource policy

- [x] Enforce native charging, unmetered Wi-Fi, power-saver, and foreground requirements for serving.
- [x] Preserve outgoing sync and the complete shared navigation while seeding is paused.
- [x] Add mobile document URI handling, native bundle exports, and LAN model support.
- [x] Link the complete iOS simulator app using compatible interface discovery and DNS libraries.
- [ ] Complete the [physical-device, Android, and OAuth release checks](MOBILE.md).
