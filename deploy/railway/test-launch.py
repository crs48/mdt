#!/usr/bin/env python3
"""Exercise the real template command against a tiny, offline Linux fixture."""
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import shlex
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parent
IMAGE = ROOT.joinpath("community-image.txt").read_text().strip()
PROBE = b"""#!/bin/sh
set -eu
test "$(id -u)" = 10001
test "$1" = serve
test -w "$MDT_TRACKER_DATA"
test "$(cat "$MDT_TRACKER_CONFIG")" = config
test "$(cat "$MDT_WEB_DIR/index.html")" = viewer
echo ready
"""


def payload(directory):
    archive = directory / "test.tar.gz"
    with tarfile.open(archive, "w:gz") as bundle:
        for name, body, mode in (
            ("app/config/community.toml", b"config", 0o644),
            ("app/web/index.html", b"viewer", 0o644),
            ("usr/local/bin/mdt-tracker", PROBE, 0o755),
        ):
            info = tarfile.TarInfo(name)
            info.mode, info.size = mode, len(body)
            bundle.addfile(info, BytesIO(body))
    digest = sha256(archive.read_bytes()).hexdigest()
    return archive.rename(directory / f"{digest}.tar.gz"), digest


def start(directory, command):
    return subprocess.run(
        [
            "docker", "run", "--rm", "--platform", "linux/amd64", "--network", "none",
            "-v", f"{directory}:/seed:ro", "--tmpfs", "/data", "-e", "MDT_COMMUNITY=garden",
            IMAGE, "sh", "-ec", 'cp /seed/*.tar.gz /data/ && exec "$@"', "--",
            *shlex.split(command),
        ],
        text=True, capture_output=True, timeout=45,
    )


def test_launch():
    with tempfile.TemporaryDirectory() as directory:
        archive, digest = payload(Path(directory))
        command = subprocess.check_output(
            [sys.executable, ROOT / "render-start.py", "community-0123456", digest], text=True
        )
        result = start(directory, command)
        assert result.returncode == 0 and result.stdout.strip() == "ready", result
        archive.write_bytes(b"bad cache")
        result = start(directory, command)
        assert result.returncode != 0 and "ready" not in result.stdout, result


if __name__ == "__main__":
    test_launch()
    print("Verified offline startup, restricted permissions and rejection of corrupted cache.")
