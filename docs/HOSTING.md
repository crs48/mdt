# Hosting MDT

MDT ships three hosting tiers with the same signed file format and HTTP protocol. Containers, SQL and S3 are standard interfaces. Railway and Pulumi are deployment adapters; neither is required by the network.

| Tier | Deployment | Durable data | Availability and scaling |
| --- | --- | --- | --- |
| Personal | One container on a small Linux host, or one Railway service | Local MDT archive, receipts and media; SQLite projection | One process, bounded quotas, downtime during replacement; roughly $5–10/month is a workload target, not a measured bill |
| Community | Railway IaC or Compose: two API replicas, PostgreSQL, private S3 storage | Same MDT files and receipts in S3; shared PostgreSQL projection | Independent API replicas; database and object-store availability remain deployment limits |
| Cluster | Helm, with Pulumi for an existing cluster or an AWS VPC | Private S3, shared PostgreSQL; AWS adapter adds versioning and RDS backups | Rolling API upgrades, optional pod autoscaling, private workers, managed database; regional, not globally sharded |

```mermaid
flowchart TB
  People[Phones / desktops / agents] --> HTTP[Tracker HTTP API]
  HTTP --> Directory[Expiring presence and public profile bindings]
  HTTP --> Verify[Verify signature and public authorization]
  Verify --> Reserve[Reserve a record and bytes in SQL]
  Reserve --> Records[Private MDT files and publication receipts]
  Records --> Index[SQLite or PostgreSQL projection]
  Index --> Gate[Withdrawal gate]
  Gate --> Public[Search / posts / media]
  Records --> Replay[Offline verified replay]
  Replay --> Index
```

The tracker is a directory and optional content custodian. It is not an Iroh transport relay and does not enumerate the whole P2P network. A larger deployment does not remove protocol or configured capacity bounds. The repository's existing 10,000-peer synthetic benchmark is not a million-peer production result.

## Community timestamp witnesses

