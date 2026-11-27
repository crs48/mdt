#!/usr/bin/env python3
"""Render deployable packages; no cloud access or resource creation."""
import json
import os
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
ENV = dict(os.environ, POSTGRES_PASSWORD="validation-only", S3_SECRET_KEY="validation-only")

def run(*args, ok=True):
    result = subprocess.run(args, cwd=ROOT, env=ENV, capture_output=True, text=True)
    if ok:
        assert result.returncode == 0, result.stderr
    return result

for tier in ("personal", "community"):
    spec = json.loads(run("docker", "compose", "-f", f"deploy/{tier}/compose.yaml", "config", "--format", "json").stdout)
    services = spec["services"]
    if tier == "personal":
        assert len(services) == 1
        assert services["tracker"]["volumes"]
    else:
        assert services["api-a"]["environment"]["MDT_DATABASE_URL"] == services["api-b"]["environment"]["MDT_DATABASE_URL"]
        assert not services["api-a"].get("volumes")
        assert not services["postgres"].get("ports")
        assert not services["objects"].get("ports")

values = "image.repository=mdt-tracker,image.tag=test,existingSecret=mdt-storage"
run("helm", "lint", "deploy/helm/mdt", "--set", values)
rendered = run("helm", "template", "mdt", "deploy/helm/mdt", "--set", values + ",autoscaling.enabled=true,ingress.enabled=true,ingress.host=mdt.example,ingress.tlsSecret=mdt-tls").stdout
for required in ("kind: Deployment", "kind: HorizontalPodAutoscaler", "kind: PodDisruptionBudget", "path: /ready", "path: /health", "runAsNonRoot: true", "readOnlyRootFilesystem: true", "kind: Ingress"):
    assert required in rendered, required
assert "kind: PersistentVolumeClaim" not in rendered
assert "AWS_SECRET_ACCESS_KEY:" not in rendered
assert run("helm", "template", "mdt", "deploy/helm/mdt", ok=False).returncode != 0
print("Personal/community Compose and shared Helm checks passed")
