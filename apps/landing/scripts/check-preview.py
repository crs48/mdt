"""Check the same Apple silicon ZIP that Pages will publish."""

import json
import os
import plistlib
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time


def check_endpoint(endpoint, method):
    host, port = endpoint["address"].split(":")
    if host != "127.0.0.1":
        raise RuntimeError("Expected a loopback endpoint")
    request = {"token": endpoint["token"], "request": {"method": method}}
    data = json.dumps(request).encode()
    with socket.create_connection((host, int(port)), timeout=10) as client:
        client.sendall(struct.pack(">I", len(data)) + data)
        with client.makefile("rb") as stream:
            size, = struct.unpack(">I", stream.read(4))
            response = json.loads(stream.read(size))
            if not response["ok"]:
                raise RuntimeError(f"{method} failed")
            print(f"{method} OK")


def smoke_test(binary, profile):
    endpoint = profile / "agent-endpoint.json"
    process = subprocess.Popen([binary], env={**os.environ, "MDT_PROFILE": str(profile), "MDT_EPHEMERAL_PROFILE": str(profile)})
    try:
        for _ in range(300):
            if process.poll() is not None:
                raise RuntimeError(f"App exited with code {process.returncode}")
            if endpoint.exists():
                break
            time.sleep(0.1)
        else:
            raise RuntimeError("Timed out waiting for MDT to start")
        config = json.loads(endpoint.read_text())
        check_endpoint(config, "status")
        check_endpoint(config, "circles")
        time.sleep(3)
        if process.poll() is not None:
            raise RuntimeError("App quit during startup")
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=10)


def main():
    landing = Path(__file__).resolve().parents[1]
    manifest = json.loads((landing / "src/data/download.json").read_text())
    if not manifest["available"]:
        return
    archive = landing / "public/downloads" / manifest["filename"]
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp) / "package"
        subprocess.run(["ditto", "-x", "-k", archive, root], check=True)
        app = root / "MDT.app"
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
        if not any("mdt" in item.get("CFBundleURLSchemes", [])
                   for item in info.get("CFBundleURLTypes", [])):
            raise RuntimeError("The preview does not register MDT invitations")
        for key in ("NSCameraUsageDescription", "NSMicrophoneUsageDescription"):
            if not info.get(key):
                raise RuntimeError(f"Missing {key}")
        binary = app / "Contents/MacOS/mdt-app"
        subprocess.run(["lipo", binary, "-verify_arch", "arm64"], check=True)
        smoke_test(binary, Path(temp) / "profile")


if __name__ == "__main__":
    main()
