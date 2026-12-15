"""Show all RustSec findings and block new or expired vulnerability exceptions."""

import datetime
import json
import subprocess
import sys

# Exact locked transitive versions only. See SECURITY.md for owners and scope.
REVIEW_BY = datetime.date(2027, 1, 14)
PENDING = {
    ("RUSTSEC-2026-0387", "crypto-bigint", "0.5.5"),
    ("RUSTSEC-2026-0620", "curve25519-dalek", "4.1.3"),
    ("RUSTSEC-2023-0071", "rsa", "0.9.10"),
}


def check(report, today):
    failed = False
    for kind, warnings in report["warnings"].items():
        for warning in warnings:
            package = warning["package"]
            print(f"RustSec {kind} {package['name']} {package['version']}")
    issues = report["vulnerabilities"]["list"]
    for issue in issues:
        package = issue["package"]
        key = (issue["advisory"]["id"], package["name"], package["version"])
        pending = key in PENDING and today < REVIEW_BY
        level = "warning" if pending else "error"
        print(f"::{level}::{' '.join(key)} — {issue['advisory']['title']}")
        failed |= not pending
    if issues:
        print(f"Pending exceptions expire {REVIEW_BY}. Resolve before a public release.")
    return failed


if __name__ == "__main__":
    audit = subprocess.run(["cargo-audit", "audit", "--json"], stdout=subprocess.PIPE, check=False)
    if audit.returncode not in (0, 1):
        sys.exit("cargo-audit failed")
    report = json.loads(audit.stdout)
    if audit.returncode and not report["vulnerabilities"]["list"]:
        sys.exit("cargo-audit returned an unexpected error")
    sys.exit(int(check(report, datetime.datetime.now(datetime.timezone.utc).date())))
