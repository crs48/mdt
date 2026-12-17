"""Make a Finder-launchable copy for an isolated, already verified v5 profile."""

import argparse
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path, help="Tauri-built MDT.app")
    parser.add_argument("profile", type=Path, help="Private v5 profile folder")
    parser.add_argument("destination", type=Path, help="New .app path")
    parser.add_argument("--community", action="store_true",
                        help="Open Community Archive and fetch recent posts on cache miss")
    args = parser.parse_args()
    profile = args.profile.resolve(strict=True)
    bundle = args.bundle.resolve(strict=True)
    destination = args.destination.absolute()
    if destination.suffix != ".app" or os.path.lexists(destination):
        parser.error("Choose an unused .app path.")
    if destination.is_relative_to(profile) or destination.is_relative_to(bundle):
        parser.error("Keep the app separate from its source and profile.")
    if not (profile / "mdt.sqlite").is_file():
        parser.error("Initialize a local v5 profile before packaging.")
    manifest = json.loads((profile / ".mdt/state/journal/ready.json").read_bytes())
    if manifest.get("format") != "mdt.library.v1" or manifest.get("document_format") != "mdt.post.v5":
        parser.error("Use a verified v5 library. Leave earlier profiles untouched.")
    os.umask(0o077)
    with tempfile.TemporaryDirectory(dir=destination.parent) as scratch:
        staged = Path(scratch) / destination.name
        shutil.copytree(bundle, staged, symlinks=True)
        plist = staged / "Contents/Info.plist"
        info = plistlib.loads(plist.read_bytes())
        if info["CFBundleIdentifier"] != "com.mdt.app" or info["CFBundleExecutable"] != "mdt-app":
            parser.error("Expected the standard MDT.app bundle.")
        # Keep deep-link registration with the regular desktop build.
        info.pop("CFBundleURLTypes", None)
        info["CFBundleIdentifier"] = "com.mdt.app.discover-community"
        info["CFBundleDisplayName"] = info["CFBundleName"] = "MDT Community"
        env = {"MDT_PROFILE": str(profile), "MDT_DISCOVER_PILOT": "1"}
        if args.community:
            env["MDT_COMMUNITY_ARCHIVE_START"] = "1"
        info["LSEnvironment"] = env
        plist.write_bytes(plistlib.dumps(info))
        subprocess.run(["codesign", "--force", "--sign", "-", staged], check=True)
        subprocess.run(["codesign", "--verify", "--strict", staged], check=True)
        staged.rename(destination)
    print(destination)


if __name__ == "__main__":
    main()
