#!/usr/bin/env python3
"""Check a Railway template export against the exact package under review."""
import argparse
import json
from pathlib import Path
import subprocess
import sys


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def verify(config, image, command):
    services = config["services"]
    require(len(services) == 1 and not config.get("buckets"), "Expected one standalone service")
    service = next(iter(services.values()))
    source = service["source"]
    require(source.get("image") == image and not source.get("repo"), "Unexpected base image")
    require(service["deploy"].get("startCommand") == command, "Unexpected installer or release")
    require(service["deploy"].get("healthcheckPath") == "/ready", "Missing readiness check")
    variables = service["variables"]
    require(variables == {"MDT_COMMUNITY": {"isOptional": False}}, "Only prompt for a slug")
    mounts = service["volumeMounts"].values()
    require(
        [(m["mountPath"], m.get("sizeMB")) for m in mounts] == [("/data", 2000)],
        "Expected one 2,000 MB private volume",
    )
    domains = service["networking"]["serviceDomains"].values()
    require([d["port"] for d in domains] == [8080], "Unexpected public port")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("sha256")
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    installer = subprocess.check_output(
        [sys.executable, here / "render-start.py", args.tag, args.sha256], text=True
    ).strip()
    template = json.load(sys.stdin)["data"]["template"]
    verify(template["serializedConfig"], (here / "community-image.txt").read_text().strip(), installer)
    print("Verified template", template["code"])