[Deploy a small community tracker on Railway](https://railway.com/new/template/9O4A66)
with a single replica and a private volume. Choose a permanent community
name at deployment and follow the [backup and verification guide](../deploy/railway/README.md).

A small tracker can [witness a selected community](WITNESSES.md) without
hosting posts or media. The [witness-only configuration](../deploy/witness/tracker.toml)
limits admission by author and topic, signs checkpoint batches and keeps a
separate durable log. Back up the entire private `witness/` directory.

To host a public feed, enable content storage and leave `only = false` in
`[witness]`. The [fresh community configuration](../deploy/railway/community.toml)
accepts explicit submissions and disables media storage. The tracker advertises
its own community at `GET /v1/communities`. Optional `[[communities]]` entries
can advertise other operators' origins and keys. Publish your key through an
independent channel so readers can [verify it before subscribing](TRACKER.md#browse-and-subscribe).

## 1. Personal deployment

From the repository root, with Docker Compose installed:

```sh
docker compose -f deploy/personal/compose.yaml up -d --build
curl --fail http://127.0.0.1:8787/ready
```

This builds the current checkout. A tiny production host should instead run a prebuilt image: set `MDT_IMAGE` to a published image digest and omit `--build`. The release workflow can publish Linux amd64/arm64 images to `ghcr.io/<owner>/<repository>-tracker`; no image has been published by this implementation task.

The listener is bound to host loopback. Put Caddy, an existing ingress, or another TLS proxy in front of it. Route the entire origin and permit uploads up to 50 MiB. Preserve `Cache-Control: no-store` on `/v1/*`; do not cache content or media beyond withdrawal checks. The web client is bundled. HTTP alone is appropriate only for local testing; MDT clients require HTTPS for public trackers.

Edit [`deploy/personal/tracker.toml`](../deploy/personal/tracker.toml) to change capacity. To run only the directory, set both `content = false` and `media = false`. Compose uses a named volume, a 512 MiB memory cap and a 120-second termination grace period. A fresh Linux arm64 container on Docker Desktop used about 13 MiB in one idle sample; this is not a loaded-workload measurement. Actual hosting charges and small-host load tests remain outstanding. [Validation record](benchmarks/hosting-2026-11-27/README.md)

For Railway, use the IaC instructions below with `MDT_HOSTING_TIER=personal`. It declares one replica and a 4 GiB volume. Volume-backed deployment upgrades can have downtime. [Railway volume restrictions](https://docs.railway.com/volumes/reference)

## 2. Community deployment

The portable reference runs PostgreSQL, an Apache-2.0 SeaweedFS S3 service, two stateless APIs and a Caddy gateway. The reference has **one database and one object-store node**; it demonstrates shared application state, not infrastructure HA. [SeaweedFS quick start](https://github.com/seaweedfs/seaweedfs#quick-start)

```sh
cp deploy/community/.env.example deploy/community/.env
# Replace both passwords with random URL-safe values, e.g. openssl rand -hex 32.
docker compose --env-file deploy/community/.env -f deploy/community/compose.yaml up -d --build
curl --fail http://127.0.0.1:8787/ready
```

The same gateway port is used by both examples; stop one before running the other. PostgreSQL and object storage have no published host ports. API scratch data is disposable. Replace SeaweedFS with any tested private S3-compatible service by setting the endpoint/credentials; keep SQL and the archive paired when moving deployments.

### Railway

Install the pinned deployment dependencies, link the intended Railway project/environment, then preview the desired resources:

```sh
npm ci --prefix deploy/pulumi
railway link
export MDT_HOSTING_TIER=community
export MDT_IMAGE=ghcr.io/YOUR-ORG/mdt-tracker@sha256:YOUR-DIGEST
railway config plan --file deploy/pulumi/railway/railway.ts
# After reviewing the resource plan:
railway config apply --file deploy/pulumi/railway/railway.ts
```

Use `personal` instead of `community` for the single-instance template. Generate a public domain for the `mdt` service in Railway and route it to port 8787. Secrets come from service/bucket references. The community template uses PostgreSQL's private service address with explicitly disabled PostgreSQL TLS; for external databases use certificate-verified TLS. The bucket template enables virtual-hosted addressing, matching newly created Railway buckets. Legacy buckets may require path style instead. [IaC reference](https://docs.railway.com/infrastructure-as-code/reference), [bucket endpoints and variables](https://docs.railway.com/storage-buckets)

Changing from personal to community in one IaC definition can propose removing the personal volume. **Migrate and verify a separate deployment before removing the old volume.** Preserve an existing service's variable values and naming when importing IaC. The legacy root `railway.json` is superseded by this definition; old deployed services with a Config File setting need the documented Railway migration before applying IaC. [Migration](https://docs.railway.com/infrastructure-as-code)

## 3. Kubernetes and Pulumi

The [Helm chart](../deploy/helm/mdt) works on any compatible Kubernetes cluster with an existing PostgreSQL database and private S3 bucket. It uses non-root pods, read-only root filesystems, disposable scratch volumes, separate startup/readiness/liveness probes, rolling updates, a disruption budget and optional HPA/Ingress. There are no application PVCs or shared SQLite files.

Create an `mdt` namespace and a Secret named `mdt-storage` through your secret manager. Its required keys are `MDT_DATABASE_URL`, `MDT_S3_BUCKET` and `MDT_S3_REGION`. For non-AWS endpoints, also set `MDT_S3_ENDPOINT`, `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`. You may instead use workload identity. Credentials stay out of Helm values and source control.

```sh
helm upgrade --install mdt deploy/helm/mdt --namespace mdt \
  --set image.repository=ghcr.io/YOUR-ORG/mdt-tracker \
  --set image.digest=sha256:YOUR-DIGEST \
  --set existingSecret=mdt-storage
```

Ingress is opt-in; select your installed ingress controller and TLS Secret. Default ClusterIP is also appropriate behind a private gateway. Optional HPA requires the metrics API and only scales pods; node autoscaling and database scaling are separate operator responsibilities. Namespace network policy, WAF/rate limits and observability backends remain operator choices.

### Existing cluster through Pulumi

```sh
cd deploy/pulumi
npm ci
pulumi login file://$PWD/.state
pulumi stack init personal-cluster
pulumi config set target existing
pulumi config set image ghcr.io/YOUR-ORG/mdt-tracker@sha256:YOUR-DIGEST
pulumi config set existingSecret mdt-storage
pulumi preview
# After reviewing the preview:
pulumi up
```

The existing-cluster adapter uses `KUBECONFIG`/the current Kubernetes context and the existing namespace containing the Secret. Pulumi Cloud is optional; a local backend is useful for experiments. Back up/encrypt your state and use a coordinated backend for team operations. [Pulumi backends](https://www.pulumi.com/docs/iac/concepts/state-and-backends/)

### AWS VPC adapter

Set `target=aws`, select `aws:region`, supply the image and explicitly choose a currently supported EKS `kubernetesVersion`. Optional `vpcId` plus `privateSubnetIds` reuse a VPC; otherwise the program creates a two-AZ VPC with public/private subnets and one NAT gateway per AZ.

It provisions EKS private workers, a two-node managed node group, private Multi-AZ PostgreSQL 17 with encryption and seven-day backups, a private versioned/encrypted S3 archive, and a scoped IAM role for the MDT service account. The database and bucket are protected from accidental Pulumi deletion; RDS also has deletion protection. No bucket DeleteObject permission or public content URL is granted to the app. PostgreSQL verifies certificates against the bundled official RDS CA roots. [EKS component](https://www.pulumi.com/registry/packages/eks/api-docs/cluster/), [RDS trust store](https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem)

The Kubernetes API is private by default, so run Pulumi with network access to the VPC. Alternatively, explicitly set `publicAccessCidrs` to your administration egress CIDR(s) to enable restricted public API access. Existing private subnets must have the outbound access required for image pulls, EKS, PostgreSQL, S3 and public Bluesky proof verification. This adapter costs materially more than personal hosting; inspect the preview and provider pricing before provisioning.

The AWS adapter does not install a public load balancer/ingress controller, node autoscaler or cross-region database. Supply ingress through your cluster platform or use private access. The adapter has TypeScript validation; real EKS provisioning, IRSA, RDS failover and VPC routing require a cloud acceptance test.

## Runtime configuration

`mdt-tracker [serve|check-config|replay]` is the standalone server. `serve` is the default. `check-config` validates TOML and reports non-secret backend selection/quotas as JSON; it does not test credentials or connectivity. `replay` reports reconstructed records as JSON.

| Variable | Purpose |
| --- | --- |
| `MDT_TRACKER_CONFIG` | Optional strict TOML file; unknown fields fail startup |
| `HOST`, `PORT`, `MDT_TRACKER_DATA`, `MDT_WEB_DIR` | Override listener and local directories |
| `MDT_DATABASE_URL` | PostgreSQL URL; absent selects SQLite |
| `MDT_PG_TLS`, `MDT_PG_CA` | Optional `require`/`disable` override and PEM CA bundle; certificate validation is never disabled |
| `MDT_S3_BUCKET`, `MDT_S3_REGION`, `MDT_S3_ENDPOINT` | Select/configure shared object archive |
| `MDT_S3_VIRTUAL_HOSTED` | `true` for virtual-hosted style; the base endpoint is automatically prefixed with the bucket |
| `MDT_S3_MEDIA_BYTES` | Total charged S3 media bytes across all replicas, default 536870912 (512 MiB). Overrides `[limits]` field `s3_media_bytes`. |
| `MDT_S3_ALLOW_HTTP` | Explicit `true` for trusted local test/private-network HTTP endpoints |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN` | Standard S3 credentials; workload/instance identity also supported by the S3 client |
| `MDT_CONTENT`, `MDT_MEDIA` | Enable content/media custody; directory-only requires both `false` |
| `MDT_WRITES_PER_MINUTE` | Shared PostgreSQL admission budget, or one-process SQLite budget |
| `MDT_WRITE_TOKEN` | Optional bearer token required for announcements, bindings, content, media and witness writes |
| `MDT_TRACKER_TOKEN` | Client token for general tracker writes. Community subscriptions and witness requests never send it. |

Default quotas remain 10,000 peers, 1,000,000 provider rows, 100,000 rows per provider, 160,000 bindings, 100,000 documents and 512 MiB serialized document data. The default write budget is 120/minute; community templates use 1,200/minute. Keep quotas identical across replicas. Change the `[limits]` TOML table to raise capacity deliberately. Native protocol limits remain separate.

The local BlobStore and a remote S3 archive each default to a 512 MiB media cap. Archived local copies add disk overhead. Signed per-file and per-post limits, document quotas, upload concurrency and admission still apply. Operators can disable media custody with `MDT_MEDIA=false`. Local and S3 reads buffer the complete file to verify the digest before serving it. The tracker allows four concurrent media responses of up to 50 MiB each and limits uploads separately. Use a gateway to limit slow or abusive clients.

`/health` reports process liveness. `/ready` checks database/recovery state and bounded archive access, returning 503 while draining or unavailable. Archive readiness checks read/list access; successful writes are the evidence for write permission. `/metrics` exposes Prometheus request/error counters and available database-job slots. Deployment probes use `/ready`, while Kubernetes liveness uses `/health` to avoid restart storms during database outages. SIGTERM stops readiness and drains HTTP plus accepted background record commits. The platform can force termination after its grace period; replay repairs completed receipts missing their projection.

### S3 media capacity

Use one private bucket per tracker deployment and one SQL database for all its writers. Stop older writers before the first upgrade. Configure all replicas with the same positive byte limit. S3 must support consistent listing, object metadata reads and [conditional creation](https://docs.aws.amazon.com/AmazonS3/latest/userguide/conditional-writes.html) with `If-None-Match: *`. Keep the archive free of other writers.

```mermaid
flowchart TD
    A[Verify signed size and SHA-256] --> B{Object already stored?}
    B -->|Yes| C[Acknowledge retry]
    B -->|No| D{SQL reservation for digest?}
    D -->|Existing| E[Create only if absent]
    D -->|New, fits| F[Commit charge in SQL]
    F --> E
    D -->|New, over limit| G[Return HTTP 429]
```

Each startup lists object sizes under `media/`. The first replica initializes SQL from that inventory, including unreferenced files and media retained after a withdrawal. Later starts preserve existing charges. If inventory exceeds recorded usage, startup requires offline replay. An archive already over the configured limit remains readable. New objects must fit the remaining budget.

An interrupted upload stays charged to its digest. Retrying the same verified bytes reuses that charge. To release unused charges after an interruption or a restore, stop all replicas, let pending object writes settle and run `mdt-tracker replay`. A successful replay resets the total to current object sizes and clears outstanding reservations. Withdrawal suppresses public access and leaves retained bytes charged.

On S3 deployments, alert when `mdt_s3_media_charged_bytes / mdt_s3_media_capacity_bytes` from `/metrics` exceeds 0.8. These gauges reflect shared usage, so take the maximum across replicas. Budget separately for noncurrent object versions, records, receipts, backups, requests and egress. Configure provider cost alerts and lifecycle rules for old versions.

## Records, backup and recovery

```text
archive/
  records/<author-key>/<root-id>/<record-id>.mdt
  receipts/<record-id>.json
  certificates/<sha256>
  media/<media-hash>
```

The `.mdt` file contains canonical Markdown. A `mdt.tracker.receipt/2` record
stores the author's public-cache authorization, acceptance time and either a
standalone hybrid proof or a certificate digest with its inclusion path.
Keep **all three** of records, receipts and certificates. Replay reassembles
the proof, checks the file ID and verifies both signatures and the authorization
at the recorded acceptance time. New HTTP uploads require fresh authorization.
The archive deduplicates certificates as it receives batched posts. It does
not request proof upgrades from authors automatically.

A bare MDT file in the archive never authorizes public publication. The archive must be private, including retained withdrawals and media. Object keys derive from signed metadata.

SQLite and PostgreSQL reserve capacity by record ID before any archive write. A quota rejection creates neither a record nor a receipt. The tracker stages the projection under the database writer lock, writes the record and then its receipt, and commits the projection before HTTP success. A duplicate ID already in the projection consumes no further archive space. Slow archive writes can delay other writers.

The archive and SQL cannot commit atomically. If publication is interrupted, its durable reservation keeps the slot charged. Retry the same record with current author authorization or stop all replicas and run `mdt-tracker replay` before restarting. Replay verifies receipts, checks the final quotas, and releases incomplete reservations only after success. Files without receipts remain uncommitted. Back up the private archive before removing any orphaned records.

Each retained author and root pair has room for one additional signed withdrawal even at the ordinary document or byte limit. Allow up to one extra protocol-sized record per ordinary record when budgeting storage. Before the matching post or revision arrives, notices consume ordinary capacity. Extra notices also consume ordinary capacity. When there are several, the largest notice for that pair receives the allowance so that replay yields the same byte usage in any order. The deployment write rate still applies.

For a personal backup, stop the tracker and copy the **entire** data volume to a separate backup destination, then start it again. Include archive, blobs and SQLite (plus WAL if copying an unclean stop). Backups contain retained withdrawn content and should remain private. A stopped-volume tar example:

```sh
docker compose -f deploy/personal/compose.yaml stop tracker
docker compose -f deploy/personal/compose.yaml run --rm --no-deps --user 0 \
  --entrypoint tar tracker -C /data/mdt -czf - . > mdt-backup.tar.gz
docker compose -f deploy/personal/compose.yaml start tracker
```

For community/cluster deployments, back up the private object archive independently of PostgreSQL snapshots. S3 versioning helps with accidental overwrites but is not an independent backup. PostgreSQL snapshots also preserve expiring presence/bindings; archive replay only restores authorized content, revisions and withdrawals. Peer presence and externally verified bindings reannounce/reverify after cache loss.

### Preserve existing classic links

Fresh deployments start with an empty archive and database. A single-writer
SQLite tracker with existing public links can instead use
[`preserve_classic = true`](../deploy/railway/official.toml). This mode
requires local storage and the original `tracker.sqlite` on the mounted
volume. **Keep that database.** The tracker refuses to start without it.
PostgreSQL and S3 deployments cannot enable this mode.

| Data | Purpose with classic links enabled |
| --- | --- |
| `tracker.sqlite`, `archive/` and existing blobs | Serve eligible classic posts and media by their original IDs, preserving withdrawal checks |
| `archive-v4/` | Retain earlier hybrid receipts and serve verified v4 media by hash |
| `archive-v5/` | Receive new records, publication receipts, certificates and media using the layout above |
| `witness/` | Retain the independent signing key, observations, latest signed checkpoint and peer heads |

The public viewer verifies `mdt.post.v1`, `mdt.post.v2` and
`mdt.withdrawal.v1` with their original Ed25519 rules and labels them
**Archived · Ed25519**. Classic records stay out of hybrid search and
community feeds. A failed hybrid proof is always rejected. Serving an old URL
does not upgrade the signature, issue a timestamp or make the post eligible
for hybrid import.

Keep existing v4 records in place when upgrading to v5. Media reads try
`archive-v5/`, `archive-v4/` and then `archive/`. Only a missing object
allows another attempt. A failed digest or read error stops the lookup.

Back up and restore the complete stopped volume for this mode. Offline
replay reads only `archive-v5/`. It cannot rebuild older links or witness
history. Verify a known classic link, a v4 link, their media, a v5 post
and a withdrawn ID on the restored copy before serving traffic.
Follow the [witness backup procedure](WITNESSES.md#cost-and-backups) to
avoid rolling a signed log back.

### Rebuild a hybrid-only index

1. Stop **all API replicas** and ingestion into this archive. Back up the old database and archive.
2. Restore records, receipts, certificates and media to a private archive. Use a new, empty dedicated SQLite path or PostgreSQL database. Do not merge unrelated trackers by reusing a database.
3. Run `mdt-tracker replay` with the same archive configuration and new database. Personal Compose can run `docker compose -f deploy/personal/compose.yaml run --rm --no-deps tracker replay` after replacing only its SQLite cache. Kubernetes can use a one-off Job with the same image and Secret while the Deployment is scaled to zero.
4. Require successful replay and verify known withdrawn records are absent from search/public reads before resuming clients. Inspect `/ready` and smoke-test a public post plus media.

A nonempty archive with an empty projection refuses normal startup. Interrupted/invalid replay leaves a recovery marker and, for PostgreSQL, a shared maintenance latch. A session advisory lock prevents simultaneous PostgreSQL replays; a filesystem lock prevents two processes from using one local data directory. Fix the reported data problem and rerun replay. Do not simply remove the recovery marker to bypass verification.

Keep older tracker backups with their original reader. Earlier documents
and receipts cannot be replayed by this version. Never synthesize publication
permissions during recovery.

## Upgrade and validation status

Use digest-pinned images. Back up first, upgrade a staging copy, verify readiness and withdrawal behavior, then roll the APIs. SQLite upgrades replace the single writer. PostgreSQL initializes its versioned projection schema under a migration lock. Roll back only to a release compatible with that schema/storage configuration; old SQLite-only tracker images cannot run the shared tier.

Local validation covers the SQLite backend, real PostgreSQL and S3 operations, two HTTP replicas, out-of-order revisions, media transfer, concurrent S3 media quota admission, shared write budget, expiring presence, withdrawal gates, maintenance readiness and archive reconstruction after deleting the disposable database. Compose/Helm rendering, Pulumi mocked existing-cluster and AWS resources, Railway definitions, strict Rust checks and container validation are separate checks. Run:

```sh
cargo test -p mdt-tracker --features server
scripts/check-hosting.sh
npm ci --prefix deploy/pulumi
npm --prefix deploy/pulumi run check
npm --prefix deploy/pulumi test
python3 scripts/check-hosting-packages.py
# After building mdt-tracker:local:
python3 scripts/check-hosting-containers.py
```

Railway's live plan requires a linked project; this checkout is not linked. No cloud resources were provisioned, no image was pushed, and no live AWS/Railway availability or price claim follows from local tests. Million/billion-peer routing, regional partitions, large-volume recovery benchmarks and real cloud failover remain the next scaling work.
