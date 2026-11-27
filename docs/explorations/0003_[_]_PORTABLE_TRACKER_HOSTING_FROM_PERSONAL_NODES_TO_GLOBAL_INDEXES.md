# Portable tracker hosting: personal nodes to global indexes

Research date: 2026-11-27. This research snapshot preceded implementation. The [three-tier hosting guide](../HOSTING.md) now documents the implemented runtime, Compose/Railway/Helm/Pulumi packages, local integration tests and remaining cloud/scale validation. No new cloud deployment was provisioned in that implementation.

## Problem

Make MDT easy to host on Railway, a small VPS, an existing private network, or a large cloud deployment. A small community should have a plausible path to roughly $5/month. An operator indexing a substantial fraction of the network should be able to expand across machines and regions without changing MDT's protocol or handing authority over its data to a hosting vendor.

## Executive summary

**Ship a portable MDT distribution, with Railway as the easiest hosted installation.** Use one versioned container image and explicit storage interfaces. Offer a single-process profile first; introduce shared PostgreSQL and object storage before adding application replicas. Package larger deployments with Helm and provision provider infrastructure with Pulumi TypeScript.

Pulumi is a good fit for repeatable infrastructure setup, including existing VPCs. It does not turn the current SQLite tracker into a distributed service. The application's storage, partitioning, consistency, withdrawal, and recovery behavior must support that independently.

Separate four roles: peer directory, content search, retained content/media storage, and transport relay. Operators should choose which roles and whose content they support. A $5 directory must not inherit an obligation to archive the whole network's videos.

## Current state in the repository

Pre-implementation observations, preserved as the rationale for the rollout:

| Area | Existing implementation | Hosting implication |
| --- | --- | --- |
| Packaging | Root `Dockerfile` builds the Rust tracker and web client; `railway.json` selects it and `/health` | The application already has a portable packaging starting point; Railway configuration is a small adapter |
| Runtime | `HOST`, `PORT`, `MDT_TRACKER_DATA`, `MDT_WEB_DIR` | Existing deployments require a persistent local data directory |
| Persistence | `Registry(Mutex<rusqlite::Connection>)`, SQLite WAL, FTS5, local blob storage | One process and one database; adding independent replicas would split state |
| Admission | Global 120 writes/minute, 4 expensive operations, 2 uploads, 16 queued database jobs | Protective prototype limits; not a scalable shared admission policy |
| Capacity | 10,000 peers, 1,000,000 inventory rows, 100,000 cached documents / 512 MiB document budget | Increasing a hosting plan does not automatically remove application limits |
| Lifecycle | Constant-response `/health`, Ctrl-C shutdown, root entrypoint that changes volume ownership before dropping privileges | Add readiness, SIGTERM draining, and a supported non-root container path |
| Recovery | Client files and private journals are authoritative; tracker SQL is a network cache | A tracker promising archival custody needs an explicit durable record backend and recovery contract |

Relevant code: [`Dockerfile`](../../Dockerfile), [current Railway IaC](../../deploy/pulumi/railway/railway.ts), [`entrypoint`](../../scripts/tracker-entrypoint.sh), [`main.rs`](../../crates/mdt-tracker/src/main.rs), [`server.rs`](../../crates/mdt-tracker/src/server.rs), [`registry.rs`](../../crates/mdt-tracker/src/registry.rs).

At the time of this snapshot there were no maintained Compose, Helm, or Pulumi distributions and PostgreSQL/S3 backends were proposed work. Those initial packages/backends are now implemented; consult the hosting guide for their boundaries. Multi-operator discovery is also future work: the current client uses one configured tracker URL.

The existing benchmark uses 10,000 synthetic signed peers and 320,000 inventory rows. A separate real loopback test used 33 endpoints. Neither validates million-peer operation. See [measured performance and limits](../PERFORMANCE.md) and the [network topology exploration](0002_[_]_SCALING_MDT_TO_BILLIONS_OF_PEERS.md).

## External research and options

These tools occupy different layers; adopting all of them would add unnecessary maintenance.

