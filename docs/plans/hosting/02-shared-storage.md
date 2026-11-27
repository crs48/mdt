# 02 — Shared state

Keep `Registry` as the SQLite implementation and add a PostgreSQL backend with equivalent semantics and a bounded connection pool. Share durable write admission across replicas. Verify immutable documents before indexing. Use indexed revision dependency propagation and author/root-scoped withdrawal gates.

```mermaid
sequenceDiagram
  participant API
  participant Archive
  participant SQL
  API->>API: Verify public authorization and document
  API->>Archive: Persist MDT and accepted publication receipt
  API->>SQL: Idempotent projection transaction
  SQL-->>API: Commit with withdrawal suppression
  API-->>API: Acknowledge
```

Local files and private S3 use the same object keys. Receipts contain original publication authorization and acceptance time so historical recovery verifies signatures without extending current upload authorization. Media is hash-verified and never exposed through public bucket URLs. Recovery is an explicit offline operation; do not serve a partially reconstructed projection.

- [x] PostgreSQL migrations/backend, shared budget and bounded queries.
- [x] Archive interfaces, local durability and private S3 transport.
- [x] Offline idempotent rebuild and fail-closed recovery checks.
- [x] Cross-backend and multi-replica tests, including out-of-order ancestry and withdrawals.

Retain a single PostgreSQL primary per deployment initially. Do not imply synchronous cross-region withdrawal guarantees or implement speculative Kafka/OpenSearch dependencies.
