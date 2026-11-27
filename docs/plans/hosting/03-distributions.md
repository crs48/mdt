# 03 — Distributions

Ship one OCI image with personal/community Compose profiles. Railway IaC declares standard PostgreSQL, private bucket and stateless API replicas, with referenced secrets. Helm accepts existing database/bucket credentials. Pulumi TypeScript supports an existing Kubernetes cluster and an AWS adapter that provisions or accepts VPC/subnet inputs, EKS, private PostgreSQL and S3.

- [x] Compose examples and smoke tests.
- [x] Railway IaC and configuration validation.
- [x] Helm probes, resources, secrets, disruption budget and optional autoscaling/ingress.
- [x] Pulumi existing-cluster and AWS VPC adapters with protected durable resources.
- [x] Image release workflow and operator guide.
- [x] Record local validation and undeployed infrastructure limits.

Validate rendered resources and mocked Pulumi resources without cloud credentials. Provisioning and real cloud failover tests need an explicit target; package validation is not evidence that a paid production deployment is healthy. Costs depend on quotas, data, media custody and egress. A $5 target applies to bounded personal usage only.

Validation distinguishes rendered/mocked deployment packages from live provider acceptance. Railway plan was attempted but this checkout has no linked project. The AWS adapter is typechecked; its provider preview and real provisioning remain undeployed validation work. See the hosting guide for the exact boundary.
