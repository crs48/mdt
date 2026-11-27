# Retained content and signed withdrawals

Withdrawal removes a post and all its revisions from ordinary search, feeds and public content serving. Files, media and cached bodies remain retained by default. A withdrawal is an independently signed, immutable record scoped to an author key and original post ID. It wins over all revisions without relying on timestamps. Rebuilds derive suppression from the records, including when a withdrawal arrives first.

- [x] Add signed withdrawal files, derived placement and root-scoped idempotent creation.
- [x] Exclude withdrawn content from local/public discovery, peer serving, tracker search and media serving; keep withdrawal records replicating.
- [x] Add CLI/API and native withdrawal controls with explicit archival access.
- [x] Verify authorization, arrival order, shared media, lost databases, flat collections and legacy signatures.
- [x] Document retention, compatibility and validation; build and commit.

```mermaid
flowchart LR
  Signed[Signed withdrawal file] --> Verify[Verify key and root scope]
  Verify --> Index[Rebuild suppression index]
  Index --> Hide[Hide post and revisions from public surfaces]
  Files[Retained original files and media] --> Archive[Explicit local archival reads]
  Signed --> Peers[Replicate withdrawal notice]
```

No automatic erasure, third-party platform deletion, restoration or delegated-key protocol is introduced. A forged signature is rejected. A valid signature by another key cannot suppress the author's content. Publishing another original creates a separate root.

## Validation — 2026-11-27

- All-feature core/API/network/social/tracker/Vibe Rust suites passed. Follow-up targeted tests passed for private notices, cancelled deliveries and stale remote search responses.
- Real QUIC replicas retained old documents while propagating withdrawal; new peers received the notice without the old content. HTTP tracker tests verified deindexing, body retention, shared media rules and `no-store` responses.
- Actual CLI/daemon tests passed for withdrawal retries, archival reads, public exports and recovery after deleting all four local databases.
- Rust-to-browser verification passed for legacy posts, revisions and withdrawals, including tampering rejection.
- Workspace Clippy passed with warnings denied. TypeScript, web build, macOS debug bundle and iOS simulator Rust compilation passed.
- Native controls were built but not visually exercised. No production rollout or physical mobile validation was performed.

Implementation: `071e602`. Hosted clients and trackers need an upgrade to honor the new record format. Retention is the default; physical purge remains separate future work.