| Option | Best role for MDT | Tradeoff / decision |
| --- | --- | --- |
| Railway | Convenient hosted template, builds, domains, deployment operations | Keep its configuration thin. Services with volumes cannot use replicas, and volume-backed redeployments have downtime. Use a separate database service before scaling stateless APIs. [Volume limits](https://docs.railway.com/volumes/reference) |
| Docker Compose | Small, understandable installation on any supported Linux host | Best initial self-hosting distribution; it does not provide database HA or automatic multi-machine partitioning. [Production deployment](https://docs.docker.com/compose/how-tos/production/) |
| Pulumi TypeScript | Provision cloud resources and wire existing networks/databases/clusters | Recommended first IaC implementation. Cloud-specific IAM, networking, and storage remain explicit adapters. State can live in a DIY backend, so Pulumi Cloud is optional. [State backends](https://www.pulumi.com/docs/iac/concepts/state-and-backends/) |
| OpenTofu | Declarative HCL infrastructure modules for operators already using that ecosystem | Good alternative to Pulumi. Avoid maintaining two complete provider matrices initially; expose infrastructure outputs so either can deploy MDT. [Introduction](https://opentofu.org/docs/intro/) |
| Kubernetes + Helm | Replicated services and workers on existing or managed clusters | Large-installation distribution, not a prerequisite for personal nodes. HA control planes, storage and networking still require operations. [Production Kubernetes](https://kubernetes.io/docs/setup/production-environment/), [Helm charts](https://helm.sh/docs/topics/charts/) |
| Kamal | Container deployments to a few machines over SSH | Useful intermediate option for operators who prefer VMs. It does not make a shared SQLite database safe for concurrent deployments. [Kamal](https://kamal-deploy.org/) |
| Crossplane | A future platform that continuously provisions infrastructure for many tenants | Consider only if MDT runs a hosting fleet. It adds Kubernetes controllers and provider management that a personal tracker does not need. [Providers](https://docs.crossplane.io/latest/packages/providers/) |

Railway also advertises an enterprise bring-your-own-cloud offering. That is an optional commercial route, not a dependency for MDT portability. [Railway plans](https://railway.com/pricing)

## Key findings

### 1. The inexpensive profile needs an explicit scope

Current provider prices make a roughly $5 entry point plausible:

- Railway Hobby has a $5 minimum including $5 of usage, with additional usage billed above that amount. [Pricing](https://railway.com/pricing)
- DigitalOcean lists a 512 MiB / 1 vCPU / 10 GiB instance at $4/month and a 1 GiB / 1 vCPU / 25 GiB instance at $6/month. These are useful portable VPS reference points. [Droplet pricing](https://www.digitalocean.com/pricing/droplets)

An illustrative Railway budget, using its published container rates:

| Assumption | Monthly resource charge |
| --- | ---: |
| 0.25 GB average memory at $10/GB-month | $2.50 |
| 0.05 average vCPU at $20/vCPU-month | $1.00 |
| 2 GB volume at $0.15/GB-month | $0.30 |
| 5 GB service egress at $0.05/GB | $0.25 |
| Total resource usage | **$4.05 → $5 Hobby bill** |

This is arithmetic using hypothetical utilization, **not a measured MDT bill or capacity guarantee**. It excludes backup costs, taxes, domains and operator time. [Railway resource rates and included-usage examples](https://docs.railway.com/pricing/plans)

A personal profile should be scoped to a community, bound its directory and cache, limit concurrent work, and make media custody optional. Public readers can remain open while writes require community admission. Build release images in CI so a tiny host only runs the finished binary. Measure RSS, idle CPU, churn and disk growth on an actual small instance before advertising a supported capacity. A single machine has downtime during some upgrades and failures.

### 2. Portability comes from data and runtime contracts

Proposed distribution:

```mermaid
flowchart TB
    Config[Operator TOML configuration] --> Railway[Railway template]
    Config --> Compose[Compose on a Linux host]
    Config --> IaC[Pulumi provider adapters]
    IaC --> Existing[Existing VPC or Kubernetes cluster]
    IaC --> New[New provider infrastructure]
    Existing --> Helm[Helm release]
    New --> Helm
    Railway --> Runtime[Versioned MDT container and protocol]
    Compose --> Runtime
    Helm --> Runtime
    Runtime --> Small[SQLite and local files]
    Runtime --> Shared[PostgreSQL and object storage]
```

Keep the normal MDT client independent of deployment tooling. Offer native server binaries as well as an OCI image for amd64/arm64. Use standard PostgreSQL connections and a tested subset of S3 operations, configurable endpoint/region/addressing mode, and local-filesystem equivalents. Do not put SQLite on an object store or share its file across application replicas.

Use provider-independent content IDs and object keys. Signed `.mdt` records, media and durable manifests/journals should reconstruct the index. An object-store archive is a transport/storage representation of those files, not a new proprietary post format. Operator policy, publication authorization, binding evidence and durable withdrawal controls also need a portable representation. Ephemeral presence leases may expire and be re-announced.

The current client distinction between public records and private publication journals must survive migration. Importing or restoring files must never implicitly publish previously private content. Infrastructure state, application data and signing keys require separate recovery procedures.

### 3. Larger deployments need different storage and scheduling

| Profile | Proposed service shape | Scaling boundary |
| --- | --- | --- |
| Personal | One process; directory and optional small search/cache; SQLite + local files | Approximately $5–10/month infrastructure target for a bounded workload; no HA promise |
| Community | Stateless API replicas; PostgreSQL projections/outbox; private S3-compatible archive; workers | Scale API and ingestion independently; standard database operations become necessary |
| Large index | Regional partitions, directory routing, durable event processing, object archive, dedicated search workers | Scale and isolate failure domains; workload and retention determine cost |

Start the shared profile with PostgreSQL indexes and full-text search; introduce a separate distributed search engine only when measurements justify it. PostgreSQL standby replication provides a recovery/availability mechanism, not automatic application sharding. Asynchronous failover can lose unreplicated updates. [PostgreSQL standby documentation](https://www.postgresql.org/docs/current/warm-standby.html)

OpenSearch is a possible later search projection with shards, replicas and snapshots; it adds another substantial service to operate. Keep it optional and rebuildable. [OpenSearch cluster operations](https://docs.opensearch.org/latest/tuning-your-cluster/)

Prefer independently recoverable regional deployments over one database stretched across arbitrary clouds. Partition identity/directory records by stable keys; route content/provider records by content IDs or bounded ranges. Design partition ownership, movement, hot-key splitting and duplicate ingestion before claiming horizontal scalability. Stable author keys and content hashes establish identity and integrity; a hosting database never becomes the authority for authorship.

Use a durable outbox and idempotent workers first. A partitioned event log can replace the transport as workloads demand. Commit a durable accepted-record manifest before acknowledging archival acceptance; objects uploaded before that commit are harmless uncommitted objects. Never depend on one event being delivered exactly once.

### 4. Withdrawal is part of the storage contract

Retained content may remain in an archive while public discovery and serving stop. Shared deployments must preserve that behavior even when search indexing lags.

```mermaid
sequenceDiagram
    participant A as Author
    participant API as Tracker API
    participant Archive as Durable record archive
    participant Gate as Author/root withdrawal state
    participant Search as Search projection
    participant Reader as Public reader
    A->>API: Signed withdrawal
    API->>API: Verify signature, author and root
    API->>Archive: Persist record and durable manifest
    Archive-->>API: Durable acceptance
    API->>Gate: Install suppression before public success
    API->>Search: Queue removal from discovery
    API-->>A: Accepted locally
    Reader->>API: Search or fetch content
    API->>Gate: Check current suppression
    Gate-->>API: Withdrawn
    API-->>Reader: Omit content or refuse public fetch
    Note over Archive,Search: Rebuild replays withdrawal records; retained bytes stay private
```

Define regional propagation bounds explicitly. A partitioned region that cannot establish sufficiently current suppression state must stop affected public serving rather than silently claim immediate global withdrawal. Independent operators may receive a notice later; no deployment can recall bytes already downloaded.

Keep archive buckets private. Long-lived presigned URLs and public immutable media caches would bypass later withdrawal checks. A gateway that checks withdrawals has a bandwidth cost. Railway currently charges $0.015/GB-month for buckets with free bucket egress and API calls, but bytes sent by an application service still incur service egress. S3 compatibility also has feature gaps, including lifecycle configuration and object versioning; test the actual operations MDT needs. [Bucket behavior and billing](https://docs.railway.com/storage-buckets)

### 5. Billions of accounts do not require billions of persistent tracker sessions

Index identities separately from currently online serving peers. Powered custodians can advertise bounded inventories on behalf of many accounts. Phones can query, publish and renew presence when awake without each maintaining a permanent global heartbeat.

Independent operators should be able to index selected communities or the broader network. Clients eventually need multiple discovery providers, bounded failover and signed-record deduplication. An all-network search operator is an optional service, not the root of identity or a prerequisite for P2P exchange.

The relevant cost inputs are active provider leases, announcements/second, ingested records/second, search QPS, retention, replication, media bytes and egress. Registered account count alone cannot price a tracker. As a deliberately hypothetical illustration, 100 million posts/day at 2 KB each adds 6 TB of raw text/metadata in 30 days. If 20% also carry 5 MB of media, that adds 3 PB before replication, indexing or delivery. Search and media custody must therefore be separately budgeted.

## Recommendation and operator experience

**Use Railway now; standardize the application before standardizing cloud provisioning.** Maintain a Railway template and Compose package first. Then add shared storage, Helm, and a Pulumi TypeScript package that accepts existing VPC/subnet IDs, kubeconfig, database and bucket endpoints rather than always creating everything.

Provide two general escape routes: bring a Linux host, or bring a Kubernetes cluster. Additional cloud-specific modules can create those resources. This supports arbitrary providers without pretending their IAM, networking and storage APIs are interchangeable. Private deployments should allow private ingress and explicit outbound connectivity requirements.

An optional future hosting CLI could consume TOML, emit JSON plans/status, preview resource changes and use the operator's credentials. Pulumi's Automation API is suitable for that wrapper, but it still runs the Pulumi CLI and needs the chosen language runtime. Those dependencies belong in the deployment tool, not every MDT installation. [Automation API prerequisites](https://www.pulumi.com/docs/iac/guides/building-extending/automation-api/)

Keep deployment packages MIT-licensed with the project. Do not require an MDT-hosted control plane. State backends, credentials, backup destinations and data exports remain under operator control. DIY IaC state also means owning its access controls, backup and recovery.

## Example configuration

Illustrative future configuration only; the current tracker does **not** accept this schema. Shipping a TOML interface means operators need not hand-author Compose or Helm YAML.

```toml
schema = "mdt.hosting.v1"
profile = "community"
roles = ["directory", "search"]
public_url = "https://tracker.example.org"

[deployment]
target = "kubernetes"
kubeconfig_env = "KUBECONFIG"
namespace = "mdt"
replicas = 3

[index]
backend = "postgres"
url_env = "MDT_DATABASE_URL"

[archive]
backend = "s3"
endpoint_env = "MDT_S3_ENDPOINT"
bucket = "mdt-records"
credentials = "environment"
public_access = false

[custody]
media = false

[policy]
withdrawal = "suppress_public_retain_archive"
```

Secrets are references, not values embedded in configuration or generated plans. Large-operator configuration also needs partition assignment, admission limits, backups, retention and regional consistency policy. Small profiles should supply conservative defaults without requiring these knobs.

## Implementation checklist

### First release: small and portable

- [ ] Publish versioned multiarchitecture images and native server binaries; record image digests.
- [ ] Add Railway template and Compose installation with persistent storage, TLS guidance and configurable quotas.
- [x] Add SIGTERM draining, storage readiness, metrics and a supported non-root startup path.
- [x] Separate directory/search/media custody configuration; retain bounded defaults and explicit write admission.
- [x] Document backup/restore and upgrades for the current SQLite cache and any retained records; distinguish cache loss from archival data loss.

### Shared storage and recovery

- [ ] Define registry, record archive, blob store and event/outbox interfaces without changing signed post formats.
- [ ] Add PostgreSQL projections and local/S3 durable record backends with manifests, idempotent commits and recovery cursors.
- [x] Move admission and withdrawal serving decisions to shared, correctly scoped state.
- [ ] Add migrations and an export/import path preserving withdrawal records, public visibility and retention policy.
- [ ] Package stateless replicas and workers in Helm; add one Pulumi provider module plus existing-infrastructure inputs.

### Distributed operation

- [ ] Implement bounded multi-tracker discovery and operator scopes.
- [ ] Add partition routing, migration, hot-author handling and regional failover using measured thresholds.
- [ ] Introduce separate distributed search/event services only after PostgreSQL/outbox limits are demonstrated.
- [ ] Add optional agent-friendly hosting commands with JSON plans, progress and errors.

## Validation checklist

- [x] Inspect repository deployment/runtime/storage boundaries and existing benchmark scope.
- [x] Verify provider pricing, volume restrictions and candidate tool capabilities against official documentation.
- [x] Distinguish existing features, design proposals and unmeasured cost assumptions in this document.
- [ ] Measure a release build on a 512 MiB / 1 GiB host and a small Railway deployment: RSS, CPU, p95 latency, rejected work, disk growth and actual charges.
- [ ] Test backup recovery, abrupt termination, disk-full handling and upgrade/rollback behavior.
- [ ] Run identical behavior tests against SQLite/local files and PostgreSQL/object storage; test at least two S3 implementations.
- [ ] Simulate delayed indexes, duplicate ingestion, withdrawal-before-post arrival and unavailable suppression state.
- [ ] Perform a Railway-to-independent-host exit drill; rebuild indexes and verify withdrawn/private content remains suppressed.
- [ ] Benchmark multiple real hosts with churn, hot authors, malicious writes, slow storage and partition movement before increasing advertised capacity.
- [ ] Establish explicit latency, availability, recovery-point and recovery-time targets for each profile.

## References and next action

Local foundations: [file authority and recovery](../FILES.md), [withdrawal contract](../WITHDRAWALS.md), [measured performance](../PERFORMANCE.md), and [billion-account topology exploration](0002_[_]_SCALING_MDT_TO_BILLIONS_OF_PEERS.md). External references are linked beside the claims they support above. Prices and platform limitations are a point-in-time check, not a provider commitment.

🎯 **Next implementation milestone:** ship and measure the single-container Railway/Compose distribution, while defining the storage contracts needed for a shared PostgreSQL/S3 profile. This research did not provision services, deploy a tracker, or validate distributed capacity.
