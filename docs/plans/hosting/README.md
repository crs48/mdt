# Three portable hosting tiers

Implement the [hosting research](../../explorations/0003_[_]_PORTABLE_TRACKER_HOSTING_FROM_PERSONAL_NODES_TO_GLOBAL_INDEXES.md). Folder name follows the hosting scope. One protocol and container serve all tiers; deployment tools do not establish authorship or replace portable records.

## Motivation and current state

The tracker currently has a SQLite registry, local media, a Dockerfile and legacy Railway configuration. Independent replicas would split presence, search and withdrawal state. The rollout adds actual shared storage before enabling replicas.

## Architecture

```mermaid
flowchart LR
  Personal[Single instance / Compose] --> Local[SQLite + local archive]
  Community[Railway / Compose replicas] --> PG[PostgreSQL projections]
  Cluster[Pulumi / Kubernetes replicas] --> PG
  Community --> Archive[Private S3-compatible MDT archive]
  Cluster --> Archive
  Archive --> Recovery[Verified offline recovery]
  Recovery --> PG
```

## Goals and boundaries

Ship runnable, validated distributions for a personal node, shared services on Railway or Compose, and Kubernetes in an existing cluster or an AWS VPC. Retain MIT licensing, explicit quotas and provider-independent object keys. PostgreSQL is a shared projection; signed records and publication receipts reconstruct durable content state. Presence and verified account bindings expire and can be refreshed after disaster recovery.

No billion-peer claim follows from adding replicas. Regional partitioning, multi-tracker discovery, a distributed search engine and automatically moving partitions remain later protocol work. Do not provision paid production resources without a concrete target and reviewed infrastructure plan.

## Steps

1. [Runtime and single-instance distribution](01-runtime.md)
2. [Shared storage and recovery](02-shared-storage.md)
3. [Deployment packages and validation](03-distributions.md)

## Risks

- Withdrawal checks must use shared state on every public read; archives remain private.
- Object writes and SQL transactions cannot commit atomically. Persist verified receipts first; replay incomplete projections idempotently. Recovery must complete before serving a rebuilt index.
- A PostgreSQL primary remains a finite write/availability boundary; HA and backup configuration are operator choices.
- Migration from legacy tracker caches requires an explicit retained-record policy; never fabricate authors' publication signatures.
- S3-compatible stores vary. Test the specific PUT/GET/HEAD/LIST operations used.

## Implementation checklist

- [x] Inspect existing storage, protocol, tests and deployment research.
- [x] Add configurable runtime quotas, readiness, metrics, SIGTERM drain and non-root containers.
- [x] Add durable local/S3 records and shared PostgreSQL projections/admission.
- [x] Add recovery and backend conformance tests.
- [x] Package personal and community Compose configurations and Railway IaC.
- [x] Package Helm and Pulumi existing-cluster/AWS infrastructure.
- [x] Add release/check workflows and operator documentation.

## Validation checklist

- [x] SQLite and PostgreSQL agree on revisions, withdrawals, presence and media gates.
- [x] Two replicas observe each other's writes and withdrawal suppression.
- [x] Rebuild from private archive preserves public authorization and withdrawals.
- [x] Validate Compose/Helm rendering, Pulumi mock resources and Railway authoring definitions locally.
- [x] Run relevant Rust tests, strict lint and integration smoke checks.
- [x] Record live deployment and performance work that still needs operator infrastructure.
- [ ] Run a linked Railway plan/deployment and AWS preview/provisioning/failover acceptance tests.
- [ ] Measure loaded throughput and recovery at large scale on actual operator infrastructure.

## References

- [Railway IaC](https://docs.railway.com/infrastructure-as-code/reference)
- [Docker Compose production](https://docs.docker.com/compose/how-tos/production/)
- [Pulumi EKS](https://www.pulumi.com/registry/packages/eks/api-docs/cluster/)
- [Pulumi state backends](https://www.pulumi.com/docs/iac/concepts/state-and-backends/)
- [Kubernetes probes](https://kubernetes.io/docs/tasks/configure-pod-container/configure-liveness-readiness-startup-probes/)

## Implemented result

See the [operator guide](../../HOSTING.md) and [validation record](../../benchmarks/hosting-2026-11-27/README.md). All three distribution paths are implemented. PostgreSQL uses one serialized write boundary, synchronous archive-to-index commits and explicit offline replay; distributed outbox workers, partitioning and billion-peer claims remain future work.
