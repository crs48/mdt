# 01 — Runtime and single instance

Use the existing Rust server and HTTP protocol. Introduce validated TOML configuration with environment overrides for hosting endpoints/secrets. Keep conservative admission and capacity defaults. Directory-only operation disables content custody. Expose separate liveness/readiness and bounded, low-cardinality metrics. Handle SIGTERM and Ctrl-C with draining. Support both initially root-owned volumes and explicit non-root execution.

- [x] Configuration and quotas.
- [x] Readiness, metrics and drain.
- [x] Durable local archive and explicit recovery command.
- [x] Compose with persistent volumes and documented TLS/backup/upgrade procedure.

Validate invalid configuration, disabled roles, recovery ordering and non-root startup. Small deployments remain one writer with downtime on upgrades; no shared SQLite volume or horizontal SQLite replicas.
