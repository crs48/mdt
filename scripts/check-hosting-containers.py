#!/usr/bin/env python3
"""Smoke the built image in disposable personal/community Compose projects."""
import json
import os
import pathlib
import subprocess
import time
import urllib.request
import uuid

ROOT = pathlib.Path(__file__).resolve().parents[1]
image = os.environ.get("MDT_IMAGE", "mdt-tracker:local")
for tier, port in (("personal", 18787), ("community", 18788)):
    project = "mdt-smoke-" + tier + "-" + uuid.uuid4().hex[:8]
    env = dict(os.environ, MDT_IMAGE=image, MDT_PORT=str(port), POSTGRES_PASSWORD="mdt-smoke-only", S3_SECRET_KEY="mdt-smoke-only", MDT_WRITE_TOKEN="mdt-smoke-admission")
    compose = ["docker", "compose", "-p", project, "-f", f"deploy/{tier}/compose.yaml"]
    def run(*args):
        return subprocess.run([*compose, *args], cwd=ROOT, env=env, capture_output=True, text=True, check=True).stdout
    try:
        run("up", "-d", "--wait", "--wait-timeout", "120", "--no-build")
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/ready", timeout=10) as response:
            assert json.load(response)["status"] == "ready"
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/metrics", timeout=10) as response:
            assert b"mdt_http_requests_total" in response.read()
        request = urllib.request.Request(f"http://127.0.0.1:{port}/v1/announce", data=b"{}", headers={"Content-Type": "application/json"})
        try:
            urllib.request.urlopen(request, timeout=10)
            raise AssertionError("Missing admission token was accepted")
        except urllib.error.HTTPError as error:
            assert error.code == 401, error.code
        request.add_header("Authorization", "Bearer mdt-smoke-admission")
        try:
            urllib.request.urlopen(request, timeout=10)
            raise AssertionError("Malformed announcement was accepted")
        except urllib.error.HTTPError as error:
            assert error.code == 422, error.code  # Passed admission, failed schema validation.
        service = "tracker" if tier == "personal" else "api-a"
        status = run("exec", "-T", service, "cat", "/proc/1/status")
        uid = next(line for line in status.splitlines() if line.startswith("Uid:"))
        assert uid.split()[1:] == ["10001"] * 4, uid
        container = run("ps", "-q", service).strip()
        stats = subprocess.run(["docker", "stats", "--no-stream", "--format", "{{json .}}", container], capture_output=True, text=True, check=True).stdout
        start = time.monotonic()
        run("stop", service)
        seconds = round(time.monotonic() - start, 2)
        logs = run("logs", service)
        assert "MDT tracker draining" in logs, logs
        print(json.dumps({"tier": tier, "ready": True, "non_root": True, "admission": True, "sigterm_seconds": seconds, "idle_sample": json.loads(stats)}), flush=True)
    finally:
        # Only the unique project created above is destroyed, including its test data.
        subprocess.run([*compose, "down", "--volumes", "--remove-orphans"], cwd=ROOT, env=env, check=True, stdout=subprocess.DEVNULL)
