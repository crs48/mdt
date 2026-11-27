# Hosting validation — 2026-11-27

Local validation of the [three-tier hosting implementation](../../HOSTING.md). These results do not establish cloud availability, cost or million/billion-peer capacity.

- Rust tracker unit/integration tests: SQLite recovery, publication authorization, corrupted archive failure, single-writer directory lock, existing discovery/search/media/revision/withdrawal behavior.
- Real PostgreSQL 17.7 + SeaweedFS 4.55 S3: two HTTP replicas, shared uploads/readback, out-of-order revisions, author-scoped withdrawals, presence expiry, shared admission, maintenance readiness and reconstruction after deleting the disposable SQL schema.
- Core network/API regression suite and strict tracker Clippy checks.
- Docker release build: Linux arm64, image ID recorded in [container-smoke.json](container-smoke.json).
- Personal and community Compose runtime smoke: `/ready`, `/metrics`, optional bearer admission, UID 10001 and SIGTERM drain. Both disposable projects and their generated volumes were removed.
- Compose configuration and Helm rendering/lint, including optional HPA/Ingress and missing-required-value failures.
- Pulumi TypeScript validation and mocked existing-cluster/AWS resources; private database, private Kubernetes API, scoped S3 IAM and service-account trust assertions.
- Railway personal/community authoring definitions tested locally. A live `railway config plan` was attempted but could not run because this checkout has no linked project.

The [idle samples](container-smoke.json) show roughly 13 MiB for the personal process and 7 MiB for one community API process. The community sample excludes PostgreSQL, object storage and the gateway. These are fresh empty indexes and individual Docker stats samples, not RSS time series, loaded capacity or whole-deployment cost estimates. Shutdown timing includes the Compose stop command and an idle server; it does not measure draining a slow upload.

No new production cloud resources were provisioned and no image was published. The release workflow is configured to build amd64/arm64 images, but only arm64 was built locally. Real Kubernetes scheduling, EKS/RDS/IRSA connectivity, provider HA, linked Railway plans, multi-AZ failover, bill measurement and large-volume reconstruction still require acceptance tests in the target environment.

Reproduce with `scripts/check-hosting.sh`, `scripts/check-hosting-packages.py`, `scripts/check-hosting-containers.py` and the commands in the hosting guide. Container tests use unique project names and remove only their own generated volumes.
