#!/usr/bin/env python3
"""Run offline pin tests by default. Pass --live to read the deployed tracker."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ORIGIN = "https://tracker.mdt.sh"
SLUG = "mdt"
# Public witness key checked independently against the deployed Railway service.
# Review any rotation here. Never take the expected key from discovery.
KEY = "75b8507aed9af8e5b2e4cc872918c953012e38f50079853f8e8fcef4170d50cd"


def check_pin(entry):
    if (entry.get("origin"), entry.get("community"), entry.get("key")) != (ORIGIN, SLUG, KEY):
        raise ValueError("Unexpected tracker origin, community or witness key")
    if entry.get("content") is not True:
        raise ValueError("Public community feed unavailable")


def smoke(call):
    hints = call("discover", ORIGIN)
    [local] = [e for e in hints if e.get("origin") == ORIGIN and e.get("community") == SLUG]
    check_pin(local)
    check_pin(call("subscribe", ORIGIN, SLUG, "--key", KEY))
    [saved] = call("list")
    check_pin(saved)
    preview = call("refresh", ORIGIN, SLUG)
    check_pin(preview["subscription"])
    if not isinstance(preview["posts"], list):
        raise ValueError("Invalid community preview")
    if call("unsubscribe", ORIGIN, SLUG).get("removed") is not True or call("list") != []:
        raise ValueError("Local unsubscribe failed")


def live():
    binary = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug" / "mdt"
    with tempfile.TemporaryDirectory(prefix="mdt-smoke-") as profile:
        def call(command, *args):
            print(f"Checking communities {command}", flush=True)
            result = subprocess.run(
                [binary, "--profile", profile, "communities", command, *args],
                env={**os.environ, "MDT_EPHEMERAL_PROFILE": profile},
                timeout=45, capture_output=True, check=True,
            )
            response = json.loads(result.stdout)
            if response["schema_version"] != 1 or response["ok"] is not True:
                raise ValueError(f"Invalid response for {command}")
            return response["data"]

        smoke(call)
    print("Verified the pinned mdt community and removed the temporary profile.")


class PinTests(unittest.TestCase):
    def test_pin(self):
        entry = dict(origin=ORIGIN, community=SLUG, key=KEY, content=True)
        check_pin(entry)
        for change in (dict(key="0" * 64), dict(community="other"),
                       dict(origin="https://example.org"), dict(content=False)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                check_pin(entry | change)

    def test_read_only_sequence(self):
        entry = dict(origin=ORIGIN, community=SLUG, key=KEY, content=True)
        steps = iter([
            (("discover", ORIGIN), [entry]),
            (("subscribe", ORIGIN, SLUG, "--key", KEY), entry),
            (("list",), [entry]),
            (("refresh", ORIGIN, SLUG), {"subscription": entry, "posts": []}),
            (("unsubscribe", ORIGIN, SLUG), {"removed": True}),
            (("list",), []),
        ])

        def call(*args):
            expected, response = next(steps)
            self.assertEqual(args, expected)
            return response

        smoke(call)
        self.assertIsNone(next(steps, None))

    def test_changed_key_stops_before_subscribing(self):
        def changed(*args):
            self.assertEqual(args, ("discover", ORIGIN))
            return [dict(origin=ORIGIN, community=SLUG, key="f" * 64, content=True)]

        with self.assertRaises(ValueError):
            smoke(changed)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--live", action="store_true", help="Read https://tracker.mdt.sh")
    if parser.parse_args().live:
        live()
    else:
        unittest.main()
