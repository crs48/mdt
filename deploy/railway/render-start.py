#!/usr/bin/env python3
"""Produce a self-contained Railway start command from a reviewed release."""
import argparse
from pathlib import Path
import re
import shlex


def command(tag: str, digest: str) -> str:
    if not re.fullmatch(r"community-[0-9a-f]{7,40}", tag):
        raise ValueError("Expected a community release tag")
    if not re.fullmatch(r"[0-9a-f]{64}", digest):
        raise ValueError("Expected a SHA-256 release checksum")
    script = Path(__file__).with_name("community-start.sh").read_text()
    # Preserve shell syntax, including the conditional and all quotes.
    body = "\n".join(line for line in script.splitlines() if not line.startswith("#"))
    return shlex.join(["sh", "-ec", f"tag={tag}\ndigest={digest}\n{body}"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("sha256")
    args = parser.parse_args()
    print(command(args.tag, args.sha256))
