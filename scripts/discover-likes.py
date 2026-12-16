#!/usr/bin/env python3
"""Prepare a small, private Discover test sample from a Twitter archive.

Usage: python3 scripts/discover-likes.py PROFILE TWITTER_ZIP
Reads only data/like.js. Does not create posts or access the network.
"""

import argparse
import json
import os
from pathlib import Path
import re
import tempfile
from zipfile import ZipFile


def sample(path):
    max_bytes = 128 * 1024 * 1024
    with ZipFile(path) as archive:
        item = archive.getinfo("data/like.js")
        if item.file_size > max_bytes:
            raise ValueError("data/like.js exceeds 128 MiB")
        with archive.open(item) as file:
            raw = file.read(max_bytes + 1)
    if len(raw) > max_bytes:
        raise ValueError("data/like.js exceeds 128 MiB")
    prefix, _, data = raw.decode("utf-8-sig").partition("=")
    if prefix.strip() != "window.YTD.like.part0":
        raise ValueError("Unexpected likes archive format")
    rows = json.loads(data.strip().removesuffix(";"))
    if not isinstance(rows, list):
        raise ValueError("Expected an array of likes")

    result = {}
    for entry in rows:
        like = entry.get("like") if isinstance(entry, dict) else None
        if not isinstance(like, dict):
            continue
        key = str(like.get("tweetId"))
        if not re.fullmatch(r"[1-9][0-9]{0,19}", key) or int(key) >= 2**64:
            continue
        text = like.get("fullText")
        if not isinstance(text, str) or not text.strip() or len(text.encode()) > 4096:
            continue
        result[key] = {"id": key, "text": text}
        if len(result) == 2000:
            break
    return sorted(result.values(), key=lambda row: int(row["id"]), reverse=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    parser.add_argument("twitter_zip", type=Path)
    args = parser.parse_args()
    rows = sample(args.twitter_zip)
    if not rows:
        parser.error("No likes with usable text found. The profile was left unchanged.")
    data = json.dumps(rows, ensure_ascii=False, separators=(",", ":")).encode()
    if len(data) > 16 * 1024 * 1024:
        parser.error("Sample exceeds 16 MiB")
    folder = args.profile.resolve(strict=True)
    for component in (".mdt", "private"):
        folder /= component
        if folder.is_symlink():
            parser.error("Refusing symlinked profile subfolder")
        folder.mkdir(mode=0o700, exist_ok=True)
    target = folder / "discover-likes.json"
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as file:
        pending = Path(file.name)
        try:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
            os.replace(pending, target)
        finally:
            pending.unlink(missing_ok=True)
    print(f"Saved {len(rows)} local X likes for Discover testing.")


if __name__ == "__main__":
    main()
